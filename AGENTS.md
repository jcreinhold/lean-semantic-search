# lean-semantic-search

A Lean package that computes semantic features of declarations and proof goals, and three Rust crates that carry, rank
and ship them. [docs/architecture.md](docs/architecture.md) gives the goal, the requirements, who owns what, and each
invariant with its test; read it before you decide where a change goes. This file gives the commands and the rules for
changing the repository.

## Commands

```sh
# Rust
cargo nextest run --workspace                       # 2 threads, no fail-fast (.config/nextest.toml)
cargo nextest run -p lean-semantic-search-contract  # one crate
cargo nextest run <name>                            # tests whose name contains <name>
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps  # rustdoc link lints; clippy does not see them

# Lean (pass -d lean from the repository root; the package lives in lean/)
lake -d lean build
lake -d lean test                            # runs the `tests` exe (Main root)
scripts/check-runtime-vendoring.sh           # the runtime crate's payload matches lean/ and ships

# Opt-in: build the real runtime cold and warm, open it, and run its driver
TMPDIR="$PWD/target/tmp" LEAN_SEMANTIC_SEARCH_RUNTIME_SYSROOT="$(lean --print-prefix)" \
  cargo nextest run -p lean-semantic-search-runtime --run-ignored ignored-only

# Policy checks (optional local tools)
mdwright fmt --check README.md AGENTS.md docs/architecture.md crates/*/README.md lean/README.md lean/VENDORING.md
taplo fmt --check
cargo deny check
scripts/check-lake-native.sh                 # shipped code reads no Lake file (needs rg)

# Every release gate in one run
TMPDIR="$PWD/target/tmp" ELAN_TOOLCHAIN="$(cat lean/lean-toolchain)" scripts/prerelease.sh
```

Prefix test runs with `TMPDIR="$PWD/target/tmp"` as well, so temporary files stay in the checkout; create the directory
first. The normal Rust tests run a fake `lake` and never start Lean. The opt-in test does: it needs an absolute sysroot,
takes seconds or minutes, and keeps the cache of a failed run for you to read. The nextest `slow-timeout` warns rather
than stops it until about 4 minutes.

Use stable Rust, and the Lean toolchain in `lean/lean-toolchain` visible to `lake`; the versions table in `README.md`
gives the Rust floor. If `lake`, `mdwright`, `taplo`, `cargo-deny` or `rg` is missing, record the exact command failure
rather than work around it.

## Rules for changes

- Put a change in the lowest part that owns its inputs, by the table in `docs/architecture.md`. When one Lake command
  answers a question, ask Lake: `scripts/check-lake-native.sh` fails when shipped code reads a Lake file, and its header
  names the one exception. Name no host in code, tests or docs.
- Add nothing a caller does not need yet. Make a crate only to hide a decision. Prefer concrete private modules over
  traits until two real implementations exist, as they do for `Corpus`.
- Keep Lean and Rust in lockstep. A change to a command name, a JSON shape or an algorithm moves its version on both
  sides in one commit: the constants in `crates/contract/src/lib.rs`, and their mirrors in `Json.lean` and
  `Canonical.version`.
- A change to retrieval's weights, limits or lanes moves `RETRIEVAL_POLICY_VERSION` and adds a row for the new version
  to `PINNED` in `crates/retrieval/src/policy.rs`; `policy_values_match_the_row_for_their_version` fails until one
  matches. Never edit a row: that passes the test without moving the version.
- Copy a change to a payload file under `lean/` into `crates/runtime/runtime/` and recompute the digest, as
  `lean/VENDORING.md` says. `scripts/check-runtime-vendoring.sh` and `runtime_source_digest_matches_recorded_value` fail
  until both match.
- A change that breaks an invariant updates its row in `docs/architecture.md`, its test and `CHANGELOG.md` in one
  commit. A new invariant names the test that checks it.
- Moving or renaming the driver, a `Capability` entry point or `GoalElaboration.runWithSetup` breaks hosts, as does a
  change to a public JSON shape.

## Release rule

