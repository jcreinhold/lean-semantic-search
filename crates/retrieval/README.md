# lean-semantic-search-retrieval

Ranks Lean declarations against a proof goal or a declaration by the semantic features they share, over the feature rows
of `lean-semantic-search-contract`. It returns ranked candidates with the feature families that matched, never scores or
keys. `SemanticIndex` ranks rows the caller holds in memory, and a caller's own store can implement the `Corpus` trait.
`merge_hits` merges the ranks with a host's lexical hits. The crate stores nothing.

## Use it

```toml
[dependencies]
lean-semantic-search-retrieval = "0.12"
```

```rust
use lean_semantic_search_retrieval::{Anchor, LexicalHit, SemanticIndex, merge_hits, retrieve_across};
```

## Read next

- [The project README](https://github.com/jcreinhold/lean-semantic-search/blob/main/README.md), with an example and the
  versions
- [Retrieval](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture.md#retrieval): the ranking
  steps, the `Corpus` trait, the merge rule, and each invariant with its test

## License

Licensed under MIT or Apache-2.0, at your option.
