import LeanSemanticSearch.Driver

/-!
The file a host passes to `lean --run`, with the runtime's built modules on
`LEAN_PATH`:

    lean --run LeanSemanticSearchDriver.lean SETUP REQUEST

`lean --run` elaborates this file on every run, so it holds only the call. The
driver is `LeanSemanticSearch.Driver`, which the runtime build compiles.
-/

/-- Answer one semantic search request; see `LeanSemanticSearch.Driver.main`. -/
unsafe def main (args : List String) : IO Unit :=
  LeanSemanticSearch.Driver.main args
