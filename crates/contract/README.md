# lean-semantic-search-contract

Stable JSON DTOs and version markers for the shared Lean semantic-search boundary.

This crate owns the cross-repository contract between the Lean feature package and its Rust callers. It defines module
and proof-goal requests, feature rows, opaque fingerprints, role features, diagnostics, the response envelope, command
names, and version constants. Callers may serialize, store, and compare these values according to their version fields,
but they must not interpret opaque feature keys.

Declaration requests identify modules and optional declaration ids. Proof-goal requests carry source text plus a
module/declaration/position selector, so Lean elaborates and extracts from expressions rather than from rendered goal
text. Each declaration row names its module, full name and kind.

`DriverRequest` is the request a host writes for the Lean driver that `lean-semantic-search-runtime` ships, and
`DriverReply::parse` reads the driver's standard output. That parse is the one check on a reply: each envelope must
carry the command name and the versions this crate names.

Expression traversal, key encoding, ranking policy, storage layout, duplicate-review workflow, and proof-agent response
shaping all belong outside this crate.

## Use it

```toml
[dependencies]
lean-semantic-search-contract = "0.9"
```

```rust
use lean_semantic_search_contract::{DriverReply, DriverRequest};
```

## See also

- [Project README](https://github.com/jcreinhold/lean-semantic-search/blob/main/README.md)
- [Boundary note](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture/00-boundary.md)
- [Capability contract](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture/01-capability-contract.md)

## License

Licensed under MIT or Apache-2.0, at your option.
