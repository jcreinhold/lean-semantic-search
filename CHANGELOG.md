# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The release workflow extracts the section matching a `vX.Y.Z` tag into the GitHub Release body, so every tagged version
must have a corresponding `## [X.Y.Z]` section here.

## [Unreleased]

## [0.16.0]

### Changed

- Breaking: the runtime now converts `SourcePackageError` from `lean-toolchain` 0.19.0. Callers that use this
  conversion must update their direct dependency to 0.19.
- The new Lake package version changes the runtime source digest. Lean stays at 4.37.0. Feature extraction and ranking
  are unchanged.

### Internal

- `cargo deny` rejects versions of `lean-toolchain` and `lean-rs-abi` below 0.19.

## [0.15.0]

### Changed

- Breaking: the runtime now converts `SourcePackageError` from `lean-toolchain` 0.18.0. Callers that use this
  conversion must update their direct dependency to 0.18.
- The Lake package version changes the runtime source digest. Lean stays at 4.37.0. Feature extraction and ranking
  are unchanged.

### Internal

- `cargo deny` rejects versions of `lean-toolchain` and `lean-rs-abi` below 0.18.

## [0.14.0]

### Changed

- Breaking: the runtime now accepts `SourcePackageError` from `lean-toolchain` 0.17.0 in its `From` implementation.
  Callers that use this conversion must update their direct dependency too.
- The Lake package version changes the runtime source digest. Lean stays at 4.37.0 and the feature and ranking
  versions are unchanged.

## [0.13.0]

### Added

- Lean callers can use `LeanSemanticSearch.LeanCompat.kindOfConstant` to classify declarations exactly as search does.

### Changed

- Breaking: the Lean package now targets Lean 4.37.0 only. The runtime uses `lean-toolchain` 0.16.0.
- The classifier export and Lake version bump change the runtime source digest. Fingerprints, command formats and
  ranking stay the same.

### Internal

- `cargo deny` rejects `lean-toolchain` and `lean-rs-abi` below 0.16 so older SDK types cannot enter the build.

## [0.12.0]

### Changed

- Breaking: builds against lean-rs 0.15 (`lean-toolchain` 0.15.0); `cargo deny` refuses older lean-rs crates.

## [0.11.0]

### Changed

- Breaking: builds against lean-rs 0.14 (`lean-toolchain` 0.14.0); `cargo deny` refuses older lean-rs crates.

## [0.10.0]

### Added

- The runtime ships a Lean driver. A host runs `lean --run <driver> SETUP REQUEST` with
  `SemanticSearchRuntime::lean_path()` on `LEAN_PATH`, where `driver()` names the run file, `SETUP` holds what
  `lake setup-file` printed for the goal's source file, and `REQUEST` holds a `DriverRequest`. The driver installs the
  request's roots as the module search path, answers the proof-goal and declaration requests, and prints both envelopes
  as one line of JSON. `lake build LeanSemanticSearch` compiles it with the rest of the library.
- `DriverRequest`, `DriverReply` and `ReplyError` in the contract. `DriverReply::parse` reads the driver's output and is
  the one check on it: each envelope must carry the contract's schema, command and feature versions. The driver does not
  check its own reply or bound its output; the host's capture limit bounds it.
- `Capability.declarationResponse` and `Capability.proofGoalResponse`, which answer the two commands with complete
  envelopes from parsed JSON.
- `merge_hits` in retrieval, the one rule that merges retrieval's candidates with a host's lexical declaration search
  for the same goal. It takes `LexicalHit` rows, each a full name and a `NameMatch` (`Exact`, `Prefix`, `Substring`, or
  none for a search by conclusion head or required constants), in the host's order, and the candidates' full names in
  rank order. It returns one `MergedHit` per name: exact name matches first, then the candidates in rank order, then the
  other lexical rows in the host's order, each with the positions of the input rows that found it. It computes no score
  and drops nothing.

### Changed

