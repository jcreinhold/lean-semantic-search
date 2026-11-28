# Lean Runtime Payload

`lean-semantic-search-runtime` ships this Lean package under `crates/runtime/runtime/`, as a byte-for-byte copy of these
paths:

- `lean/lakefile.lean`
- `lean/lake-manifest.json`, whose `"packages"` is `[]`
- `lean/LeanSemanticSearch.lean`
- `lean/LeanSemanticSearch/**`
- `lean/LeanSemanticSearchDriver.lean`, the file a host passes to `lean --run`
- `lean/README.md`
- `lean/VENDORING.md`
- `LICENSE-APACHE`
- `LICENSE-MIT`

It leaves out `.lake`, build outputs such as `.olean`, `.ilean`, `.c`, `.so` and `.dylib`, `lean/lean-toolchain`,
`lean/Main.lean`, `lean/LeanSemanticSearchTest.lean` and `lean/LeanSemanticSearchTest/**`. A host depends on the crate
rather than copying these files.

Materialization drops the `lean/` prefix, so `lakefile.lean` sits at the package root, and keeps the licenses. It
renames the Lake package from `lean-semantic-search` to `lean_semantic_search` in the lakefile, copies the manifest
unchanged, and writes a `lean-toolchain` from the caller's toolchain label. `lean/lean-toolchain` serves only work in
this repository.

## Runtime source digest

The digest covers the payload except `README.md` and this note, so a change to the notes keeps the cache key, and the
recorded value does not cover itself. Compute it from the repository root:

```sh
{
  git ls-files -z --cached --others --exclude-standard -- \
    lean/lakefile.lean \
    lean/lake-manifest.json \
    lean/LeanSemanticSearch.lean \
    'lean/LeanSemanticSearch/**' \
    lean/LeanSemanticSearchDriver.lean \
    LICENSE-APACHE \
    LICENSE-MIT
} | LC_ALL=C sort -z | xargs -0 shasum -a 256 | shasum -a 256
```

`runtime_source_digest`: `cd61183b0f846e09ea52bde742d42965c735ac7e1fa93a43962b7fffc636c260`
