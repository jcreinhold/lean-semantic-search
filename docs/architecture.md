# Architecture

## Goal

A host asks which Lean declarations fit an open proof goal, or resemble a given declaration, by what they state rather
than by their names. Lean computes semantic features from elaborated expressions, Rust ranks declarations by the
features they share, and the runtime crate ships the Lean side so a host can build it and run it.

Not goals: storing an index, choosing what a host imports, running Lean for a host, deciding when to build, and choosing
how a host shows results.

## Requirements

| Requirement | Meaning | Checked by |
| --- | --- | --- |
| Faithful | Features come from elaborated expressions: a declaration's type, or a goal's target and local context, never printed text | `testProofGoalFeatures`, `testProofGoalSeesTheHeader` |
| Opaque | Callers get keys only as tokens to compare, and ranks with feature families; never expressions, key encodings, scores or postings | `testDeclarationFeatures`, `public_results_expose_no_audit_vocabulary_or_raw_keys` |
| Versioned | Each envelope names its schema, command and feature versions, and a host refuses another release's reply before it reads a row | `each_envelope_field_is_checked`, `the_version_is_checked_before_the_rows` |
| Bounded | Each retrieval lane keeps at most `limit` candidates, a key too many declarations carry is skipped, and the caller's timeout stops a call's `lake build` and `lake env`, which share it | `bounded_top_k_records_saturation_without_panicking`, `high_fanout_role_postings_are_pruned_with_stable_diagnostics`, `the_callers_timeout_stops_a_running_lake`, `one_limit_covers_both_lake_runs` |
| Deterministic | The same rows and anchor give the same ranks in any corpus order, and a statement's keys stay fixed within one version | `ties_break_on_declaration_id`, `fan_out_merges_candidates_from_every_corpus`, `testGoldenFingerprints` |
| Contained | Each `lake build` and `lake env` runs in its own process group, and a timeout or cancel stops the group | `cancellation_stops_a_running_lake`, `the_callers_timeout_stops_a_running_lake` |
| Lake-native | Lake decides what to build, whether the modules are current, and the import path; search reads only its own payload's manifest | `open_returns_current_modules_and_reports_a_needed_build`, `scripts/check-lake-native.sh` |

## Who owns what

| Part | Owns | Never holds |
| --- | --- | --- |
| Lean package, `lean/` | Extraction: fingerprints, role features, declaration identity and kind, goal elaboration; the driver; the command and feature versions | Ranking; the search path, which the caller names |
| `contract` crate | The JSON that crosses repositories: requests, rows, envelopes, diagnostics, version constants, the driver's request and reply, and the one check on a reply | Ranking; storage |
| `retrieval` crate | Ranking over feature rows, the `Corpus` trait, the rule that merges candidates with lexical hits, and `RETRIEVAL_POLICY_VERSION` | Storage; corpus identity; display; scores in its output |
| `runtime` crate | The Lean payload and its digest, the cache entry, and the Lake runs that build and open it | A Lean process; imports; when to build |
| lean-rs (`lean-toolchain`) | Copying a source package into a locked cache entry, process groups, and the `lake env` command and its answer | Search semantics |
| A host | The Lean process and its limits, the search path roots, the module setup, when to build, and what it shows | Search semantics |

Put new code in the lowest part that owns its inputs. When one Lake command answers a question, ask Lake. Name no host:
the package serves any host, and its code and docs name none. A crate exists only to hide a decision.

## Lean package

| Module | Owns |
| --- | --- |
| `Canonical` | Expression traversal, universe and connective normalization, binder order, and fingerprint keys |
| `RoleFeatures` | Roles, broad-head markers and role keys |
| `Hashing` | The one hash behind every key; a change to it changes every key |
| `LeanCompat` | The only code that names Lean internals that change between releases: imports, listing declarations, private and generated filters, kinds, source ranges, elaboration and goal selection. It returns owned records, never a `Lean.Expr` |
| `ModuleExtraction`, `DeclarationFeatures` | Reading a declaration request, and the rows of the declarations it accepts |
| `GoalElaboration`, `GoalFeatures` | Reading a proof-goal request, and the row of the goal it selects |
| `Json` | Envelopes, versions, request parsing and diagnostics, in namespace `JsonSupport` |
| `Capability` | The command entry points |
| `Driver` | The program a host runs; `LeanSemanticSearchDriver.lean`, outside the library glob, holds the `main` that `lean --run` calls |

