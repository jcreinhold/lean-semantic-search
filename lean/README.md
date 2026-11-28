# LeanSemanticSearch

The Lean side of [lean-semantic-search](https://github.com/jcreinhold/lean-semantic-search). It computes semantic
features of declarations and proof goals from elaborated expressions. A host runs its driver,
`LeanSemanticSearchDriver.lean`, with `lean --run`, or imports `LeanSemanticSearch.Capability` into its own Lean process
and calls the entry points.

Build and test it from the repository root:

```sh
lake -d lean build
lake -d lean test
```

[docs/architecture.md](https://github.com/jcreinhold/lean-semantic-search/blob/main/docs/architecture.md) gives the
modules, the driver's command line, request and reply, the entry points and the search path they keep, and each
invariant with its test.