Before 1.0, a breaking change or a new feature bumps the minor version; anything else bumps the patch. Each user-visible
change adds an entry under `## [Unreleased]` in `CHANGELOG.md`, marked `Breaking:` when callers must change. The
`release-lean-semantic-search` skill cuts the release.

Test a change that spans the SDK and this repo together before pushing or tagging:

- Point each Cargo command at the local SDK with `--config` patches. From the repository root, with the SDK checked out
  beside it:

  ```sh
  sdk=../lean-rs/crates
  cargo nextest run --workspace \
    --config "patch.crates-io.lean-toolchain.path=\"$sdk/lean-toolchain\"" \
    --config "patch.crates-io.lean-rs-abi.path=\"$sdk/lean-rs-abi\""
  ```

  Cargo skips a patch whose version does not meet the requirement in `Cargo.toml`, so confirm the resolved crates with
  `cargo metadata --format-version 1` and the same patches.

- Patching rewrites `Cargo.lock`. Copy it aside first and copy it back afterwards; never commit a local path or a
  lockfile that names one.

- With the same patches, run the affected real Lean operation (for the runtime, the opt-in test under Commands) and the
  Cargo checks that `scripts/prerelease.sh` runs. The script itself takes no patches, and its packaging step needs
  published crates.

- Do not publish an SDK crate just to test it here. When the whole change passes, release the SDK first, then resolve
  the published pins and run `scripts/prerelease.sh`.

## Rust lint posture

The workspace `[workspace.lints]` in `Cargo.toml` is strict: `unsafe-code = "forbid"`, and a large clippy restriction
set warns on `unwrap_used`/`expect_used`/`panic`/`indexing_slicing`/`arithmetic_side_effects`/`todo`, with
`disallowed_methods`/`disallowed_types`/`mem_forget` denied. Numeric casts and float arithmetic are allowed for this
domain. Never silence a lint: add no `#[allow]` or `#[expect]`, and loosen no lint config. Change the code until the
lint is gone.

## Dependency policy

Workspace dependencies are centralized in the root `Cargo.toml` `[workspace.dependencies]`. Prefer major-only version
requirements for crates with a stable major (`serde = "1"`). Keep path dependencies in the workspace table so member
crates inherit one version and path.

## Storage and evidence limits

- Keep no evidence by default. When a result changes a release or maintainer decision, keep one short Git-tracked
  summary: revision, exact check, outcome, and first error needed to act. Do not retain raw logs or traces.
- Before any task writes outputs, name the canonical paths, total byte limit, owner, next named check, and expiry. Keep
  task outputs within this checkout. Do not use `~/Documents/Codex`, `/private/tmp` (including `/tmp`), or `.git` for
  non-Git data. Do not evade limits with alternate paths, aliases, archives, compression, or split files.
- Use installed Elan toolchains and one normal build cache. Do not copy toolchains, targets, or checkouts as evidence.
  If a check cannot meet these limits, stop and report the conflict rather than create another storage location.
- Delete generated task outputs when no next named check owns them, after confirming no live work needs them. Preserve
  active inputs and unique source. Measure allocated bytes before and after cleanup; report retained paths, bytes,
  owners, and expiry. A command succeeding is not proof that cleanup happened.
- Prove Git blob checks with small passing and oversized failing cases, including renamed and partially staged files,
  before claiming enforcement. If the gate is absent or untested, say so. Git checks do not bound ignored or untracked
  output: enforce and measure those limits at the writer. These rules do not authorize a new storage service.

## Writing

- Keep each fact in one place. `README.md` says what the package is, how to install it, one example and the versions.
  This file holds the rules for agents. `docs/architecture.md` holds the goal, the requirements, who owns what, and each
  invariant with its test. A crate README says what the crate does, how to add it, and where to read next. History lives
  in `CHANGELOG.md` and Git, nowhere else.
- Write the interface comment before a new public API. Say what it means and what it hides; do not repeat field names.
- Use short, familiar words and the active voice. Cut words that add nothing. Use no stock figures of speech and no
  invented jargon.
