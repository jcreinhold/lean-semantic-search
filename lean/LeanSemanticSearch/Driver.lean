import LeanSemanticSearch.Capability

/-!
The program a host runs to answer one semantic search. The host passes
`LeanSemanticSearchDriver.lean`, at the root of the runtime package, to
`lean --run`, which calls `main` here. One run answers a proof-goal request and
a declaration request against the same module search path and prints both
envelopes as one line of JSON.

The host owns the process: it chooses the search path, passes the Lake module
setup of the goal's source file, bounds the run's time and output, and checks
the reply with `lean_semantic_search_contract::DriverReply::parse`. This module
owns the request and reply shapes, which
`docs/architecture/01-capability-contract.md` records.
-/

namespace LeanSemanticSearch.Driver

open Lean

/-- The largest request file the driver reads, in bytes. -/
def maxRequestBytes : Nat := 16 * 1024 * 1024

/-- One driver request. `roots` is the module search path the run installs
    before either command, in order; `goal` and `declarations` are the payloads
    of the proof-goal and declaration commands. -/
structure Request where
  roots : Array String
  goal : Json
  declarations : Json
  deriving FromJson

/-- Read and parse a request file, refusing one over `maxRequestBytes`. -/
private def readRequest (path : System.FilePath) : IO Request := do
  let handle ← IO.FS.Handle.mk path .read
  let mut bytes := ByteArray.empty
  repeat
    let chunk ← handle.read (min 65536 (maxRequestBytes + 1 - bytes.size)).toUSize
    if chunk.isEmpty then break
    bytes := bytes ++ chunk
    if bytes.size > maxRequestBytes then
      throw <| IO.userError s!"the request {path} is over {maxRequestBytes} bytes"
  let some text := String.fromUTF8? bytes
    | throw <| IO.userError s!"the request {path} is not UTF-8"
  match (Json.parse text).bind fromJson? with
  | .ok request => pure request
  | .error message => throw <| IO.userError s!"could not read the request {path}: {message}"

/-- Answer one request: install `request.roots` as the module search path, then
    run the proof-goal command with `setup` and the declaration command. The
    reply holds both envelopes, and a command's failure is a diagnostic inside
    its envelope. Throws when the request names no roots. -/
unsafe def run (setup : ModuleSetup) (request : Request) : IO Json := do
  if request.roots.isEmpty then
    throw <| IO.userError "the request names no module search path roots"
  searchPathRef.set (request.roots.toList.map System.FilePath.mk)
  let goal ← Capability.proofGoalResponse setup request.goal
  let declarations ← Capability.declarationResponse request.declarations
  return Json.mkObj [("goal", goal), ("declarations", declarations)]

/-- Run the driver on `SETUP REQUEST`, two file paths: the JSON that
    `lake setup-file` printed for the goal's source file, and a `Request`.
    Print the reply as one line of JSON on standard output; anything Lean or
    the commands print while they work goes to standard error. A bad argument,
    setup or request throws, so the run exits nonzero with the message on
    standard error. -/
unsafe def main (args : List String) : IO Unit := do
  let [setupPath, requestPath] := args
    | throw <| IO.userError "usage: lean --run LeanSemanticSearchDriver.lean SETUP REQUEST"
  let reply ← IO.withStdout (← IO.getStderr) do
    let setup ← ModuleSetup.load setupPath
    run setup (← readRequest requestPath)
  (← IO.getStdout).putStrLn reply.compress

end LeanSemanticSearch.Driver
