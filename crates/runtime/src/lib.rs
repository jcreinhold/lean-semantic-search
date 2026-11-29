//! Package-owned runtime for the `LeanSemanticSearch` Lean package.
//!
//! Downstream hosts depend on this crate instead of copying Lean source into
//! their own repositories. The crate owns the runtime payload, its source
//! digest, cache materialization, the provenance sidecar, and the Lake build
//! of the package's modules. Lake decides what is stale and names the import
//! path. Callers run Lean against the built modules, usually the package's
//! driver; this crate starts no Lean process for them and chooses no imports.

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
use lean_toolchain::process_group::OwnedCommandGroup;
use lean_toolchain::{
    GeneratedSourceFile, SourcePackageError, SourcePackageMaterializationRequest,
    materialize_source_package as materialize_with_toolchain,
};
#[cfg(unix)]
use lean_toolchain::{LakeWorkspace, LinkDiagnostics, with_materialized_source_package};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

const RUNTIME_SOURCE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/runtime");
const SIDECAR_FILE_NAME: &str = "semantic-search-runtime.json";
const CACHE_SCHEMA_VERSION: u32 = 2;
const PACKAGE_NAME: &str = "lean-semantic-search";
const MATERIALIZED_PACKAGE_NAME: &str = "lean_semantic_search";
/// The driver's run file at the package root. It imports the driver module.
const DRIVER_FILE_NAME: &str = "LeanSemanticSearchDriver.lean";
/// Time a stopped Lake run has to exit before the call gives up on it.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(10);
/// Interval between checks on a running Lake process.
#[cfg(unix)]
const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// Lake's messages from the last call, kept in the package root: the build's
/// whole output, then what `lake env` printed on standard error.
#[cfg(unix)]
const LAKE_LOG_FILE_NAME: &str = "lake-output.log";
/// What the last `lake env` printed on standard output, kept in the package
/// root. The import path is read from it.
#[cfg(unix)]
const LAKE_ENV_FILE_NAME: &str = "lake-env.txt";
/// Characters of Lake output kept in an error.
#[cfg(unix)]
const LAKE_DETAIL_CHARS: usize = 2000;

/// Digest of the runtime Lean payload, using the file-set rule in
/// `lean/VENDORING.md`.
pub const RUNTIME_SOURCE_DIGEST: &str = "92b3a6887bdad5ffd9239b615c2fab361749f682103df161daab07aa1f5201cd";
/// Lean library and root module name owned by the runtime payload.
pub const LIBRARY_NAME: &str = "LeanSemanticSearch";

/// Request to build the packaged runtime for one Lean toolchain.
///
/// `cache_root` is caller-owned. This crate owns the layout below it, keyed by
/// source digest and requested toolchain label.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticSearchRuntimeBuild {
    /// Caller-owned cache root.
    pub cache_root: PathBuf,
    /// Lean toolchain label to write into the generated `lean-toolchain`.
    pub toolchain_label: String,
    /// Lean sysroot whose `bin/lake` runs the build, with `LEAN_SYSROOT` set
    /// to it.
    pub lean_sysroot: PathBuf,
    /// Limit on the wait for the cache entry's lock, and apart from that on
    /// the Lake runs that follow, which share it: `lake build`, then
    /// `lake env`. A Lake run past it is stopped with its process group.
    pub timeout: Duration,
}

/// Request to materialize the packaged runtime as a Lake source package.
///
/// This exists for Lake projects that `require` `LeanSemanticSearch` and
/// build it themselves. It does not build the package.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticSearchSourcePackageRequest {
    /// Caller-owned cache root.
    pub cache_root: PathBuf,
    /// Lean toolchain label to write into the generated `lean-toolchain`.
    pub toolchain_label: String,
}

/// Built `LeanSemanticSearch` modules plus package provenance.
///
/// The paths come from a Lake build that finished, or from Lake's report that
/// the modules are current, and from Lake's answer to `lake env`. Put
/// [`lean_path`](Self::lean_path) on `LEAN_PATH` to import the modules, and
/// run [`driver`](Self::driver) to answer a search.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticSearchRuntime {
    package_root: PathBuf,
    lean_path: Vec<PathBuf>,
    driver: PathBuf,
    provenance: SemanticSearchRuntimeProvenance,
}

impl SemanticSearchRuntime {
    /// Canonical root of the built Lake package. Treat it as an opaque
    /// directory owned by this crate; a host that guards reads by directory
    /// guards this one.
    pub fn package_root(&self) -> &Path {
        &self.package_root
    }

    /// The directories of built `.olean` files that Lake puts on `LEAN_PATH`
    /// for this package, in Lake's order: dependencies first, the package
    /// last. Lake's own library directory is left out; Lean finds it in its
    /// sysroot. Join them with [`std::env::join_paths`].
    pub fn lean_path(&self) -> &[PathBuf] {
        &self.lean_path
    }

    /// The driver's run file, inside [`package_root`](Self::package_root).
    ///
    /// A host answers one search by running
    /// `<lean_sysroot>/bin/lean --run <driver> SETUP REQUEST` with
    /// [`lean_path`](Self::lean_path) on `LEAN_PATH` and `LEAN_SYSROOT` set
    /// to the sysroot. `SETUP` is a file holding what `lake setup-file`
    /// printed for the goal's source file; `REQUEST` is a file holding the
    /// contract crate's `DriverRequest` as JSON. The driver prints one line
    /// of JSON, which the contract crate's `DriverReply::parse` reads; it
    /// exits nonzero with a message on standard error when it cannot answer.
    pub fn driver(&self) -> &Path {
        &self.driver
    }