Modules split by who owns a fact, not by step. Elaboration and goal selection share source maps, info trees and
metavariable contexts, so both live in `LeanCompat.Frontend`. Declarations and goals share role assignment, so it has a
module of its own.

The declaration command imports the named modules from the current search path, skips private and generated declarations
unless the request asks for them, opens each type with `forallTelescope`, and emits a row per declaration. The
proof-goal command elaborates the request's whole source file with the Lake module setup, takes the tactic state at the
named declaration or position, and emits a row from its first goal's target and the locals that are not implementation
details. Role features name the constants and head of the conclusion and of each hypothesis, and the head of each other
binder's type. A head too common to narrow a search, such as `Eq` or `And`, also adds a `broad_head:<name>` marker.

| Invariant | Test |
| --- | --- |
| Alpha-equivalent statements share their fingerprints | `testCanonicalAlphaStability` |
| A fixed statement keeps its golden keys; a change to them moves `canonical.expr.v3` | `testGoldenFingerprints` |
| Generated declarations, such as matchers, are skipped unless asked for | `testGeneratedFiltering` |
| A row names its module and full name, and its id ends with `:<name>`. `LeanCompat.kindOfConstant` reports `instance` for a registered instance | `testDeclarationIdentity` |
| Rows carry no raw expression and no printed goal | `testDeclarationFeatures`, `testProofGoalFeatures` |
| The commands keep the caller's search path | `testDeclarationFeaturesPreservesAmbientSearchPath`, `testProofGoalFeaturesPreservesAmbientSearchPath` |
| Each setup field takes effect, and a failed one is an error, never a fallback to the header or the search path | `testProofGoalSetupControls` |
| Elaboration reads the whole file, header included, and messages carry file lines | `testProofGoalSeesTheHeader` |

## Driver

A host answers one search by running the driver as its own Lean process:

```sh
LEAN_PATH=<lean_path> LEAN_SYSROOT=<sysroot> <sysroot>/bin/lean --run <driver> SETUP REQUEST
```

`<driver>` is the runtime's `driver()`, and `<lean_path>` joins its `lean_path()` entries. `SETUP` is a file holding
what `lake setup-file` printed for the goal's source file. `REQUEST` is a file holding a `DriverRequest`:

```json
{
  "roots": ["/project/.lake/build/lib/lean", "/toolchain/lib/lean"],
  "goal": { "module": "My.Module", "source_text": "...", "declaration": "t" },
  "declarations": { "modules": [{ "module": "My.Module", "origin": "workspace" }] }
}
```

The driver makes `roots` the module search path, in order, so they must include the toolchain's `lib/lean`. It answers
the proof-goal request with the setup, then the declaration request, and prints one line of JSON,
`{"goal": <envelope>, "declarations": <envelope>}`. What Lean prints as it works goes to standard error. A command's
failure is an error diagnostic in its envelope. The driver exits nonzero, with a message on standard error, only when it
cannot answer: an argument or file is missing, the request is over 16 MiB or is not a request, or `roots` is empty.

`DriverReply::parse` is the one check on a reply. It compares each envelope's schema, command, command version and
feature version with the contract's constants before it reads a row, and fails with `ReplyError::Mismatch` or
`ReplyError::Malformed`. The driver neither checks nor bounds its own output; the host's limit on captured output does.

A host that runs its own Lean process calls the entry points instead. Importing `LeanSemanticSearch.Capability` brings
in all four:

| Declaration in `LeanSemanticSearch` | Type | Answers |
| --- | --- | --- |
| `Capability.declarationResponse` | `Json → IO Json` | A declaration request, with a full envelope |
| `Capability.declarationFeatures` | `String → IO String` | The same, as JSON text |
| `Capability.proofGoalResponse` | `ModuleSetup → Json → IO Json` | A proof-goal request and its Lake setup, with a full envelope |
| `GoalElaboration.runWithSetup` | `ModuleSetup → Json → IO (Except JsonSupport.Error (Array Json))` | The same, as rows or a structured error |

