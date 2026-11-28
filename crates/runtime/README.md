# lean-semantic-search-runtime

Ships the Lean package of [lean-semantic-search](https://github.com/jcreinhold/lean-semantic-search), builds it with
Lake under a cache root the host owns, and names the driver that a host runs and the import path it runs with. It starts
no Lean process; the host runs the driver.

## Use it

```toml
[dependencies]
lean-semantic-search-runtime = "0.11"
```

```rust
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use lean_semantic_search_runtime::{SemanticSearchRuntimeBuild, build, open};

let sysroot = PathBuf::from("/path/to/elan/toolchain");
let input = SemanticSearchRuntimeBuild {
    cache_root: PathBuf::from("/path/to/host-owned/semantic-runtime-cache"),
    toolchain_label: "leanprover/lean4:v4.36.0".to_owned(),
    lean_sysroot: sysroot.clone(),
    timeout: Duration::from_secs(600),
};
// Once, before serving:
build(input.clone(), || false)?;
// Then, while serving:
let runtime = open(input)?;
// For each search, with the SETUP and REQUEST files the host wrote:
let output = Command::new(sysroot.join("bin/lean"))
    .env("LEAN_PATH", std::env::join_paths(runtime.lean_path())?)
    .env("LEAN_SYSROOT", &sysroot)
    .arg("--run")
    .arg(runtime.driver())
    .args(["setup.json", "request.json"])
    .output()?;
```

`build` and `open` run only on Unix. `build` runs `lake build LeanSemanticSearch` and then `lake env`, each in its own
process group; the two share the input's `timeout`, and it or the cancel predicate stops the group. `open` builds
nothing; `Error::needs_build` says when the modules need a build. `lean_path()` holds the directories Lake puts on
`LEAN_PATH`. `DriverReply::parse`, in `lean-semantic-search-contract`, checks and reads `output.stdout`.

## Read next

- [The project README](https://github.com/jcreinhold/lean-semantic-search/blob/main/README.md), with an example and the
  versions
- [The driver](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture.md#driver): its request,
  its reply and its entry points
- [The runtime](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture.md#runtime): the payload,
  the cache entry, the lock, the timeout, and each invariant with its test

## License

Licensed under MIT or Apache-2.0, at your option.