    /// Provenance recorded beside the package.
    pub fn provenance(&self) -> &SemanticSearchRuntimeProvenance {
        &self.provenance
    }
}

/// Materialized semantic-search source package plus provenance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticSearchSourcePackage {
    /// Materialized Lake project root. The caller should treat the path as an
    /// opaque dependency root owned by this crate.
    pub project_root: PathBuf,
    /// Runtime payload provenance for diagnostics and cache validation.
    pub provenance: SemanticSearchRuntimeProvenance,
}

/// Provenance recorded beside each materialized runtime package.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SemanticSearchRuntimeProvenance {
    /// Sidecar schema version.
    pub schema_version: u32,
    /// Runtime source digest.
    pub runtime_source_digest: String,
    /// Lake package name.
    pub package: String,
    /// Lake package name in the materialized package: a plain Lean identifier
    /// that downstream Lake projects `require`.
    pub materialized_package: String,
    /// Lean library/root module name.
    pub library: String,
    /// Requested Lean toolchain label.
    pub toolchain_label: String,
    /// Runtime crate version.
    pub crate_version: String,
    /// Whether `lean-toolchain` was generated during materialization.
    pub generated_toolchain_file: bool,
}

impl SemanticSearchRuntimeProvenance {
    fn new(toolchain_label: &str) -> Self {
        Self {
            schema_version: CACHE_SCHEMA_VERSION,
            runtime_source_digest: RUNTIME_SOURCE_DIGEST.to_owned(),
            package: PACKAGE_NAME.to_owned(),
            materialized_package: MATERIALIZED_PACKAGE_NAME.to_owned(),
            library: LIBRARY_NAME.to_owned(),
            toolchain_label: toolchain_label.to_owned(),
            crate_version: env!("CARGO_PKG_VERSION").to_owned(),
            generated_toolchain_file: true,
        }
    }
}

/// Failure to materialize, build or open the runtime package.
///
/// The message names the step that failed and ends with the tail of Lake's
/// output when Lake ran.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct Error(#[from] ErrorKind);

impl Error {
    /// Whether [`open`] found the modules missing or stale, so that [`build`]
    /// must run first.
    #[must_use]
    pub const fn needs_build(&self) -> bool {
        #[cfg(unix)]
        {
            matches!(self.0, ErrorKind::NeedsBuild { .. })
        }
        #[cfg(not(unix))]
        {
            false
        }
    }
}

impl From<SourcePackageError> for Error {
    fn from(source: SourcePackageError) -> Self {
        Self(source.into())
    }
}

#[derive(Debug, thiserror::Error)]
enum ErrorKind {
    #[error("{action} {}: {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{action} {}: {source}", path.display())]
    Json {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid semantic-search runtime payload: {0}")]
    InvalidRuntimePayload(String),
    #[error("semantic-search runtime source materialization failed: {source}")]
    SourcePackage {
        #[from]
        source: SourcePackageError,
    },
    #[cfg(unix)]
    #[error("could not run `lake {command}` in {}: {source}", package_root.display())]
    Spawn {
        command: String,
        package_root: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[cfg(unix)]
    #[error("`lake {command}` in {} {outcome}: {detail}", package_root.display())]
    Lake {
        command: String,
        package_root: PathBuf,
        outcome: LakeOutcome,
        detail: String,
    },
    #[cfg(unix)]
    #[error("`lake build --no-build {LIBRARY_NAME}` reports that {} needs a build", package_root.display())]
    NeedsBuild { package_root: PathBuf },
    #[cfg(unix)]
    #[error("could not learn the semantic-search runtime's import path from Lake: {source}")]
    LeanPath {
        #[source]
        source: LinkDiagnostics,
    },
}

/// How a Lake run that did not succeed ended.
#[cfg(unix)]
#[derive(Debug)]
enum LakeOutcome {
    Failed(ExitStatus),
    Cancelled,
    /// The run reached the caller's limit.
    TimedOut(Duration),
    DidNotStop,
}

#[cfg(unix)]
impl std::fmt::Display for LakeOutcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(status) => write!(formatter, "failed with {status}"),
            Self::Cancelled => formatter.write_str("was cancelled and stopped"),
            Self::TimedOut(limit) => write!(formatter, "ran past its {limit:?} limit and was stopped"),
            Self::DidNotStop => write!(
                formatter,
                "did not stop within {} s of a stop request and may still run",
                STOP_GRACE.as_secs()
            ),
        }
    }
}

/// Build the packaged runtime's Lean modules for one toolchain.
///
/// This materializes the package under the cache root, runs
/// `lake build LeanSemanticSearch` there with the Lake of `lean_sysroot`, and
/// then asks Lake for the import path with `lake env`. A file lock on the
/// cache entry makes calls on one cache take turns. Nothing may load the
/// modules while a build runs, so a host builds before it serves and then
/// uses [`open`]. The input's `timeout` limits the wait for the lock and,
/// on its own, the two Lake runs together; `cancelled` stops any of them
/// sooner.
///
/// # Errors
///
/// Returns [`Error`] on cancellation, materialization, timeout or Lake
/// failure, or when `lake env` gives no usable import path.
#[cfg(unix)]
pub fn build(input: SemanticSearchRuntimeBuild, cancelled: impl Fn() -> bool) -> Result<SemanticSearchRuntime, Error> {
    run_in_package(input, &["build", LIBRARY_NAME], &cancelled)
}