The declaration entry points import from the current search path, which the caller sets first. `runWithSetup` loads the
setup's dynlibs and plugins and uses its imports, artifacts, options, package and module mode. If one fails it returns
an error: it never falls back to the source header or the search path, and never calls `initSearchPath`. A setup for
another module is a request error. The caller keeps the setup's files in place for the whole call, and relative paths in
the setup resolve against its working directory. The driver's path and these names are public, so moving or renaming one
breaks hosts.

| Invariant | Test |
| --- | --- |
| One run prints one line holding both envelopes | `testDriver` |
| `roots` become the search path: a module off them gives `lean_semantic_search.import.failed` | `testDriver` |
| The driver refuses empty `roots` and a command line without its two files | `testDriver` |
| A request has the shape the driver reads | `a_request_has_the_shape_the_driver_reads` |
| A reply from this release parses, and so does its own serialization, to the same value | `a_reply_from_this_release_parses` |
| A change to any of the eight envelope fields is refused | `each_envelope_field_is_checked` |
| A reply from another release names its version, not a missing row field | `the_version_is_checked_before_the_rows` |
| Output that is not a reply is `Malformed` | `output_that_is_not_a_reply_is_malformed` |
| The built driver answers a real goal and the runtime's own declarations, and its reply passes the check | `build_and_open_against_explicit_sysroot` |

## Commands and rows

A declaration request names modules. Leave out `declaration_ids`, or send `null`, to take every eligible declaration; a
nonempty array takes those ids, and `[]` takes none. `include_private` and `include_generated` default to `false`. The
Rust `DeclarationFeatureRequest` leaves out an empty selector when it writes and accepts a missing one when it reads.

```json
{ "modules": [{ "module": "My.Module", "origin": "workspace" }], "include_private": false, "include_generated": false }
```

A proof-goal request carries the source to elaborate and says where the goal is:

```json
{
  "module": "My.Module",
  "source_text": "import My.Module\n\ntheorem t : True := by\n  trivial",
  "file_label": "My/Module.lean",
  "declaration": "t",
  "position": { "line": 4, "column": 3 },
  "namespace": null
}
```

Both commands answer with one envelope:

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

A declaration row holds `declaration_id`, `module`, `name`, `kind`, `feature_version`, four `fingerprints`,
`role_features` (each a `role`, a `key` and a `display` name for diagnostics), `binder_count`, `low_signal_markers` and,
when Lean has the range, a `source` span. Compare `declaration_id`; never parse it, and read `module` and `name`
instead. The kind is one of `axiom`, `definition`, `theorem`, `opaque`, `quot`, `inductive`, `constructor`, `recursor`
or `instance`, which a definition or theorem registered as an instance reports. A proof-goal row holds `goal_id`,
`feature_version`, `fingerprints`, `role_features` and `low_signal_markers`.

A failed command stays in its envelope: `rows` is `[]`, and one error diagnostic gives the code
`lean_semantic_search.request.invalid`, `.import.failed`, `.proof_goal.unavailable` or `.internal`. A declaration
request that repeats a key, even nested or written with a Unicode escape, is invalid. A proof-goal request reaches
`runWithSetup` as parsed `Json`, so the host's parser decides; Lean's `Json.parse` also refuses repeated keys.

| Rust constant | Lean mirror | Value | Covers |
| --- | --- | --- | --- |
| `CAPABILITY_SCHEMA_VERSION` | `JsonSupport.schemaVersion` | `lean-semantic-search.capability.v1` | The envelope |
| `DECLARATION_FEATURES_COMMAND` | `JsonSupport.declarationCommand` | `declaration_features` | The declaration command's name |
| `DECLARATION_FEATURE_COMMAND_VERSION` | `JsonSupport.declarationFeatureCommandVersion` | `declaration_features.v2` | Its request and row shape |
| `PROOF_GOAL_FEATURES_COMMAND` | `JsonSupport.proofGoalCommand` | `proof_goal_features` | The proof-goal command's name |
| `PROOF_GOAL_FEATURE_COMMAND_VERSION` | `JsonSupport.proofGoalFeatureCommandVersion` | `proof_goal_features.v1` | Its request and row shape |
| `CANONICAL_FEATURE_VERSION` | `Canonical.version` | `canonical.expr.v3` | The fingerprint algorithm |
| `SEMANTIC_FEATURE_VERSION` | `JsonSupport.semanticFeatureVersion` | `features.roles.v3` | The algorithm behind each row |
| none | `JsonSupport.roleKeyVersion` | `features.role_key.v1` | The role-key encoding, which Rust never reads |

