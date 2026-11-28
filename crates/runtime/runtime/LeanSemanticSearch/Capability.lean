import LeanSemanticSearch.DeclarationFeatures
import LeanSemanticSearch.GoalElaboration

/-!
Command entry points. `Driver` runs both commands for a host; a host with its
own Lean driver calls them here.

`declarationResponse` and `declarationFeatures` answer the declaration-feature
command with a complete JSON envelope. Proof-goal features need the Lake module
setup of their source: `proofGoalResponse` takes it and answers with a complete
envelope, and `GoalElaboration.runWithSetup`, which this module imports, returns
the bare rows. This package owns the command names, versions, and payloads;
`docs/architecture/01-capability-contract.md` records them.
-/

namespace LeanSemanticSearch.Capability

open Lean (Json ModuleSetup)

private def declarationEnvelope (result : Except JsonSupport.Error (Array Json)) : Json :=
  match result with
  | .ok rows =>
      JsonSupport.responseJson
        JsonSupport.declarationCommand
        JsonSupport.declarationFeatureCommandVersion
        JsonSupport.semanticFeatureVersion
        rows
        #[]
  | .error err =>
      JsonSupport.errorResponseJson
        JsonSupport.declarationCommand
        JsonSupport.declarationFeatureCommandVersion
        JsonSupport.semanticFeatureVersion
        err

/-- Answer one declaration-feature request, given as parsed JSON. Invalid
    fields and import failures come back as an error diagnostic inside the
    envelope. The caller installs the module search path first. -/
unsafe def declarationResponse (payload : Json) : IO Json := do
  let result ←
    match ModuleExtraction.parseModules payload with
    | .error err => pure (.error err)
    | .ok modules => DeclarationFeatures.run payload modules
  pure (declarationEnvelope result)

/-- Answer one declaration-feature request, given as JSON text. Malformed JSON,
    invalid fields, and import failures come back as an error diagnostic inside
    the envelope. The caller installs the module search path first. -/
unsafe def declarationFeatures (requestJson : String) : IO String := do
  match JsonSupport.parsePayload requestJson with
  | .error err => pure (declarationEnvelope (.error err)).compress
  | .ok payload => return (← declarationResponse payload).compress

/-- Answer one proof-goal request with the module setup that Lake chose for its
    source file. A request or elaboration failure comes back as an error
    diagnostic inside the envelope. -/
unsafe def proofGoalResponse (setup : ModuleSetup) (payload : Json) : IO Json := do
  let command := JsonSupport.proofGoalCommand
  let version := JsonSupport.proofGoalFeatureCommandVersion
  let features := JsonSupport.semanticFeatureVersion
  return match ← GoalElaboration.runWithSetup setup payload with
    | .ok rows => JsonSupport.responseJson command version features rows #[]
    | .error err => JsonSupport.errorResponseJson command version features err

end LeanSemanticSearch.Capability