- Breaking: builds against lean-rs 0.13 (`lean-toolchain` 0.13.0); `cargo deny` refuses older lean-rs crates. lean-rs no
  longer reads the payload's Lake manifest, so `ensure_zero_package_manifest` is the one check that it names no package.
- Breaking: `SemanticSearchRuntime::lean_path()` replaces `module_dir()`. After `lake build`, `build` and `open` run
  `lake env`, which builds nothing, and `lean_path()` holds the directories Lake puts on `LEAN_PATH` for the package,
  dependencies first, without Lake's own library directory. Join them with `std::env::join_paths` for `LEAN_PATH`. The
  runtime no longer names a directory under `.lake` itself. A `lake env` that fails, runs past the limit or prints no
  usable `LEAN_PATH` is an error. Its standard output goes to `lake-env.txt` in the package root and its standard error
  to the end of `lake-output.log`.
- Breaking: each declaration row (`FeatureRow`) carries `module`, the module that defines the declaration; `name`, its
  full Lean name; and `kind`, a `DeclarationKind`. Lean reads the kind from the declaration: `axiom`, `definition`,
  `theorem`, `opaque`, `quot`, `inductive`, `constructor`, `recursor`, or `instance`, which a definition or theorem
  registered as an instance reports. Callers read `module` and `name` instead of parsing `declaration_id`. The
  declaration command version moves to `declaration_features.v2`; the feature version stays `features.roles.v3`.
- Breaking: `SemanticSearchRuntimeBuild` has a `timeout` field in place of the fixed two-minute limit. It limits the
  wait for the cache entry's lock and, on its own, the Lake runs of `build` or `open`, which share it: `lake build` and
  then `lake env`. A Lake run past it is stopped with its process group, and the error names the limit.
- The materialized runtime package keeps the payload's Lake manifest unchanged; only the lakefile renames the package.
  The runtime no longer parses the manifest to rename it, since Lake does not compare its root name with the package's.
- The design notes are one file, `docs/architecture.md`: the goal, the requirements, who owns what, and each invariant
  with the test that checks it. The notes under `docs/architecture/` are gone, and the crate READMEs link to its
  sections.

### Fixed

- The doc of `Retrieval::candidates` said the requested limit bounds it. Each of the two lanes keeps its best `limit`,
  so it holds at most twice `limit`; the docs of `candidates` and `retrieve_across` now say so.

## [0.9.0]

### Changed

- Breaking: builds against lean-rs 0.12 (`lean-toolchain` 0.12.0); `cargo deny` refuses older lean-rs crates.
- Breaking: `build_cached_with_writer` is gone. `build(input, cancelled)` runs `lake build LeanSemanticSearch` in the
  materialized package, in its own process group, with a two-minute limit; a timeout or cancellation stops the whole
  group. `open(input)` runs `lake build --no-build LeanSemanticSearch`, so Lake decides whether the modules are current,
  and `Error::needs_build` reports a missing or stale build. A host builds before it serves and then opens. Lake's
  output goes to `lake-output.log` in the package root, and an error ends with its last 2,000 characters.
- Breaking: `Error` no longer carries the SDK's `WriterFailure`; lean-rs 0.12 removes the shared writer.
- The opt-in runtime build test needs only `LEAN_SEMANTIC_SEARCH_RUNTIME_SYSROOT`. It checks that `open` reports a
  needed build first, then builds cold and warm and opens.

### Removed

- Breaking: the `lean-semantic-search-store` crate and its SQLite design note. Its only user, lean-dup, now keeps the
  store as a private module of its index crate. The `Corpus` trait stays in `retrieval`.

## [0.8.0]

### Changed

- Breaking: the runtime depends on `lean-toolchain` 0.11. Callers pass a writer and read `WriterFailure` from that
  release.
- Breaking: `build_cached_with_writer` now runs `lake build LeanSemanticSearch` under the writer and lets Lake decide
  what is stale. It no longer links a shared library, writes an SDK capability manifest, or keeps a macOS runpath cache
  per sysroot. `SemanticSearchRuntime` fields are private; read `package_root()`, `module_dir()` (the built `.olean`
  directory for `LEAN_PATH`) and `provenance()`. `Error` is opaque: its message names the failed step and its source
  chain keeps the SDK's `WriterFailure`.
