//! Opt-in end-to-end check for the packaged semantic runtime: build it, open
//! it, and run its driver as a host does.

#![cfg(unix)]

use lean_semantic_search_contract::{
    DeclarationFeatureRequest, DeclarationKind, DriverReply, DriverRequest, ModuleSpec, ProofGoalFeatureRequest,
};
use lean_semantic_search_runtime::{Error, SemanticSearchRuntime, SemanticSearchRuntimeBuild, build, open};
use std::path::{Path, PathBuf};

// Until the complete operation succeeds, even unwinding keeps the cache, so a
// failed build can be inspected.
struct BuildCache {
    path: PathBuf,
    directory: Option<tempfile::TempDir>,
}

impl BuildCache {
    fn new(directory: tempfile::TempDir) -> Self {
        Self {
            path: directory.path().to_path_buf(),
            directory: Some(directory),
        }
    }

    fn retain(mut self) -> PathBuf {
        if let Some(directory) = self.directory.take() {
            return directory.keep();
        }
        self.path.clone()
    }

    fn close(mut self) -> std::io::Result<()> {
        if let Some(directory) = self.directory.take() {
            directory.close()?;
        }
        Ok(())
    }
}

impl Drop for BuildCache {
    fn drop(&mut self) {
        if let Some(directory) = self.directory.take() {
            eprintln!(
                "retained incomplete semantic runtime cache: {}",
                directory.keep().display()
            );
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum BuildCheckError {
    #[error("semantic runtime build failed; cache retained at {}: {source}", cache.display())]
    Build {
        cache: PathBuf,
        #[source]
        source: Box<Error>,
    },
    #[error("semantic runtime build succeeded; cache cleanup failed at {}: {source}", cache.display())]
    Cleanup {
        cache: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

fn with_build_cache<T>(
    directory: tempfile::TempDir,
    operation: impl FnOnce(&Path) -> Result<T, Error>,
) -> Result<T, BuildCheckError> {
    let cache = BuildCache::new(directory);
    match operation(&cache.path) {
        Ok(value) => {
            let path = cache.path.clone();
            cache
                .close()
                .map_err(|source| BuildCheckError::Cleanup { cache: path, source })?;
            Ok(value)
        }
        Err(source) => Err(BuildCheckError::Build {
            cache: cache.retain(),
            source: Box::new(source),
        }),
    }
}

#[test]
fn incomplete_build_cache_is_retained() -> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().to_path_buf();
    drop(BuildCache::new(directory));
    assert!(path.is_dir());
    std::fs::remove_dir_all(path)?;
    Ok(())
}

#[test]
fn successful_build_check_removes_cache() -> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().to_path_buf();
    with_build_cache(directory, |_| Ok(()))?;
    assert!(!path.exists());
    Ok(())
}

/// Run the shipped driver as a host does, on a goal in a source file with no
/// imports and on one of the runtime's own modules, and read its reply with
/// the contract's check.
fn run_driver(sysroot: &Path, runtime: &SemanticSearchRuntime, scratch: &Path) -> Result<DriverReply, String> {
    let setup = scratch.join("setup.json");
    let request = scratch.join("request.json");
    let body = DriverRequest {
        roots: runtime
            .lean_path()
            .iter()
            .cloned()
            .chain([sysroot.join("lib/lean")])
            .collect(),
        goal: ProofGoalFeatureRequest {
            module: "DriverCheck".to_owned(),
            source_text: "theorem driverCheck (p : Prop) (hp : p) : p := by\n  exact hp\n".to_owned(),
            file_label: Some("DriverCheck.lean".to_owned()),
            declaration: Some("driverCheck".to_owned()),
            position: None,
            namespace: None,
        },
        declarations: DeclarationFeatureRequest {
            modules: vec![ModuleSpec {
                module: "LeanSemanticSearch.Json".to_owned(),
                origin: None,
            }],
            declaration_ids: Vec::new(),
        },
    };
    // A Lake setup with no imports, artifacts, plugins or options, so the
    // source's implicit `Init` import comes from the request's roots.
    let setup_json =
        r#"{"name":"DriverCheck","isModule":false,"importArts":{},"dynlibs":[],"plugins":[],"options":{}}"#;
    let body = serde_json::to_vec(&body).map_err(|error| format!("encode the request: {error}"))?;
    std::fs::create_dir_all(scratch).map_err(|error| format!("create {}: {error}", scratch.display()))?;
    for (path, bytes) in [(&setup, setup_json.as_bytes()), (&request, body.as_slice())] {
        std::fs::write(path, bytes).map_err(|error| format!("write {}: {error}", path.display()))?;
    }
    let lean_path =
        std::env::join_paths(runtime.lean_path()).map_err(|error| format!("join the import path: {error}"))?;
    let output = std::process::Command::new(sysroot.join("bin/lean"))
        .arg("--run")
        .arg(runtime.driver())
        .arg(&setup)
        .arg(&request)
        .env("LEAN_PATH", lean_path)
        .env("LEAN_SYSROOT", sysroot)
        .current_dir(scratch)
        .output()
        .map_err(|error| format!("run the driver: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "the driver failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    DriverReply::parse(&output.stdout).map_err(|error| error.to_string())
}

#[test]
#[ignore = "requires an explicit Lean sysroot"]
fn build_and_open_against_explicit_sysroot() -> Result<(), Box<dyn std::error::Error>> {
    let sysroot = std::env::var_os("LEAN_SEMANTIC_SEARCH_RUNTIME_SYSROOT")
        .map(PathBuf::from)
        .ok_or("LEAN_SEMANTIC_SEARCH_RUNTIME_SYSROOT is not set")?;
    if !sysroot.is_absolute() {
        return Err("LEAN_SEMANTIC_SEARCH_RUNTIME_SYSROOT must be absolute".into());
    }
    let toolchain = std::env::var("LEAN_SEMANTIC_SEARCH_RUNTIME_TOOLCHAIN")
        .unwrap_or_else(|_| "leanprover/lean4:v4.36.0".to_owned());
    let reply = with_build_cache(tempfile::tempdir()?, |cache_root| {
        let input = SemanticSearchRuntimeBuild {
            cache_root: cache_root.to_path_buf(),
            toolchain_label: toolchain.clone(),
            lean_sysroot: sysroot.clone(),
            timeout: std::time::Duration::from_secs(120),
        };
        let unbuilt = open(input.clone());
        assert!(
            matches!(&unbuilt, Err(error) if error.needs_build()),
            "nothing is built yet: {unbuilt:?}"
        );

        let cold_start = std::time::Instant::now();
        let cold = build(input.clone(), || false)?;
        let cold_elapsed = cold_start.elapsed();

        let warm_start = std::time::Instant::now();
        let warm = build(input.clone(), || false)?;
        let warm_elapsed = warm_start.elapsed();

        let open_start = std::time::Instant::now();
        let opened = open(input)?;
        let open_elapsed = open_start.elapsed();

        assert_eq!(cold, warm);
        assert_eq!(cold, opened);
        // The package requires nothing, so Lake names one directory: the
        // package's own, which holds the built modules.
        assert_eq!(cold.lean_path().len(), 1, "{:?}", cold.lean_path());
        for modules in cold.lean_path() {
            assert!(modules.starts_with(cold.package_root()), "{}", modules.display());
            assert!(modules.join("LeanSemanticSearch.olean").is_file());
            assert!(modules.join("LeanSemanticSearch/Driver.olean").is_file());
        }
        println!(
            "semantic_runtime_build toolchain={toolchain} cold_ms={} warm_ms={} open_ms={}",
            cold_elapsed.as_millis(),
            warm_elapsed.as_millis(),
            open_elapsed.as_millis()
        );

        let driver_start = std::time::Instant::now();
        let reply = run_driver(&sysroot, &opened, &cache_root.join("driver-check"));
        println!("semantic_runtime_driver ms={}", driver_start.elapsed().as_millis());
        Ok(reply)
    })??;
    assert!(
        !reply.goal.rows.is_empty(),
        "the driver found no goal: {:?}",
        reply.goal.diagnostics
    );
    assert!(
        reply
            .declarations
            .rows
            .iter()
            .any(|row| row.name == "LeanSemanticSearch.JsonSupport.schemaVersion"
                && row.module == "LeanSemanticSearch.Json"
                && row.kind == DeclarationKind::Definition),
        "the driver did not report the runtime's own declarations: {:?}",
        reply.declarations.diagnostics
    );
    Ok(())
}
