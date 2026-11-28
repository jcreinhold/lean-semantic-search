# Capability Contract

A host answers a semantic search by running this package's driver as its own supervised Lean process. It builds the
package with `lean-semantic-search-runtime`, runs the driver against the built modules, and reads the reply with
`lean_semantic_search_contract::DriverReply::parse`. This package owns the driver, the entry points, command names,
versions, and JSON payload meanings. The host owns the process and its limits, import selection, and transport.

## The Driver

The runtime's `driver()` is `LeanSemanticSearchDriver.lean` at the root of the built package, and its `module_dir()`
holds the built modules. A host runs:

```sh
LEAN_PATH=<module_dir> LEAN_SYSROOT=<sysroot> <sysroot>/bin/lean --run <driver> SETUP REQUEST
```

`SETUP` is a file holding what `lake setup-file` printed for the goal's source file. `REQUEST` is a file holding the
contract's `DriverRequest` as JSON:

```json
{
  "roots": ["/project/.lake/build/lib/lean", "/toolchain/lib/lean"],
  "goal": { "module": "My.Project.Module", "source_text": "...", "declaration": "t" },
  "declarations": { "modules": [{ "module": "My.Project.Module", "origin": "workspace" }] }
}
```

The driver installs `roots` as the module search path, in order. It then answers the proof-goal request with the setup,
and the declaration request, and prints one line of JSON on standard output: an object whose `goal` and `declarations`
fields hold the two response envelopes. A command's failure is an error diagnostic inside its envelope. Anything Lean or
the commands print while they work goes to standard error. The driver exits nonzero, with a message on standard error,
when it cannot answer at all: the command line lacks its two files, a file is missing, the request is over 16 MiB or is
not a request, or `roots` is empty.

`DriverReply::parse` is the one check on the reply. Each envelope must carry this contract's schema version, its
command's name and version, and the feature version; `parse` reads these before any row. The driver does not check its
own reply or bound its output. The host's limit on captured output bounds it.

## Entry Points

A host with its own Lean driver calls these declarations instead; `LeanSemanticSearch.Driver.run` calls the two
`Response` entry points.

| Lean declaration | Type | Meaning |
| --- | --- | --- |
| `LeanSemanticSearch.Capability.declarationResponse` | `Json → IO Json` | Answer one declaration feature request with a complete response envelope. |
| `LeanSemanticSearch.Capability.declarationFeatures` | `String → IO String` | The same, for a request given as JSON text. |
| `LeanSemanticSearch.Capability.proofGoalResponse` | `ModuleSetup → Json → IO Json` | Answer one proof-goal request, with the module setup Lake selected for its source, with a complete response envelope. |
| `LeanSemanticSearch.GoalElaboration.runWithSetup` | `ModuleSetup → Json → IO (Except JsonSupport.Error (Array Json))` | Elaborate one proof-goal request's source with its module setup, and return the proof-goal rows or a structured error. |

Importing `LeanSemanticSearch.Capability` brings in all four. The declaration entry points import the requested modules
from the current search path; the caller installs that path first.

`runWithSetup` takes the setup that `lake setup-file` prints for the source file. It loads the setup's dynlibs and
plugins and uses its imports, artifact map, options, package, and module mode. When one of these fails it returns an
error; it never falls back to the source header or the search path, and it never calls `initSearchPath`. A setup for
another module is a request error. `runWithSetup` returns rows, not an envelope; `proofGoalResponse` wraps them with the
`LeanSemanticSearch.JsonSupport` helpers.

`JsonSupport` holds the schema version, the command names, and the version strings. `crates/contract` mirrors these
strings as Rust constants, and `DriverReply::parse` compares them with each envelope before it reads a row.

## Feature Commands

Declaration requests identify imported modules and may restrict extraction to known declaration ids. Omit
`declaration_ids` (or send `null`) to discover all eligible declarations. A nonempty array selects those known ids; an
explicit empty array selects none. The Rust `DeclarationFeatureRequest` omits its empty vector for discovery and accepts
an omitted selector when deserializing, preserving the existing downstream discovery behavior.

```json
{
  "modules": [{ "module": "My.Project.Module", "origin": "workspace" }],
  "include_private": false,
  "include_generated": false
}
```

Proof-goal requests are source-backed. Lean elaborates the supplied source, selects a tactic proof state, and extracts
features from the selected goal's expressions and local declarations:

```json
{
  "module": "My.Project.Module",
  "source_text": "import My.Project.Module\n\ntheorem t : True := by\n  trivial",
  "file_label": "My/Project/Module.lean",
  "declaration": "t",
  "position": { "line": 4, "column": 3 },
  "namespace": null
}
```

Declaration request JSON objects must have unique keys, including nested objects and keys written with Unicode escapes.
Duplicate keys return an empty `rows` array and a `lean_semantic_search.request.invalid` error diagnostic in the
response. Proof-goal requests reach `runWithSetup` as parsed `Json`, so the host's parser decides; Lean's `Json.parse`
also rejects duplicate keys.

Declaration and proof-goal feature responses use the same envelope:

```json
{
  "schema_version": "lean-semantic-search.capability.v1",
  "command": "declaration_features",
  "command_version": "declaration_features.v2",
  "feature_version": "features.roles.v3",
  "rows": [],
  "diagnostics": []
}
```

Declaration rows include declaration ids, the defining module, the full declaration name, the kind, opaque fingerprints,
role features, binder counts, low-signal markers, and bounded source spans when Lean can recover ranges. Callers compare
declaration ids and read `module` and `name` rather than parse ids. Lean reads the kind from the declaration: `axiom`,
`definition`, `theorem`, `opaque`, `quot`, `inductive`, `constructor`, `recursor`, or `instance`. A definition or
theorem that Lean registered as an instance reports `instance`. Proof-goal rows include goal ids, opaque fingerprints,
role features, and low-signal markers. Rows must not include raw expressions, feature-key encodings, storage records,
downstream report fields, rendered goals, or transport response types.

## Versioning

| Version | Covers |
| --- | --- |
| `lean-semantic-search.capability.v1` | Command response envelope. |
| `canonical.expr.v3` | Canonical expression fingerprint algorithm. |
| `features.role_key.v1` | Private role-feature key algorithm; Lean only, since role keys are opaque to Rust. |
| `features.roles.v3` | Semantic feature-row algorithm. |
| `declaration_features.v2` | Declaration feature command schema. v2 adds `module`, `name`, and `kind` to each row. |
| `proof_goal_features.v1` | Proof-goal feature command schema. |

Ranking carries its own `RETRIEVAL_POLICY_VERSION` in `crates/retrieval`; see [03-retrieval.md](03-retrieval.md).
