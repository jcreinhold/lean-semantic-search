import LeanSemanticSearch.Capability
import LeanSemanticSearch.Canonical
import LeanSemanticSearch.DeclarationFeatures
import LeanSemanticSearch.Driver
import LeanSemanticSearch.GoalElaboration
import LeanSemanticSearch.GoalFeatures
import LeanSemanticSearch.Hashing
import LeanSemanticSearch.Json
import LeanSemanticSearch.LeanCompat
import LeanSemanticSearch.ModuleExtraction
import LeanSemanticSearch.RoleFeatures

/-!
Root module for the Lean semantic search package.

Hosts run `Driver` through `LeanSemanticSearchDriver.lean`, which answers a
proof-goal request and a declaration request in one Lean process. A host with
its own Lean driver calls the commands in `Capability` instead.
-/
