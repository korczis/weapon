/-
  What `scripts/lean.sh` asks after the build. It is not part of the library.

  * Every theorem of `Weapon` rests on Lean's own three axioms and nothing else. A `sorry`, an
    `axiom` of ours and `native_decide` all show here. The list it prints is `lean/theorems.txt`.
  * The models answer the cases of `tests/proof-cases.json`. Rust tests put the same cases to the
    code, so a constant or a comparison that changes on one side only fails on the other.
-/
import Lean
import Weapon

open Lean Weapon

/-- Whether a file of the library states it. Its name may lie outside the namespace. -/
def ours (env : Environment) (name : Name) : Bool :=
  match env.getModuleIdxFor? name with
  | some file => env.header.moduleNames[file.toNat]!.getRoot == `Weapon
  | none => false

/-- Each theorem or axiom of the library, with the axioms it rests on. -/
def theorems : CoreM (List (Name × List Name)) := do
  let env ← getEnv
  let mut found := []
  for (name, info) in env.constants.map₁.toList do
    let stated := match info with
      | .thmInfo _ => true
      | .axiomInfo _ => true
      | _ => false
    -- `injEq` and the like are made by Lean for each structure, and stand on no line of ours.
    let written := (← findDeclarationRanges? name).isSome
    if ours env name && stated && written then
      let axs := (← collectAxioms name).toList.mergeSort (·.toString ≤ ·.toString)
      found := (name, axs) :: found
  return found.mergeSort (·.1.toString ≤ ·.1.toString)

def field (α : Type) [FromJson α] (case : Json) (name : String) : Except String α :=
  case.getObjValAs? α name

/-- Which of `count` events, `every` apart, run. -/
def fired (g : Guard) (every count : Nat) : List Bool := Id.run do
  let mut recent := []
  let mut out := []
  for i in List.range count do
    out := out ++ [decide (admits g 0 (i * every) recent)]
    recent := step g 0 (i * every) recent
  return out

/-- What the model answers to a case. -/
def answer (model : String) (case : Json) : Except String Json := do
  match model with
  | "score" =>
    let b := Correlation.base (← field Bool case "model")
    return toJson (Correlation.score (← field Nat case "gap") b (← field Nat case "window"))
  | "exec" =>
    let modes := { defaultModes with exec := ← field Bool case "on" }
    return toJson (execAllowed { modes, execToken := ← field String case "token" })
  | "guard" =>
    let g : Guard := ⟨0, ← field Nat case "limit", ← field Nat case "window"⟩
    return toJson (fired g (← field Nat case "every") (← field Nat case "count"))
  | "depth" =>
    let g : Guard := ⟨← field Nat case "most", 1, 1⟩
    return toJson (decide (admits g (← field Nat case "depth") 0 []))
  | "door" =>
    let own ← field Bool case "own"
    let loopback ← field Bool case "loopback"
    let origin := (field String case "origin").toOption
    let listed ← field (List String) case "listed"
    let host ← field String case "host"
    return toJson (welcome (fun _ _ => own) (fun _ => loopback) listed ⟨origin, host⟩)
  | other => throw s!"no model answers `{other}`"

def cases (text : String) : Except String Nat := do
  let all ← (← Json.parse text).getObj?
  let mut asked := 0
  for (model, list) in all.toList do
    if model == "about" then continue
    for case in (← list.getArr?) do
      let told ← answer model (← case.getObjVal? "in")
      let wanted ← case.getObjVal? "out"
      unless told == wanted do
        throw s!"{model}: the model answers {told.compress} to {case.compress}"
      asked := asked + 1
  return asked

#eval show CoreM Unit from do
  let mut bad := []
  for (name, axs) in ← theorems do
    IO.println s!"{name}: {if axs.isEmpty then "none" else ", ".intercalate (axs.map (·.toString))}"
    unless axs.all [``propext, ``Classical.choice, ``Quot.sound].contains do
      bad := name :: bad
  unless bad.isEmpty do throwError "not proven from Lean's own axioms: {bad}"
  let path := (← IO.getEnv "WEAPON_CASES").getD "../tests/proof-cases.json"
  match cases (← IO.FS.readFile path) with
  | .ok asked => if asked < 20 then throwError "only {asked} cases"
  | .error why => throwError why