- The opt-in runtime build test reads the writer helper from `LEAN_RS_WRITER_EXECUTABLE`, the SDK's current name, in
  place of `LEAN_HOST_MCP_WRITER_EXECUTABLE`, which lean-rs 0.11 removes.
- Breaking: `DECLARATION_FEATURES_COMMAND` and `PROOF_GOAL_FEATURES_COMMAND` moved from the deleted capability crate to
  `lean-semantic-search-contract`, beside the command versions.
- Breaking: `Capability.declarationFeatures` is a plain Lean function with no `@[export]` symbol.
  `GoalElaboration.runWithSetup` is the only proof-goal entry point. Runtime source digest updated.

### Removed

- Breaking: runtime `build_cached` (the SDK's own writer selection), `SemanticSearchRuntime::dependency`, the public
  `PACKAGE_NAME` constant and `compute_runtime_source_digest`. The runtime crate no longer depends on
  `lean-rs-worker-protocol` or `lean-semantic-search-capability`.
- Breaking: the FFI worker capability. The `lean-semantic-search-capability` crate is gone with its export names,
  metadata, doctor report and empty-response helpers. In Lean: the `metadata`, `doctor`, `proofGoalFeatures` and stub
  `streamDeclarationFeatures` exports, `GoalElaboration.run`, and `LeanCompat.selectGoalSnapshot`, the path that
  elaborated against the ambient search path without a Lake setup. In the contract: `CommandMetadata`, `CapabilityFact`,
  `CapabilityMetadata`, `DoctorReport`, `StreamSummary` and `CommandResponse::empty`.
- The opt-in native worker search smoke (`crates/retrieval/tests/native_search.rs`) and the opt-in Python setup
  regression (`tests/goal_setup.py`). Both drove SDK worker or host behavior that this repository does not own.
- Breaking: `ModuleSpec::source_root` in the contract and the Lean request field it filled. Extraction never read it.
  Lean and the contract's deserializer still ignore a `source_root` key in request JSON.
- The unused declaration timing in Lean: `ModuleExtraction.RunStats`, `RunOutput`, `withDeclSourcesProfiled` and
  `DeclarationFeatures.runProfiled`. `ModuleExtraction.declSources` returns the accepted declarations. Runtime source
  digest updated.
- Breaking: the store's cache layer: `Store::open_fresh`, `open_latest_fresh`, `CacheMiss`, `CorpusLookup`,
  `set_latest`, `latest_name`, `latest_index_path`, `index_path`, `corpus_dir`, `cleanup`, `CleanupMode`,
  `CleanupReport` and `CleanupEntry`. No consumer called them. Callers compare `Store::corpus_token`, `schema_version`
  and `policy_version` themselves and own their cache directories.
- Breaking: runtime `SOURCE_REVISION` and `SemanticSearchRuntimeProvenance::source_revision`. The constant named a
  commit that later payload changes never updated. The runtime passes `RUNTIME_SOURCE_DIGEST` as the SDK's source
  identity, and the provenance sidecar moves to schema version 2.

### Fixed

- Concurrent `StoreBuilder`s for one destination no longer break each other. Each build writes its own randomly named
  temp file, `<name>.<random>.building`, beside the destination in place of the shared `<path>.building`, and the last
  to publish wins. A build killed before it publishes leaves its temp file behind, and the next build no longer clears
  it. The store crate now depends on `tempfile` outside tests.
- Proof-goal elaboration reads the whole file, header included, as `lean` does. It parsed the header and then elaborated
  only the body in a new input context, so commands and linters that read the file saw it without its header, and error
  messages carried body lines. Goal ids are unchanged. Error details now skip the messages Lean marks silent, such as a
  formatter plugin's records. Runtime source digest updated.

## [0.7.9]

### Added

- A Lean-only setup-aware goal feature entry point for supervised processes, preserving Lake-selected options, imports,
  artifacts and plugins. The existing capability/FFI contract is unchanged. Runtime source digest updated.

## [0.7.8]

### Changed

- Updated the pinned Lean toolchain to `leanprover/lean4:v4.36.0`. Feature requests on Lean 4.36 reject duplicate JSON
  keys through the existing invalid-request diagnostic.
- Use the published lean-rs 0.10.1 SDK. Runtime builds retain source-entry custody through artifact publication and
  expose an explicit shared-writer API with typed cancellation and cleanup failures.
- Keep macOS linked runtime caches separate by canonical sysroot and supply that sysroot's library runpath.
- Update bundled SQLite through rusqlite 0.41 to address RUSTSEC-2026-0459.

### Fixed

- Empty Rust declaration selectors now omit the optional JSON field for discovery. Explicit JSON empty arrays still
  select no declarations, preserving intentional empty scopes in downstream callers.

## [0.7.7]

### Changed

- Bumped the pinned Lean toolchain to `leanprover/lean4:v4.35.0` and raised the `lean-rs-worker-protocol` and
  `lean-toolchain` requirements to `0.9.4`, the first `lean-rs` release whose supported window lists the final 4.35.0
  (it ships the same `lean.h` as 4.35.0-rc3). The Lean sources compile unchanged; `runtime_source_digest` moves only
  because the packaged `lakefile.lean` carries the new version. No public API of this workspace changed.

### Internal

- Allowed the new `clippy::assert_is_empty` lint (Rust 1.99) workspace-wide; its suggested `assert_eq!(x, [] as [T; 0])`
  rewrite is less readable than `assert!(x.is_empty())`.

## [0.7.6]

### Changed

- Bumped the pinned Lean toolchain to `leanprover/lean4:v4.35.0-rc3` and raised the `lean-rs-worker-protocol` and
  `lean-toolchain` requirements to `0.9.2`, the first `lean-rs` release whose supported window includes 4.34.1 and
  4.35.0-rc3 (`lean-toolchain` 0.9.1's build script rejects their `lean.h`). The Lean sources compile unchanged;
  `runtime_source_digest` moves only because the packaged `lakefile.lean` carries the new version. No public API of this
  workspace changed.

## [0.7.5]

### Changed

- Bumped the pinned Lean toolchain to `leanprover/lean4:v4.35.0-rc2` and raised the `lean-rs-worker-protocol` and
  `lean-toolchain` requirements to `0.9.1`, the first `lean-rs` release whose supported window includes 4.35.0-rc2
  (`lean-toolchain` 0.9.0's build script rejects that toolchain's `lean.h`). The Lean package compiles unchanged. No
  public API of this workspace changed. (`runtime_source_digest` moved only because this release's unified version bump
  touches `lean/lakefile.lean`, which is part of the vendored runtime payload.)

### Internal

- Raised the `deny.toml` `lean-rs`-family version floor from `>= 0.7` to `>= 0.9`, catching up with the workspace's
  adoption of the `lean-rs` `0.9` line, so a stale pre-`0.9` copy dragged in by a not-yet-upgraded consumer fails
  `cargo deny check` loudly instead of surfacing as a deep `E0308`.

## [0.7.4]

### Changed

- Updated dependencies: `lean-rs-worker-protocol` and `lean-toolchain` moved to the crates.io `0.9` requirements, and
  `Cargo.lock` was refreshed onto the published crates. No public API of this workspace changed.
  (`runtime_source_digest` moved because this release's unified version bump touches `lean/lakefile.lean`, which is part
  of the vendored runtime payload.)

## [0.7.3]

### Changed

- Adopted the `lean-rs` 0.8.0 release: the temporary local path dependencies on `lean-rs-worker-protocol` and
  `lean-toolchain` (introduced for cpu_millis development) are replaced by the crates.io `0.8` requirements, and
  `Cargo.lock` is refreshed onto the published 0.8.0 crates. No public API of this workspace changed.
  (`runtime_source_digest` moved because this release's unified version bump touches `lean/lakefile.lean`, which is part
  of the vendored runtime payload.)

## [0.7.2]

### Changed

- Bumped the Lean toolchain pin to `leanprover/lean4:v4.34.0-rc2`, newly in the supported toolchain window of the
  `lean-rs` 0.7.3 release. The Lean package compiles unchanged under the new toolchain; the vendored runtime payload and
  `runtime_source_digest` are untouched. Only the cosmetic `toolchain_label` test/doc literals in
  `lean-semantic-search-runtime` were refreshed. The `lean-rs` 0.7 line was already adopted in this workspace
  (`lean-rs-worker-protocol` and `lean-toolchain` at `"0.7"`), so no `deny.toml` floor change rides along.
  (`runtime_source_digest` moved only because this release's unified version bump touches `lean/lakefile.lean`, which is
  part of the vendored runtime payload.)

### Internal

- Refreshed `Cargo.lock` onto `lean-rs` 0.7.3, within the existing `"0.7"` requirements; the published crates' version
  requirements are unchanged. lean-rs 0.7.3 raises its MSRV to Rust 1.94, which this workspace already declares
  (`rust-version = "1.94"`); the stale `1.91` mentions in `AGENTS.md` and `README.md` were corrected to match.

## [0.7.1]

### Changed

- Bumped the Lean toolchain pin to `leanprover/lean4:v4.34.0-rc1`, the toolchain the `lean-rs` 0.7 line builds against.
  The Lean package compiles unchanged under the new toolchain; the vendored runtime payload is untouched. Only the
  cosmetic `toolchain_label` test/doc literals in `lean-semantic-search-runtime` were refreshed. The `lean-rs` 0.7 line
  was already adopted in this workspace (`lean-rs-worker-protocol` and `lean-toolchain` at `"0.7"`), so no dependency or
  `deny.toml` floor change rides along. (`runtime_source_digest` moved only because this release's unified version bump
  touches `lean/lakefile.lean`, which is part of the vendored runtime payload.)

### Internal

- Refreshed `Cargo.lock` onto `lean-rs` 0.7.2 (`lean-rs-worker-protocol`, `lean-toolchain`, `lean-rs-abi`), within the
  existing `"0.7"` requirements; the published crates' version requirements are unchanged.

## [0.7.0]

### Changed

- Bumped the Lean toolchain pin to `leanprover/lean4:v4.33.0-rc2` and advanced onto the `lean-rs` 0.7 line:
  `lean-rs-worker-protocol` and `lean-toolchain` pins move from `"0.6"` to `"0.7"`. lean-rs 0.7.0 adds Lean 4.32.2 and
  4.33.0-rc2 to its supported toolchain window (both share the byte-identical `lean.h` ABI of their preceding compatible
  releases); the wire protocol is unchanged, so no contract or runtime behavior this package consumes changes, but the
  lean-rs types re-exported in this package's public API must stay on one lean-rs line downstream (`lean-host-mcp`). The
  Lean package compiles unchanged under the new toolchain; only the cosmetic `toolchain_label` test/doc literals in
  `lean-semantic-search-runtime` were refreshed. (`runtime_source_digest` moved only because this release's unified
  version bump touches `lean/lakefile.lean`, which is part of the vendored runtime payload.)

### Internal

- Raised the `deny.toml` `lean-rs`-family version floor from `>= 0.4` to `>= 0.7`, in lockstep with the workspace's
  adoption of the `lean-rs` `0.7` line, so a stale pre-`0.7` copy dragged in by a not-yet-upgraded consumer fails
  `cargo deny check` loudly instead of surfacing as a deep `E0308`.

## [0.6.0]

### Changed

- Advanced onto the `lean-rs` 0.6 line: `lean-rs-worker-protocol` and `lean-toolchain` pins move from `"0.5"` to
  `"0.6"`. lean-rs 0.6.0 adds pool-staleness eviction, byte-bounded import residue, and independent session-pool
  capacity in the worker stack; the wire protocol is unchanged (`PROTOCOL_VERSION` stays 10), so no contract or runtime
  behavior this package consumes changes, but the lean-rs types re-exported in this package's public API must stay on
  one lean-rs line downstream (`lean-host-mcp`). The minor bump carries that coupling.

## [0.5.0]

### Changed

- Advanced onto the `lean-rs` 0.5 line: `lean-rs-worker-protocol` and `lean-toolchain` pins move from `"0.4"` to
  `"0.5"`. lean-rs 0.5.0 adds `entry_goals`/`locals` to `LeanWorkerProofAttemptEnvelope` (additive, serde-defaulted) and
  repairs the host shim's declaration-candidate scan; neither changes the contract or runtime behavior this package
  consumes, but the lean-rs types re-exported in this package's public API must stay on one lean-rs line downstream
  (`lean-host-mcp`). The minor bump carries that coupling.

## [0.4.3]

### Changed

- Bumped the Lean toolchain pin to `leanprover/lean4:v4.33.0-rc1`, the toolchain the already-adopted `lean-rs` 0.4
  release is built against, so downstream hosts can build the worker against the pinned toolchain. The toolchain bump
  itself required no Lean source change (the package compiles unchanged); the only refreshed literals are the cosmetic
  `toolchain_label` test/doc examples in `lean-semantic-search-runtime`. (`runtime_source_digest` moved only because
  this release's unified version bump touches `lean/lakefile.lean`, which is part of the vendored runtime payload.)

### Internal

- Raised the `deny.toml` `lean-rs`-family version floor from `>= 0.3` to `>= 0.4`, in lockstep with the workspace's
  adoption of the `lean-rs` `0.4` line, so a stale pre-`0.4` copy dragged in by a not-yet-upgraded consumer fails
  `cargo deny check` loudly instead of surfacing as a deep `E0308`.

## [0.4.2]

### Changed

- Bumped the Lean toolchain pin to `leanprover/lean4:v4.32.0`, promoting the `-rc1` pin to the stable release. The Lean
  package compiles unchanged under it; `lean-rs` picked up the coordinated `0.3.1` patch release (still the `0.3` line,
  so no workspace-dependency, `deny.toml` floor, or `rust-version` change was needed). Only the cosmetic
  `toolchain_label` test/doc literals in `lean-semantic-search-runtime` were refreshed.

## [0.4.1]

### Changed

- Bumped the Lean toolchain pin to `leanprover/lean4:v4.32.0-rc1`, the toolchain the published `lean-rs` 0.3.0 release
  is built against, so downstream hosts can build the worker against the pinned toolchain. The Lean package compiles
  unchanged under it; the only refreshed literals are the cosmetic `toolchain_label` test/doc examples in
  `lean-semantic-search-runtime`. The `lean-rs` crates stay on the `0.3` line (already the latest), so no
  workspace-dependency, `deny.toml` floor, or `rust-version` change was needed.
- Realigned the Lean package version (`lean/lakefile.lean`) to the unified workspace version `0.4.1`; it had been left
  at `0.3.1` through the `0.4.0` release. Because the lakefile is part of the vendored runtime payload, this re-synced
  the copy under `crates/runtime/runtime/` and moved `RUNTIME_SOURCE_DIGEST` to match the new source.

### Internal

- Reformatted `deny.toml` with `taplo` (cosmetic key and array ordering only); the `lean-rs` `>= 0.3` floor and every
  ban entry are unchanged.

## [0.4.0]

### Changed

- **Breaking:** upgraded the `lean-rs` workspace crates (`lean-rs-worker-protocol`, `lean-toolchain`) from `0.2` to
  `0.3`. These crates surface `lean-toolchain` types (e.g. `LeanBuiltCapability`) in this crate's public API, so a
  consumer must move to the `lean-rs` `0.3` line in lockstep — `0.2.x` and `0.3.x` cannot coexist in one dependency
  graph.

### Internal

- `deny.toml` now version-floors the entire `lean-rs` crate family at `>= 0.3`. A future partial upgrade that drags a
  pre-0.3 copy back into the graph now fails `cargo deny check` with a clear, named diagnostic instead of surfacing as a
  deep `E0308` type mismatch in a downstream consumer.

## [0.3.1]

### Changed

- Upgraded the `lean-rs` workspace crates (`lean-rs-worker-protocol`, `lean-toolchain`) to 0.2.2 and bumped the Lean
  toolchain pin to `leanprover/lean4:v4.31.0-rc2` (header-identical to `-rc1`).
- `RoleFeatures.factsFromStatement` now deduplicates role features in O(n) via a hash set on the (injective) feature
  sort key, replacing the previous per-insert linear scan (O(n²) in a statement's feature count). The emitted feature
  rows are byte-identical — `featuresJson`/`sortedFeatures` re-sort by the same key, so only the distinct set, not
  insertion order, was ever observable — so the change is a pure performance fix with no cache-key or version impact.
  (`runtime_source_digest` updated for the source edit.)

## [0.3.0]

### Added

- `lean-semantic-search-runtime`: a package-owned runtime crate that ships the `LeanSemanticSearch` Lean capability
  payload, materializes it in a caller-owned per-toolchain cache with a generated downstream `lean-toolchain`, records
  provenance, builds via `CargoLeanCapability::lean_sysroot`, and returns a `LeanBuiltCapability` for downstream hosts.

### Changed

- `lean-semantic-search-runtime` now delegates source-package materialization to the shared `lean-toolchain` helper
  while preserving its public runtime API. Cache keys remain digest/toolchain based, provenance sidecars and generated
  downstream `lean-toolchain` files are still recorded, and the runtime payload remains a zero-dependency Lake package.

## [0.2.0]

### Added

- `lean-semantic-search-retrieval`: a `Corpus` trait—the storage seam a later persistent store implements—with the
  in-memory inverted index as the reference implementation, and `retrieve_across` for fanning one anchor across a slice
  of corpora into one bounded, ranked list.
- `lean-semantic-search-store`: a persisted, on-disk `Corpus` over SQLite—a streaming, order-agnostic build with a
  query-bounded resident set and an atomic single-file publish. `Store::open_fresh` reuses a corpus only on a matching
  opaque `corpus_token` and matching `schema_version`/`policy_version`, reporting every mismatch or corruption as a
  structured `CacheMiss` rather than an error; `set_latest`/`cleanup` are neutral, latest-pointer-protecting,
  dry-run-by-default primitives over content-addressed corpus directories. The store records the versions and the opaque
  token but never interprets the token's contents. See `docs/architecture/05-sqlite-store.md` and
  `docs/architecture/06-cache-lifecycle.md`.

### Changed

- `lean-semantic-search-retrieval`: bounded selection now bounds a fingerprint/statement lane and a role/binder lane
  separately and unions them, so a selective role match is not crowded out behind a fingerprint cohort.
  `RETRIEVAL_POLICY_VERSION` moves to `lean-semantic-search.retrieval.v2`. Ranking accumulates by `declaration_id`
  rather than a dense row index, so a non-contiguous backend can implement `Corpus`. See
  `docs/architecture/04-persistence.md`.

## [0.1.0]

Initial release of the shared semantic-search package for Lean tooling.

### Added

- `lean-semantic-search-contract`: stable serde DTOs, opaque keys, diagnostics, version constants, and response
  envelopes—the cross-repository JSON contract.
- `lean-semantic-search-capability`: worker-facing command names, export names, advertised facts, and empty-diagnostic
  helpers.
- `lean-semantic-search-retrieval`: storage-neutral semantic candidate generation over feature rows, carrying its own
  `RETRIEVAL_POLICY_VERSION`.
- Lean feature-extraction package (`lean/LeanSemanticSearch`): canonical traversal, role features, module and
  declaration extraction, proof-goal features, JSON envelopes, and the five `@[export]` capability entry points.