A change to a name, a shape or an algorithm moves its version on both sides in one commit. Callers compare keys only
under equal versions. Fingerprints now begin with `canonical.expr.v3`, but a caller compares the whole string.

| Invariant | Test |
| --- | --- |
| Kind words match their serialized form | `kind_words_match_the_serialized_form` |
| Rust reads the row Lean writes | `declaration_row_reads_the_extractor_shape` |
| An empty selector is left out when written and accepted when missing | `declaration_discovery_omits_selector_and_accepts_omission` |
| A nonempty selector keeps its ids | `declaration_selection_preserves_nonempty_ids` |
| `[]` takes no declaration and is not an error | `testDeclarationFeatures` |
| Bad JSON, and a proof-goal request without source, give structured errors | `testDiagnostics` |
| A repeated key keeps every version field, empty rows and one `request.invalid` error | `testDuplicateJsonKeys` |
| Lean and Rust name the same versions | `build_and_open_against_explicit_sysroot` |

## Retrieval

`SemanticIndex::from_declarations(rows)` builds an index in memory over rows the caller holds. An anchor is the row
whose matches the caller wants: `Anchor::from_proof_goal(row)` or `Anchor::from_declaration(row)`.
`retrieve_across(corpora, anchor, limit)` ranks one anchor against a slice of corpora and returns a `Retrieval`: its
`policy_version`; its `candidates`, each a `declaration_id`, a 1-based `rank` and `explanations`; and its `diagnostics`.

Ranking runs in four steps:

1. Plan. Each of the anchor's fingerprints and role features becomes a key with a feature family, a base weight and a
   posting limit. A role feature that a `broad_head:` marker names weighs least, has a lower limit, and cannot admit a
   candidate by itself.
2. Score. For each corpus, ask in one batch how many declarations carry each key, its fanout. Skip a key over its limit
   with a `retrieval.posting_pruned` warning (`feature_family`, `fanout`, `posting_limit`). Otherwise add the key's base
   weight, times its rarity in that corpus, to each declaration that carries it, in its family's lane: fingerprints
   score in one lane, role features in the other.
3. Admit. Drop each candidate that no admitting key matched, so a match on broad heads alone finds nothing. This is the
   one head rule.
4. Select. Each lane keeps its best `limit` candidates by lane score and reports any overflow with a
   `retrieval.top_k_saturated` warning (`lane`, which is `fingerprint_statement` or `role_binder`; `limit`; `dropped`).
   The result is the union of the two, ranked by total score, with ties going to the smaller declaration id. It holds up
   to twice `limit` candidates.

Two lanes keep a rare role match that a crowd of strong fingerprint matches would push out of a single bound. The
weights and limits live in `crates/retrieval/src/policy.rs`, and a change to them moves `RETRIEVAL_POLICY_VERSION`, now
`lean-semantic-search.retrieval.v2`. Ranks compare only within one policy version.

Explanations name feature families, never keys: `statement_fingerprint`, `safe_permutation_fingerprint`,
`connective_fingerprint`, `conclusion_fingerprint`, `role_conclusion_const`, `role_hypothesis_const`, `role_head` for
every head role, and `role_other`. Each gives how many of the anchor's keys in that family matched. No score, weight,
posting or key leaves the crate.

`Corpus` is all that ranking reads from a source: `document_total()`, `fanout(keys)` in one batch,
`postings(key, limit)` for keys under their limit, and `declaration_row(id)` to use a member as an anchor.
`SemanticIndex` implements it in memory, and a caller's store, such as an SQL index, can implement it too. Ranking reads
no candidate's row, so a store can answer from counts and indexed scans. The trait carries no display, provenance or
audit field, and retrieval takes no storage dependency. A candidate found in several corpora merges by `declaration_id`,
adding its scores. Candidates name no corpus; the caller knows which corpus is which.