/// Open the runtime that [`build`] made, without building it.
///
/// Lake decides whether the modules are current: this runs
/// `lake build --no-build LeanSemanticSearch`, which builds nothing, and then
/// `lake env` for the import path. If the cache entry is missing, this writes
/// its source files first. The input's `timeout` limits the wait for the
/// lock and, on its own, the two Lake runs together.
///
/// # Errors
///
/// Returns [`Error`] on materialization or Lake failure, or when `lake env`
/// gives no usable import path. When the modules are missing or stale,
/// [`Error::needs_build`] is true.
#[cfg(unix)]
pub fn open(input: SemanticSearchRuntimeBuild) -> Result<SemanticSearchRuntime, Error> {
    run_in_package(input, &["build", "--no-build", LIBRARY_NAME], &|| false)
}

#[cfg(unix)]
fn run_in_package(
    input: SemanticSearchRuntimeBuild,
    args: &[&str],
    cancelled: &impl Fn() -> bool,
) -> Result<SemanticSearchRuntime, Error> {
    ensure_runtime_payload_source(Path::new(RUNTIME_SOURCE_ROOT))?;
    let provenance = SemanticSearchRuntimeProvenance::new(&input.toolchain_label);
    let request = source_package_request(input.cache_root, &input.toolchain_label, &provenance)?;
    let timeout = input.timeout;
    with_materialized_source_package(&request, timeout, cancelled, |materialized| {
        let package_root = canonicalize(&materialized.project_root, "resolve semantic-search runtime package")?;
        // Both Lake runs share one limit, counted from here.
        let started = Instant::now();
        let mut lake = Command::new(input.lean_sysroot.join("bin/lake"));
        lake.env("LEAN_SYSROOT", &input.lean_sysroot)
            .args(args)
            .current_dir(&package_root);
        let command = args.join(" ");
        let status = run_lake(lake, &command, &package_root, None, started, timeout, cancelled)?;
        if status.code() == Some(3) && args.contains(&"--no-build") {
            return Err(ErrorKind::NeedsBuild { package_root }.into());
        }
        if !status.success() {
            return Err(lake_error(&command, &package_root, LakeOutcome::Failed(status)).into());
        }
        let lean_path = lean_path(&package_root, &input.lean_sysroot, started, timeout, cancelled)?;
        let driver = package_root.join(DRIVER_FILE_NAME);
        Ok(SemanticSearchRuntime {
            package_root,
            lean_path,
            driver,
            provenance,
        })
    })
}

