# lean-semantic-search-contract

The JSON that passes between the Lean package of
[lean-semantic-search](https://github.com/jcreinhold/lean-semantic-search) and its Rust callers: declaration and
proof-goal requests, feature rows, diagnostics, envelopes, the version constants, and the driver's request and reply.
`DriverReply::parse` is the one check on a driver reply. A caller may store and compare feature keys under equal
versions, but never reads meaning into them.

## Use it

```toml
[dependencies]
lean-semantic-search-contract = "0.12"
```

```rust
use lean_semantic_search_contract::{DriverReply, DriverRequest};
```

## Read next

- [The project README](https://github.com/jcreinhold/lean-semantic-search/blob/main/README.md), with an example and the
  versions
- [The driver](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture.md#driver) and
  [the commands and rows](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture.md#commands-and-rows)

## License

Licensed under MIT or Apache-2.0, at your option.