A host that also searches by name, conclusion head or required constants merges those hits with retrieval's through
`merge_hits(lexical, semantic)`. `lexical` holds `LexicalHit { name, name_match }` rows, where `name_match` is
`Some(Exact)`, `Some(Prefix)`, `Some(Substring)`, or `None` for a search that named no name: each search's rows in its
own order, and the searches in the order the host trusts them. `semantic` holds the candidates' full names in rank
order. The result holds one `MergedHit { name, semantic, lexical }` per name: exact matches first, then semantic hits in
rank order, then the other lexical hits in input order. A name takes the place of its first sighting, and later
sightings join it. The merge computes no score and drops nothing; the host takes what it shows from the front. Semantic
hits come before every lexical hit but exact ones, so a host that wants to show lexical hits passes fewer semantic names
than it shows.

| Invariant | Test |
| --- | --- |
| A broad head is capped and cannot admit; another role uses the role limit and can | `broad_head_role_is_capped_and_does_not_admit`, `ordinary_role_uses_role_limit_and_admits` |
| A match on broad heads alone admits no candidate | `broad_head_only_match_is_not_admitted` |
| A broad head weighs less than any other role | `broad_heads_are_downweighted_below_any_real_role` |
| Rarer keys weigh more, and rarity never falls below 1 | `rarity_rewards_selective_features`, `rarity_is_floored_at_one`, `rarity_weighting_orders_selective_features_above_broad` |
| A key over its posting limit is skipped with a `posting_pruned` warning | `high_fanout_role_postings_are_pruned_with_stable_diagnostics` |
| Each lane keeps its best `limit` and reports what it dropped; a zero limit keeps nothing | `keeps_best_within_a_single_lane_and_reports_overflow`, `bounded_top_k_records_saturation_without_panicking`, `zero_limit_drops_everything_without_panicking` |
| The role lane keeps a rare role match that fingerprint matches would push out | `role_lane_rescues_a_match_a_fingerprint_cohort_would_evict`, `role_lane_keeps_a_selective_match_a_fingerprint_cohort_would_evict` |
| Ties break on declaration id | `ties_break_on_declaration_id` |
| Scores add up by declaration id, within and across corpora, and corpus order does not change the result | `role_feature_matching_aggregates_contributions`, `accumulation_by_id_ranks_a_stronger_total_first`, `shared_declaration_across_corpora_merges_once_with_summed_contributions`, `fan_out_merges_candidates_from_every_corpus` |
| A corpus answers fanout, postings and member rows | `corpus_answers_fanout_postings_and_anchor_reconstruction` |
| A proof-goal anchor ranks declarations from its row | `proof_goal_anchor_retrieves_from_source_backed_rows` |
| Results show no key, display name or caller vocabulary | `public_results_expose_no_audit_vocabulary_or_raw_keys`, `fan_out_path_exposes_no_raw_keys_or_audit_vocabulary` |
| Head roles share one family, constants keep their own, and labels match the serialized form | `heads_collapse_to_a_single_family`, `constants_keep_distinct_families`, `label_matches_serialized_form` |
| Exact matches lead, then semantic hits, then the other lexical hits in input order; nothing drops | `exact_matches_lead_then_semantic_hits_then_the_rest`, `other_lexical_hits_keep_the_callers_order`, `every_small_input_merges_by_the_stated_order` |
| Each name appears once, at its first sighting, with every sighting | `a_declaration_found_twice_appears_once_with_each_sighting`, `an_exact_match_brings_its_other_sightings_forward`, `a_repeated_semantic_name_keeps_its_first_rank`, `one_source_alone_keeps_its_order` |
| The weights, limits and lanes match the row pinned for `RETRIEVAL_POLICY_VERSION` | `policy_values_match_the_row_for_their_version` |

## Runtime

