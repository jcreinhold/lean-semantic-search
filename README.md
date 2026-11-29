# lean-semantic-search

Find the Lean declarations that fit an open proof goal, or that resemble a given declaration, by what they state rather
than by their names.

A Lean package computes features from elaborated expressions: fingerprints of each statement, and the constants and
heads of its conclusion and hypotheses. Three Rust crates carry those features as JSON, rank declarations by the
features they share, and ship the Lean package so that a host can build it and run its driver. The host keeps the Lean
process, the search path, any index, and what it shows.

| Crate | Does |
| --- | --- |
| `lean-semantic-search-contract` | The JSON that the Lean side reads and writes, its versions, and the one check on a driver reply |
| `lean-semantic-search-retrieval` | Ranks declarations against a goal or a declaration, and merges the ranks with a host's lexical hits |
| `lean-semantic-search-runtime` | Ships the Lean package, builds it in the host's cache, and names the driver and its import path |

## Install

```toml
[dependencies]
lean-semantic-search-contract = "0.12"
lean-semantic-search-retrieval = "0.12"
lean-semantic-search-runtime = "0.12"
```

The runtime needs a Lean toolchain, such as one that [elan](https://github.com/leanprover/elan) installs. Its `build`
and `open` run only on Unix.

## Example

A host builds the runtime once, opens it, and then runs the driver as a Lean process for each search; the
[runtime crate](crates/runtime/README.md) shows how. This function reads the driver's output, ranks the declarations in
it against its goal, and merges the ranks with the host's own lexical hits:

```rust
use lean_semantic_search_contract::{DriverReply, ReplyError};
use lean_semantic_search_retrieval::{Anchor, LexicalHit, MergedHit, SemanticIndex, merge_hits, retrieve_across};

fn search(driver_stdout: &[u8], lexical: &[LexicalHit]) -> Result<Vec<MergedHit>, ReplyError> {
    // Refuses a reply from another release before it reads a row.
    let reply = DriverReply::parse(driver_stdout)?;
    let rows = &reply.declarations.rows;
    let index = SemanticIndex::from_declarations(rows);
    let mut semantic = Vec::new();
    if let Some(goal) = reply.goal.rows.first() {
        let retrieval = retrieve_across(&[&index], &Anchor::from_proof_goal(goal), 10);
        for candidate in &retrieval.candidates {
            if let Some(row) = rows.iter().find(|row| row.declaration_id == candidate.declaration_id) {
                semantic.push(row.name.clone());
            }
        }
    }
    Ok(merge_hits(lexical, &semantic))
}
```

## Versions

| lean-semantic-search | `lean-toolchain` (lean-rs) | Lean | Rust |
| --- | --- | --- | --- |
| 0.12.0 | 0.15 | 4.36.0, from `lean/lean-toolchain`, which CI tests | 1.94 or later |

Use the three crates at one version: retrieval reads the contract's rows, and the contract checks the reply of the
runtime's driver against its own versions.

## Read next

- [docs/architecture.md](docs/architecture.md): the goal, the requirements, who owns what, and each invariant with the
  test that checks it.
- [AGENTS.md](AGENTS.md): the commands and rules for work in this repository.
- [CHANGELOG.md](CHANGELOG.md): what each release changed.

## License

Licensed under either of Apache License, Version 2.0 or MIT license at your option. See `LICENSE-APACHE` and
`LICENSE-MIT`.