/// Ask Lake for the import path: run the `lake env` command that lean-rs
/// builds, under the build's limit and in a process group of its own, and
/// read its answer with lean-rs. A failed run is reported as a failed build
/// is.
#[cfg(unix)]
fn lean_path(
    package_root: &Path,
    lean_sysroot: &Path,
    started: Instant,
    limit: Duration,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<PathBuf>, ErrorKind> {
    let workspace = LakeWorkspace::new(package_root).lean_sysroot(lean_sysroot);
    let lake = workspace
        .lean_path_command()
        .map_err(|source| ErrorKind::LeanPath { source })?;
    let command = "env";
    let answer = package_root.join(LAKE_ENV_FILE_NAME);
    let status = run_lake(lake, command, package_root, Some(&answer), started, limit, cancelled)?;
    if !status.success() {
        return Err(lake_error(command, package_root, LakeOutcome::Failed(status)));
    }
    let stdout = fs::read(&answer).map_err(|source| ErrorKind::Io {
        action: "read what `lake env` printed",
        path: answer.clone(),
        source,
    })?;
    // Lake's messages are in the log; a successful answer is on stdout alone.
    let output = Output {
        status,
        stdout,
        stderr: Vec::new(),
    };
    workspace
        .read_lean_path(&output)
        .map_err(|source| ErrorKind::LeanPath { source })
}

/// Run Lake in its own process group and return its exit status. Standard
/// output goes to `answer` when the caller reads it, and otherwise to a fresh
/// log in the package root; standard error goes to the log, after what is
/// there when `answer` is given. Passing `limit` since `started`, or
/// cancellation, stops the whole group.
#[cfg(unix)]
fn run_lake(
    mut lake: Command,
    command: &str,
    package_root: &Path,
    answer: Option<&Path>,
    started: Instant,
    limit: Duration,
    cancelled: &impl Fn() -> bool,
) -> Result<ExitStatus, ErrorKind> {
    let spawn_error = |source| ErrorKind::Spawn {
        command: command.to_owned(),
        package_root: package_root.to_path_buf(),
        source,
    };
    let log_path = package_root.join(LAKE_LOG_FILE_NAME);
    let (stdout, stderr) = match answer {
        None => {
            let log = fs::File::create(&log_path).map_err(spawn_error)?;
            (log.try_clone().map_err(spawn_error)?, log)
        }
        Some(answer) => (
            fs::File::create(answer).map_err(spawn_error)?,
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path)
                .map_err(spawn_error)?,
        ),
    };
    lake.stdin(Stdio::null()).stdout(stdout).stderr(stderr);
    let mut group = OwnedCommandGroup::spawn(lake).map_err(spawn_error)?;
    // When a stop was asked for, and the outcome to report once the group
    // closes. `None` means Lake itself exited and only leftovers were stopped.
    let mut stopping: Option<(Instant, Option<LakeOutcome>)> = None;
    loop {
        if let Some(status) = group.try_wait().map_err(spawn_error)? {
            return match stopping {
                Some((_, Some(outcome))) => Err(lake_error(command, package_root, outcome)),
                _ => Ok(status),
            };
        }
        match &stopping {
            Some((asked, _)) if asked.elapsed() >= STOP_GRACE => {
                return Err(lake_error(command, package_root, LakeOutcome::DidNotStop));
            }
            Some(_) => {}
            None => {
                let reason = if cancelled() {
                    Some(Some(LakeOutcome::Cancelled))
                } else if started.elapsed() >= limit {
                    Some(Some(LakeOutcome::TimedOut(limit)))
                } else {
                    group.cleanup_pending().then_some(None)
                };
                if let Some(reason) = reason {
                    group.request_stop().map_err(spawn_error)?;
                    stopping = Some((Instant::now(), reason));
                }
            }
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(unix)]
fn lake_error(command: &str, package_root: &Path, outcome: LakeOutcome) -> ErrorKind {
    let log = fs::read(package_root.join(LAKE_LOG_FILE_NAME)).unwrap_or_default();
    ErrorKind::Lake {
        command: command.to_owned(),
        package_root: package_root.to_path_buf(),
        outcome,
        detail: lake_detail(&String::from_utf8_lossy(&log)),
    }
}

/// Lake's output on one line, cut to its last [`LAKE_DETAIL_CHARS`]
/// characters, where Lake prints its error summary.
#[cfg(unix)]
fn lake_detail(output: &str) -> String {
    let line = output.split_whitespace().collect::<Vec<_>>().join(" ");
    let skip = line.chars().count().saturating_sub(LAKE_DETAIL_CHARS);
    line.chars().skip(skip).collect()
}

/// Materialize the packaged runtime source package without building it.
///
/// It starts no compiler.
///
/// # Errors
///
/// Returns [`Error`] when cache materialization or provenance validation fails.
pub fn materialize_source_package(
    input: SemanticSearchSourcePackageRequest,
) -> Result<SemanticSearchSourcePackage, Error> {
    ensure_runtime_payload_source(Path::new(RUNTIME_SOURCE_ROOT))?;
    let provenance = SemanticSearchRuntimeProvenance::new(&input.toolchain_label);
    let request = source_package_request(input.cache_root, &input.toolchain_label, &provenance)?;
    let materialized = materialize_with_toolchain(&request)?;
    Ok(SemanticSearchSourcePackage {
        project_root: materialized.project_root,
        provenance,
    })
}

fn source_package_request(
    cache_root: PathBuf,
    toolchain_label: &str,
    provenance: &SemanticSearchRuntimeProvenance,
) -> Result<SourcePackageMaterializationRequest, Error> {
    Ok(SourcePackageMaterializationRequest {
        source_root: PathBuf::from(RUNTIME_SOURCE_ROOT),
        cache_root,
        package_name: PACKAGE_NAME.to_owned(),
        materialized_package_name: MATERIALIZED_PACKAGE_NAME.to_owned(),
        library_name: LIBRARY_NAME.to_owned(),
        source_digest: RUNTIME_SOURCE_DIGEST.to_owned(),
        // The SDK asks for a source identity beside the digest. The digest is
        // the only one this crate keeps, so it serves as both.
        source_revision: RUNTIME_SOURCE_DIGEST.to_owned(),
        crate_name: env!("CARGO_PKG_NAME").to_owned(),
        crate_version: env!("CARGO_PKG_VERSION").to_owned(),
        toolchain_label: toolchain_label.to_owned(),
        include_paths: vec![PathBuf::from(".")],
        generated_files: vec![
            GeneratedSourceFile {
                relative_path: PathBuf::from("lakefile.lean"),
                contents: materialized_lakefile_bytes()?,
            },
            GeneratedSourceFile {
                relative_path: PathBuf::from(SIDECAR_FILE_NAME),
                contents: semantic_sidecar_bytes(provenance)?,
            },
        ],
        sentinel_files: [
            "lakefile.lean",
            "LeanSemanticSearch.lean",
            "LeanSemanticSearch/Capability.lean",
            "LeanSemanticSearch/Driver.lean",
            DRIVER_FILE_NAME,
            "README.md",
            "VENDORING.md",
            "LICENSE-APACHE",
            "LICENSE-MIT",
            SIDECAR_FILE_NAME,
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect(),
    })
}

fn semantic_sidecar_bytes(provenance: &SemanticSearchRuntimeProvenance) -> Result<Vec<u8>, Error> {
    let bytes = serde_json::to_vec_pretty(provenance).map_err(|source| ErrorKind::Json {
        action: "encode semantic-search runtime provenance sidecar",
        path: PathBuf::from(SIDECAR_FILE_NAME),
        source,
    })?;
    Ok(bytes)
}

/// Refuses a payload whose Lake manifest names a package, so a build of the
/// payload fetches nothing. It is the one place search reads a Lake file.
fn ensure_zero_package_manifest(source_root: &Path) -> Result<(), Error> {
    let path = source_root.join("lake-manifest.json");
    let manifest: serde_json::Value =
        serde_json::from_slice(&read_file(&path, "read semantic-search runtime lake-manifest.json")?).map_err(
            |source| ErrorKind::Json {
                action: "decode semantic-search runtime lake-manifest.json",
                path: path.clone(),
                source,
            },
        )?;
    let packages = manifest
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            ErrorKind::InvalidRuntimePayload("lake-manifest.json must contain an array `packages`".to_owned())
        })?;
    if !packages.is_empty() {
        return Err(ErrorKind::InvalidRuntimePayload(
            "lake-manifest.json must remain zero-dependency (`packages: []`)".to_owned(),
        )
        .into());
    }
    Ok(())
}

/// The payload's lakefile with the package renamed to a plain Lean identifier.
/// The copied manifest keeps the old root name, which Lake does not compare
/// with the package's.
fn materialized_lakefile_bytes() -> Result<Vec<u8>, Error> {
    let lakefile = Path::new(RUNTIME_SOURCE_ROOT).join("lakefile.lean");
    let lakefile_text = read_to_string(&lakefile, "read materialized semantic-search lakefile")?;
    Ok(lakefile_text
        .replace(
            "package «lean-semantic-search» where",
            "package lean_semantic_search where",
        )
        .into_bytes())
}

fn ensure_runtime_payload_source(source_root: &Path) -> Result<(), Error> {
    for entry in WalkDir::new(source_root) {
        let entry =
            entry.map_err(|source| ErrorKind::InvalidRuntimePayload(format!("walk runtime payload: {source}")))?;
        let source_path = entry.path();
        let relative = source_path.strip_prefix(source_root).map_err(|source| {
            ErrorKind::InvalidRuntimePayload(format!(
                "compute runtime payload relative path for {}: {source}",
                source_path.display()
            ))
        })?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        if excluded_runtime_path(relative) {
            return Err(ErrorKind::InvalidRuntimePayload(format!(
                "packaged runtime contains excluded path {}",
                relative.display()
            ))
            .into());
        }
    }
    ensure_zero_package_manifest(source_root)?;
    Ok(())
}

fn excluded_runtime_path(relative: &Path) -> bool {
    relative
        .components()
        .any(|component| component.as_os_str() == ".lake" || component.as_os_str() == "LeanSemanticSearchTest")
        || relative == Path::new("lean-toolchain")
        || relative == Path::new("Main.lean")
        || relative == Path::new("LeanSemanticSearchTest.lean")
        || relative
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| matches!(extension, "olean" | "ilean" | "c" | "so" | "dylib" | "a"))
}