`build(input, cancelled)` copies the payload into a cache entry and runs `lake build LeanSemanticSearch` there, with the
Lake of `input.lean_sysroot`. `open(input)` runs `lake build --no-build LeanSemanticSearch`, which builds nothing: when
Lake exits 3, the modules need a build and `Error::needs_build()` is true. Each then runs `lake env`, which builds
nothing, to learn the import path. Both return a `SemanticSearchRuntime` with `package_root()`, `lean_path()`,
`driver()` and `provenance()`. `lean_path()` holds the entries Lake puts on `LEAN_PATH`, in Lake's order and without
Lake's own library directory: lean-rs builds the `lake env` command and reads its answer, and the runtime runs it. A
`lake env` that fails or prints no usable `LEAN_PATH` is an error. Nothing may load the modules while a build writes
them, so a host builds before it serves, then opens.

The payload under `crates/runtime/runtime/` copies the runtime files of `lean/` byte for byte. It leaves out the tests,
`Main.lean`, build outputs and `lean-toolchain`. `lean/VENDORING.md` lists its files and gives the command for its
digest, `RUNTIME_SOURCE_DIGEST`, which covers the Lean sources, the lakefile, the manifest and the licenses but not the
two notes. `ensure_zero_package_manifest` refuses a payload whose `lake-manifest.json` names a package; it is the only
such check.

The cache entry sits under the caller's `cache_root`, keyed by the digest and the toolchain label. Materialization
writes a fresh `lean-toolchain` from `toolchain_label`, renames the Lake package to `lean_semantic_search` in the
lakefile, and records provenance in `semantic-search-runtime.json`. A warm entry with the same provenance is reused; any
other is copied again. A file lock makes calls on one entry take turns. `input.timeout` limits the wait for that lock
and, on its own, the Lake runs that follow: `lake build` and then `lake env` share one limit, so one call may wait that
long and then run Lake that long. Each Lake run has its own process group, and the timeout or `cancelled` stops the
group; the error names the command and the limit. Lake's messages go to `lake-output.log` in the package root, the
build's output first and then what `lake env` printed on standard error, and an error message ends with the log's last
2,000 characters on one line. What `lake env` printed on standard output goes to `lake-env.txt` beside it.

`materialize_source_package(request)` copies the payload for a Lake project that requires the package and builds it
itself. It starts no compiler.

| Invariant | Test |
| --- | --- |
| The recorded digest matches the payload | `runtime_source_digest_matches_recorded_value` |
| The payload matches `lean/` and ships in the crate | `scripts/check-runtime-vendoring.sh` |
| A payload whose manifest names a package is refused | `a_payload_that_names_a_package_is_refused` |
| Materialization writes the caller's toolchain, the renamed package and matching provenance, copies the manifest unchanged, and leaves the tests out | `materialization_writes_toolchain_and_provenance` |
| A warm entry is reused, and a provenance mismatch copies the payload again | `warm_materialization_reuses_existing_entry`, `semantic_provenance_sidecar_mismatch_rematerializes_entry` |
| Calls on one entry take turns | `concurrent_materialization_serializes_same_entry` |
| A cancelled build copies nothing and starts no Lake | `cancelled_build_never_materializes_or_launches` |
| `open` returns Lake's import path and the driver when Lake reports the modules current, and `needs_build` when it exits 3 | `open_returns_current_modules_and_reports_a_needed_build` |
| A failed Lake run names its command and status and ends with Lake's last output, on one line | `a_failed_lake_run_reports_the_end_of_its_output`, `lake_detail_keeps_the_end_of_the_output_on_one_line` |
| A `lake env` answer with no usable `LEAN_PATH` is an error | `an_unusable_import_path_answer_is_an_error` |
| Cancel and the timeout stop a running `lake build` or `lake env`, the two share one limit, and the timeout also limits the wait for the lock | `cancellation_stops_a_running_lake`, `the_callers_timeout_stops_a_running_lake`, `one_limit_covers_both_lake_runs`, `the_callers_timeout_limits_the_wait_for_the_lock` |
| A real build, warm build and open agree, and the driver they ship answers | `build_and_open_against_explicit_sysroot` |

## Where the tests live

Names that start with `test` are Lean checks in `lean/LeanSemanticSearchTest.lean`, which `lake -d lean test` runs. The
others are Rust tests; `cargo nextest run <name>` runs one. `build_and_open_against_explicit_sysroot` runs only on
request; `AGENTS.md` gives its command.