fn read_file(path: &Path, action: &'static str) -> Result<Vec<u8>, Error> {
    Ok(fs::read(path).map_err(|source| ErrorKind::Io {
        action,
        path: path.to_path_buf(),
        source,
    })?)
}

fn read_to_string(path: &Path, action: &'static str) -> Result<String, Error> {
    Ok(fs::read_to_string(path).map_err(|source| ErrorKind::Io {
        action,
        path: path.to_path_buf(),
        source,
    })?)
}

#[cfg(unix)]
fn canonicalize(path: &Path, action: &'static str) -> Result<PathBuf, Error> {
    Ok(fs::canonicalize(path).map_err(|source| ErrorKind::Io {
        action,
        path: path.to_path_buf(),
        source,
    })?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;

    use sha2::{Digest, Sha256};
    use walkdir::WalkDir;

    use super::{
        Error, ErrorKind, LIBRARY_NAME, MATERIALIZED_PACKAGE_NAME, PACKAGE_NAME, RUNTIME_SOURCE_DIGEST,
        RUNTIME_SOURCE_ROOT, SIDECAR_FILE_NAME, SemanticSearchRuntimeProvenance, SemanticSearchSourcePackageRequest,
        excluded_runtime_path, materialize_source_package,
    };

    fn temp_cache() -> Result<tempfile::TempDir, String> {
        tempfile::tempdir().map_err(|error| error.to_string())
    }

    fn read_string(path: &Path) -> Result<String, String> {
        fs::read_to_string(path).map_err(|error| error.to_string())
    }

    /// Digest of the payload by the `lean/VENDORING.md` rule: SHA-256 over the
    /// path-sorted `shasum -a 256` lines of each digested file, named by its
    /// repository path.
    fn runtime_source_digest(source_root: &Path) -> Result<String, String> {
        let mut lines = Vec::new();
        for entry in WalkDir::new(source_root) {
            let entry = entry.map_err(|error| error.to_string())?;
            let relative = entry
                .path()
                .strip_prefix(source_root)
                .map_err(|error| error.to_string())?;
            let name = relative.to_string_lossy();
            if !entry.file_type().is_file()
                || excluded_runtime_path(relative)
                || name == "README.md"
                || name == "VENDORING.md"
            {
                continue;
            }
            let path = if name == "LICENSE-APACHE" || name == "LICENSE-MIT" {
                name.into_owned()
            } else {
                format!("lean/{name}")
            };
            let bytes = fs::read(entry.path()).map_err(|error| error.to_string())?;
            lines.push((path, hex_lower(&Sha256::digest(bytes))));
        }
        lines.sort();
        let mut outer = Sha256::new();
        for (path, digest) in lines {
            outer.update(format!("{digest}  {path}\n"));
        }
        Ok(hex_lower(&outer.finalize()))
    }

    fn hex_lower(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(bytes.len().saturating_mul(2));
        for byte in bytes {
            for nibble in [byte >> 4, byte & 0x0f] {
                out.push(DIGITS.get(usize::from(nibble)).map_or('?', |digit| char::from(*digit)));
            }
        }
        out
    }

    #[test]
    fn runtime_source_digest_matches_recorded_value() -> Result<(), String> {
        let digest = runtime_source_digest(Path::new(RUNTIME_SOURCE_ROOT))?;
        assert_eq!(digest, RUNTIME_SOURCE_DIGEST);
        Ok(())
    }

    #[test]
    fn materialization_writes_toolchain_and_provenance() -> Result<(), String> {
        let temp = temp_cache()?;
        let toolchain = "leanprover/lean4:v4.36.0".to_owned();
        let package = materialize_source_package(SemanticSearchSourcePackageRequest {
            cache_root: temp.path().to_path_buf(),
            toolchain_label: toolchain.clone(),
        })
        .map_err(|error| error.to_string())?;

        assert_eq!(
            read_string(&package.project_root.join("lean-toolchain"))?.trim(),
            toolchain
        );
        assert!(
            read_string(&package.project_root.join("lakefile.lean"))?.contains("package lean_semantic_search where")
        );
        assert!(
            package
                .project_root
                .join("LeanSemanticSearch/Capability.lean")
                .is_file()
        );
        assert!(package.project_root.join(super::DRIVER_FILE_NAME).is_file());
        assert!(package.project_root.join("LeanSemanticSearch/Driver.lean").is_file());
        assert!(!package.project_root.join("Main.lean").exists());
        assert!(!package.project_root.join("LeanSemanticSearchTest.lean").exists());
        assert!(!package.project_root.join("LeanSemanticSearchTest").exists());

        assert_eq!(
            read_string(&package.project_root.join("lake-manifest.json"))?,
            read_string(&Path::new(RUNTIME_SOURCE_ROOT).join("lake-manifest.json"))?,
            "materialization copies the payload's manifest unchanged"
        );

        let sidecar: SemanticSearchRuntimeProvenance =
            serde_json::from_str(&read_string(&package.project_root.join(SIDECAR_FILE_NAME))?)
                .map_err(|error| error.to_string())?;
        assert_eq!(sidecar.runtime_source_digest, RUNTIME_SOURCE_DIGEST);
        assert_eq!(sidecar.package, PACKAGE_NAME);
        assert_eq!(sidecar.materialized_package, MATERIALIZED_PACKAGE_NAME);
        assert_eq!(sidecar.library, LIBRARY_NAME);
        assert_eq!(sidecar.toolchain_label, toolchain);
        assert_eq!(sidecar, package.provenance);
        Ok(())
    }

    #[test]
    fn a_payload_that_names_a_package_is_refused() -> Result<(), String> {
        let temp = temp_cache()?;
        fs::write(
            temp.path().join("lake-manifest.json"),
            r#"{"version": "1.2.0", "packages": [{"type": "path", "name": "dependency"}]}"#,
        )
        .map_err(|error| error.to_string())?;
        let error = super::ensure_zero_package_manifest(temp.path())
            .err()
            .ok_or("a manifest that names a package is refused")?;
        assert!(matches!(error, Error(ErrorKind::InvalidRuntimePayload(_))), "{error}");
        super::ensure_zero_package_manifest(Path::new(RUNTIME_SOURCE_ROOT)).map_err(|error| error.to_string())
    }

    #[test]
    fn warm_materialization_reuses_existing_entry() -> Result<(), String> {
        let temp = temp_cache()?;
        let request = SemanticSearchSourcePackageRequest {
            cache_root: temp.path().to_path_buf(),
            toolchain_label: "leanprover/lean4:v4.36.0".to_owned(),
        };
        let first = materialize_source_package(request.clone()).map_err(|error| error.to_string())?;
        let marker = first.project_root.join("warm-marker");
        fs::write(&marker, b"warm").map_err(|error| error.to_string())?;
        let second = materialize_source_package(request).map_err(|error| error.to_string())?;
        assert_eq!(first.project_root, second.project_root);
        assert!(marker.is_file(), "warm cache entry should not be recopied");
        Ok(())
    }

    #[test]
    fn semantic_provenance_sidecar_mismatch_rematerializes_entry() -> Result<(), String> {
        let temp = temp_cache()?;
        let request = SemanticSearchSourcePackageRequest {
            cache_root: temp.path().to_path_buf(),
            toolchain_label: "leanprover/lean4:v4.36.0".to_owned(),
        };
        let first = materialize_source_package(request.clone()).map_err(|error| error.to_string())?;
        let marker = first.project_root.join("warm-marker");
        fs::write(&marker, b"warm").map_err(|error| error.to_string())?;
        fs::write(first.project_root.join(SIDECAR_FILE_NAME), b"{}").map_err(|error| error.to_string())?;

        let second = materialize_source_package(request).map_err(|error| error.to_string())?;
        assert_eq!(first.project_root, second.project_root);
        assert!(
            !marker.exists(),
            "semantic provenance mismatch should force rematerialization"
        );
        let sidecar: SemanticSearchRuntimeProvenance =
            serde_json::from_str(&read_string(&second.project_root.join(SIDECAR_FILE_NAME))?)
                .map_err(|error| error.to_string())?;
        assert_eq!(sidecar, second.provenance);
        Ok(())
    }

    /// A Lean sysroot whose `bin/lake` is the given shell script, with the
    /// library directory real Lake ends its `LEAN_PATH` with.
    #[cfg(unix)]
    fn fake_sysroot(root: &Path, script: &str) -> Result<PathBuf, String> {
        use std::os::unix::fs::PermissionsExt as _;
        let sysroot = root.join("sysroot");
        let library = sysroot.join("lib/lean");
        fs::create_dir_all(&library).map_err(|error| error.to_string())?;
        fs::write(library.join("Lake.olean"), b"").map_err(|error| error.to_string())?;
        let bin = sysroot.join("bin");
        fs::create_dir_all(&bin).map_err(|error| error.to_string())?;
        let lake = bin.join("lake");
        fs::write(&lake, format!("#!/bin/sh\n{script}\n")).map_err(|error| error.to_string())?;
        fs::set_permissions(&lake, fs::Permissions::from_mode(0o755)).map_err(|error| error.to_string())?;
        Ok(sysroot)
    }

    /// What a fake `lake env` prints: a dependency's modules and the
    /// package's, then the toolchain's library, in the order real Lake uses.
    #[cfg(unix)]
    const FAKE_LAKE_ENV: &str = r#"echo "LEAN_PATH=/dependency/modules:$(pwd -P)/modules:$LEAN_SYSROOT/lib/lean""#;

    /// A fake Lake that sleeps in one command, `build` or `env`, and answers
    /// at once otherwise.
    #[cfg(unix)]
    fn lake_slow_in(stage: &str) -> String {
        format!(r#"if [ "$1" = {stage} ]; then sleep 30; fi; {FAKE_LAKE_ENV}"#)
    }

    /// A build request on the test's cache with a limit no test reaches by
    /// accident.
    #[cfg(unix)]
    fn runtime_build(root: &Path, lean_sysroot: PathBuf) -> super::SemanticSearchRuntimeBuild {
        super::SemanticSearchRuntimeBuild {
            cache_root: root.join("cache"),
            toolchain_label: "leanprover/lean4:v4.36.0".to_owned(),
            lean_sysroot,
            timeout: std::time::Duration::from_secs(120),
        }
    }

    #[test]
    #[cfg(unix)]
    fn cancelled_build_never_materializes_or_launches() -> Result<(), String> {
        let temp = temp_cache()?;
        let sysroot = temp.path().join("missing-sysroot");
        let result = super::build(runtime_build(temp.path(), sysroot), || true);
        assert!(matches!(
            result,
            Err(Error(ErrorKind::SourcePackage {
                source: lean_toolchain::SourcePackageError::Io { source, .. },
            })) if source.kind() == std::io::ErrorKind::Interrupted
        ));
        let entries =
            fs::read_dir(temp.path().join("cache").join(RUNTIME_SOURCE_DIGEST)).map_err(|error| error.to_string())?;
        for entry in entries {
            assert!(!entry.map_err(|error| error.to_string())?.path().is_dir());
        }
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn open_returns_current_modules_and_reports_a_needed_build() -> Result<(), String> {
        let temp = temp_cache()?;
        let current = fake_sysroot(temp.path(), &format!(r#"if [ "$1" = env ]; then {FAKE_LAKE_ENV}; fi"#))?;
        let runtime = super::open(runtime_build(temp.path(), current)).map_err(|error| error.to_string())?;
        assert_eq!(
            runtime.lean_path(),
            [
                PathBuf::from("/dependency/modules"),
                runtime.package_root().join("modules")
            ],
            "the import path is Lake's, in its order, without the toolchain's library"
        );
        assert_eq!(
            runtime.driver(),
            runtime.package_root().join("LeanSemanticSearchDriver.lean")
        );
        assert!(runtime.driver().is_file());
        let log = read_string(&runtime.package_root().join(super::LAKE_LOG_FILE_NAME))?;
        assert!(log.is_empty());

        let stale = fake_sysroot(temp.path(), "echo \"$@\"; exit 3")?;
        let error = super::open(runtime_build(temp.path(), stale))
            .err()
            .ok_or("Lake reports a needed build")?;
        assert!(error.needs_build(), "{error}");
        let log = read_string(&runtime.package_root().join(super::LAKE_LOG_FILE_NAME))?;
        assert_eq!(log.trim(), "build --no-build LeanSemanticSearch");
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn a_failed_lake_run_reports_the_end_of_its_output() -> Result<(), String> {
        let temp = temp_cache()?;
        let failing = fake_sysroot(temp.path(), "echo progress; echo 'error: build failed' >&2; exit 1")?;
        let error = super::build(runtime_build(temp.path(), failing), || false)
            .err()
            .ok_or("Lake fails")?;
        assert!(!error.needs_build());
        let message = error.to_string();
        assert!(message.contains("`lake build LeanSemanticSearch`"), "{message}");
        assert!(message.contains("failed with exit status: 1"), "{message}");
        assert!(message.ends_with("progress error: build failed"), "{message}");

        // A failed `lake env` ends with its messages, after the build's.
        let failing = fake_sysroot(
            temp.path(),
            r#"if [ "$1" = env ]; then echo 'error: no workspace' >&2; exit 1; fi; echo built"#,
        )?;
        let error = super::build(runtime_build(temp.path(), failing), || false)
            .err()
            .ok_or("`lake env` fails")?;
        let message = error.to_string();
        assert!(message.contains("`lake env`"), "{message}");
        assert!(message.contains("failed with exit status: 1"), "{message}");
        assert!(message.ends_with("built error: no workspace"), "{message}");
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn an_unusable_import_path_answer_is_an_error() -> Result<(), String> {
        let temp = temp_cache()?;
        let lake = fake_sysroot(temp.path(), r#"if [ "$1" = env ]; then echo "PATH=/bin"; fi"#)?;
        let error = super::build(runtime_build(temp.path(), lake), || false)
            .err()
            .ok_or("Lake names no import path")?;
        assert!(
            matches!(
                &error,
                Error(ErrorKind::LeanPath {
                    source: lean_toolchain::LinkDiagnostics::LakeAnswerInvalid { .. },
                })
            ),
            "{error}"
        );
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn cancellation_stops_a_running_lake() -> Result<(), String> {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        for stage in ["build", "env"] {
            let temp = temp_cache()?;
            let slow = fake_sysroot(temp.path(), &lake_slow_in(stage))?;
            let cancelled = Arc::new(AtomicBool::new(false));
            let signal = Arc::clone(&cancelled);
            let canceller = thread::spawn(move || {
                thread::sleep(std::time::Duration::from_millis(300));
                signal.store(true, Ordering::SeqCst);
            });
            let started = std::time::Instant::now();
            let error = super::build(runtime_build(temp.path(), slow), || cancelled.load(Ordering::SeqCst))
                .err()
                .ok_or("the run is cancelled")?;
            canceller.join().map_err(|_| "canceller panicked".to_owned())?;
            let message = error.to_string();
            assert!(message.contains(&format!("`lake {stage}")), "{message}");
            assert!(message.contains("was cancelled and stopped"), "{message}");
            assert!(started.elapsed() < std::time::Duration::from_secs(10));
        }
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn the_callers_timeout_stops_a_running_lake() -> Result<(), String> {
        for stage in ["build", "env"] {
            let temp = temp_cache()?;
            let slow = fake_sysroot(temp.path(), &lake_slow_in(stage))?;
            let mut input = runtime_build(temp.path(), slow);
            input.timeout = std::time::Duration::from_millis(300);
            let started = std::time::Instant::now();
            let error = super::build(input, || false).err().ok_or("the run times out")?;
            assert!(!error.needs_build());
            let message = error.to_string();
            assert!(message.contains(&format!("`lake {stage}")), "{message}");
            assert!(
                message.contains("ran past its 300ms limit and was stopped"),
                "{message}"
            );
            assert!(started.elapsed() < std::time::Duration::from_secs(10));
        }
        Ok(())
    }

    /// `lake env` gets what the build left of the limit, not a limit of its
    /// own: each run fits in the limit alone, and the two together do not.
    #[test]
    #[cfg(unix)]
    fn one_limit_covers_both_lake_runs() -> Result<(), String> {
        let temp = temp_cache()?;
        let lake = fake_sysroot(
            temp.path(),
            &format!(r#"case "$1" in build) sleep 1 ;; env) sleep 2; {FAKE_LAKE_ENV} ;; esac"#),
        )?;
        let mut input = runtime_build(temp.path(), lake);
        input.timeout = std::time::Duration::from_millis(2500);
        let error = super::build(input, || false)
            .err()
            .ok_or("the two runs pass the limit")?;
        let message = error.to_string();
        assert!(message.contains("`lake env`"), "{message}");
        assert!(message.contains("ran past its 2.5s limit and was stopped"), "{message}");
        Ok(())
    }

    /// While one build holds the cache entry, another gives up on the lock
    /// when its own timeout passes.
    #[test]
    #[cfg(unix)]
    fn the_callers_timeout_limits_the_wait_for_the_lock() -> Result<(), String> {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let temp = temp_cache()?;
        let running = temp.path().join("lake-is-running");
        let holder = fake_sysroot(
            &temp.path().join("holder"),
            &format!("touch '{}'; sleep 30", running.display()),
        )?;
        let input = runtime_build(temp.path(), holder);
        let stop = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&stop);
        let first = thread::spawn(move || super::build(input, || signal.load(Ordering::SeqCst)).map(|_| ()));
        let waited = std::time::Instant::now();
        while !running.exists() && waited.elapsed() < std::time::Duration::from_secs(10) {
            thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut second = runtime_build(temp.path(), temp.path().join("unused-sysroot"));
        second.timeout = std::time::Duration::from_millis(300);
        let second = super::build(second, || false);
        stop.store(true, Ordering::SeqCst);
        let first = first.join().map_err(|_| "the first build panicked".to_owned())?;
        assert!(running.exists(), "the first build never ran Lake");
        assert!(
            matches!(
                &second,
                Err(Error(ErrorKind::SourcePackage {
                    source: lean_toolchain::SourcePackageError::Io { source, .. },
                })) if source.kind() == std::io::ErrorKind::TimedOut
            ),
            "{second:?}"
        );
        assert!(first.is_err(), "the first build was cancelled");
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn lake_detail_keeps_the_end_of_the_output_on_one_line() {
        let output = format!("{}\nerror: build failed\nstderr detail\n", "progress ".repeat(1000));
        let detail = super::lake_detail(&output);
        assert!(!detail.contains('\n'));
        assert_eq!(detail.chars().count(), super::LAKE_DETAIL_CHARS);
        assert!(detail.ends_with("error: build failed stderr detail"));
    }

    #[test]
    fn concurrent_materialization_serializes_same_entry() -> Result<(), String> {
        let temp = temp_cache()?;
        let cache_root = temp.path().to_path_buf();
        let toolchain = "leanprover/lean4:v4.36.0".to_owned();
        let handles = (0..8)
            .map(|_| {
                let cache_root = cache_root.clone();
                let toolchain = toolchain.clone();
                thread::spawn(move || {
                    materialize_source_package(SemanticSearchSourcePackageRequest {
                        cache_root,
                        toolchain_label: toolchain,
                    })
                    .map_err(|error| error.to_string())
                    .map(|package| package.project_root)
                })
            })
            .collect::<Vec<_>>();

        let mut roots = Vec::<PathBuf>::new();
        for handle in handles {
            let root = handle
                .join()
                .map_err(|_| "materialization thread panicked".to_owned())??;
            roots.push(root);
        }
        let first = roots
            .first()
            .ok_or_else(|| "expected at least one materialization result".to_owned())?;
        assert!(roots.iter().all(|root| root == first));
        assert!(first.join(SIDECAR_FILE_NAME).is_file());
        assert!(first.join("LeanSemanticSearch/Capability.lean").is_file());
        Ok(())
    }
}
