/-
  What `scripts/lean.sh` asks after the build. It is not part of the library.

  * Every theorem of `Weapon` rests on Lean's own three axioms and nothing else. A `sorry`, an
    `axiom` of ours and `native_decide` all show here. The list it prints is `lean/theorems.txt`, with
    the statement of each, so that a bound which was weakened stands in the diff.
  * The models answer the questions below, borders included. The answers are `tests/proof-cases.json`,
    and Rust tests put the same cases to the code: a constant or a comparison that changes on one side
    only fails on the other.
  * A definition, a structure or an inductive relation of the library that no question reaches is named
    there too, under `unasked`, and so is the default of a structure's field.
    `scripts/gates/proofs.mjs` refuses one that is not agreed.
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

def decisionName : Catalogue.Decision → String
  | .approved => "approved" | .own => "own" | .unasked => "unasked" | .waits => "waits" | .changed => "changed"

def stateName : Cases.State → String
  | .draft => "draft" | .confirmed => "confirmed" | .undecided => "undecided" | .rejected => "rejected"
  | .reviewed => "reviewed" | .authorized => "authorized" | .performed => "performed"
  | .verified => "verified" | .unverified => "unverified" | .failed => "failed" | .cancelled => "cancelled"

def stateNamed (name : String) : Except String Cases.State :=
  match Cases.State.all.find? (stateName · == name) with
  | some state => return state
  | none => throw s!"no state {name}"

/-- Which of `count` events, `every` apart, run. -/
def fired (g : Guard) (every count : Nat) : List Bool := Id.run do
  let mut recent := []
  let mut out := []
  for i in List.range count do
    out := out ++ [decide (admits g 0 (i * every) recent)]
    recent := step g 0 (i * every) recent
  return out

/-- A log of `old` lines from before the chain and `count` of it, the oldest first. The texts are numbers. -/
def written (old count : Nat) : List (Log.Line (Log.Ideal Nat) Nat) :=
  let before := (List.range old).map fun text => { n := none, prev := none, text }
  (Log.write Log.ideal before.reverse ((List.range count).map (· + old))).reverse

/-- What somebody makes of it at one place. A line put in has the text 99. -/
def edited (log : List (Log.Line (Log.Ideal Nat) Nat)) (at_ : Nat) :
    String → Except String (List (Log.Line (Log.Ideal Nat) Nat))
  | "none" => .ok log
  | "change" => .ok (log.modify at_ ({ · with text := 99 }))
  | "number" => .ok (log.modify at_ ({ · with n := some 99 }))
  | "prev" => .ok (log.modify at_ ({ · with prev := some (.first none 99) }))
  | "twice" => .ok ((log.modify at_ ({ · with text := 99 })).modify (at_ + 2) ({ · with n := some 99 }))
  | "remove" => .ok (log.eraseIdx at_)
  | "repeat" => .ok (log.take (at_ + 1) ++ log.drop at_)
  | "insert" => .ok (log.insertIdx at_ { n := none, prev := none, text := 99 })
  | "begin" => .ok (log.insertIdx at_ { n := some 1, prev := none, text := 99 })
  | "swap" => .ok (log.take at_ ++ ((log.drop at_).take 2).reverse ++ log.drop (at_ + 2))
  | "cut" => .ok (log.take at_)
  -- Without the line, and written anew from there on.
  | "rewrite" => .ok (Log.write Log.ideal (log.take at_).reverse ((log.drop (at_ + 1)).map (·.text))).reverse
  | other => .error s!"no edit: {other}"

/-- One question to a model: the cases it gets, and how it answers one. -/
structure Question where
  name : String
  cases : List Json
  answer : Json → Except String Json

def most64 : Nat := 2 ^ 64 - 1
def most32 : Nat := 2 ^ 32 - 1

abbrev Ranges := List (Nat × Nat)

def ranges (case : Json) (name : String) : Except String Ranges := do
  let all ← field (List (List Nat)) case name
  all.mapM fun
    | [low, high] => .ok (low, high)
    | other => .error s!"no range: {other}"

def pairs (all : Ranges) : Json := toJson (all.map fun r => [r.1, r.2])

/-- A request against a grant of 100 packets a second for 60 seconds that ends at 1000. -/
def request (granted asked : Ranges) (rate deadline now : Nat) (same : Bool) : Json :=
  json% { "granted": $(pairs granted), "asked": $(pairs asked), "rate": $(rate),
    "deadline": $(deadline), "now": $(now), "same": $(same) }

instance (scope excluded planned : List Weapon.Range) : Decidable (covers scope excluded planned) := by
  unfold covers meets; infer_instance

instance (before after : List Nat) (p : Nat) :
    Decidable (Findings.opened (· ∈ before) (· ∈ after) p) := by
  unfold Findings.opened; infer_instance

instance (before after : List Nat) (p : Nat) :
    Decidable (Findings.closed (· ∈ before) (· ∈ after) p) := by
  unfold Findings.closed; infer_instance

instance (before after silent : List Nat) (p : Nat) :
    Decidable (Findings.toldOpened (· ∈ before) (· ∈ after) (· ∈ silent) p) := by
  unfold Findings.toldOpened; infer_instance

instance (before after silent : List Nat) (p : Nat) :
    Decidable (Findings.toldClosed (· ∈ before) (· ∈ after) (· ∈ silent) p) := by
  unfold Findings.toldClosed; infer_instance

instance (before after silentBefore silentAfter : List Nat) (p : Nat) :
    Decidable (Findings.unanswered (· ∈ before) (· ∈ after) (· ∈ silentBefore) (· ∈ silentAfter) p) := by
  unfold Findings.unanswered; infer_instance

/-- A scanner with `job` records that tells `page` at a time, calls the total `total` and puts the
next page `skew` too far. -/
def scanner (job page total skew : Nat) (at_ : Nat) : Findings.Page Nat :=
  let records := ((List.range job).drop at_).take page
  let behind := at_ + records.length
  ⟨records, if behind < job then some (behind + skew) else none, total⟩

/-- The state of the guard after events, each a depth and the time since the one before, with the proof
that `Reached` speaks of it. The history it keeps is the one `firings_bounded` bounds. -/
def walk (g : Guard) (events : List (Nat × Nat)) :
    { at_ : Nat × List Nat × List Nat // Reached g at_.1 at_.2 } :=
  events.foldl
    (fun ⟨(last, state), reached⟩ (depth, wait) =>
      ⟨(last + wait, stepLog g depth (last + wait) state), .event reached (Nat.le_add_right ..)⟩)
    ⟨(0, [], []), .start⟩

/-- What a caller hears who shows these tokens, each so long after the one before, with the proof that
`Tries.Shown` speaks of the memory. What is answered is a wait, or whether the token was right. -/
def heard (g : Guard) (shown : List (Bool × Nat)) : List Json :=
  let start : { at_ : Nat × List Nat × List Nat // Tries.Shown g at_.1 at_.2 } := ⟨(0, [], []), .start⟩
  (shown.foldl (init := (start, [])) fun (⟨(last, state), h⟩, told) (right, later) =>
    let now := last + later
    let hears := match Tries.answer g now right state.1 with
      | some right => toJson right
      | none => toJson (Tries.wait g now state.1)
    (⟨(now, Tries.after g now right state), .token right h (Nat.le_add_right _ _)⟩, told ++ [hears])).2

/-- The chain after some tries to make it one longer, with the proof that it is a `Chain`. -/
def grow (g : Guard) : Nat → { at_ : Nat × Nat // Chain g at_.1 at_.2 }
  | 0 => ⟨(0, 1), .first⟩
  | tries + 1 =>
    let ⟨(depth, length), chain⟩ := grow g tries
    if bound : depth + 1 ≤ g.maxDepth then ⟨(depth + 1, length + 1), .next chain bound⟩
    else ⟨(depth, length), chain⟩

def effectName : Tools.Effect → String
  | .read => "read"
  | .change => "change"
  | .emit => "emit"

/-- The effect of a name. An empty one says that the operator has no word on the tool. -/
def effectNamed : String → Except String (Option Tools.Effect)
  | "" => .ok none
  | "read" => .ok (some .read)
  | "change" => .ok (some .change)
  | "emit" => .ok (some .emit)
  | other => .error s!"no effect: {other}"

/-- A hint that is not `true` or `false` is absent. -/
def hint : String → Option Bool
  | "true" => some true
  | "false" => some false
  | _ => none

def levelName : Danger.Level → String
  | .low => "low"
  | .medium => "medium"
  | .high => "high"

/-- The level of a name. An empty one says that there is no rule. -/
def levelNamed : String → Except String (Option Danger.Level)
  | "" => .ok none
  | "low" => .ok (some .low)
  | "medium" => .ok (some .medium)
  | "high" => .ok (some .high)
  | other => .error s!"no level: {other}"

def driftName : Danger.State → String
  | .added => "added"
  | .removed => "removed"
  | .changed => "changed"
  | .same => "same"
  | .unread => "unread"

def actNamed : String → Except String Handling.Act
  | "verified" => .ok .verified
  | "copied" => .ok .copied
  | "exported" => .ok .exported
  | "handed_over" => .ok .handedOver
  | "receipt_confirmed" => .ok .receiptConfirmed
  | "retention_changed" => .ok .retentionChanged
  | "copy_disposed" => .ok .copyDisposed
  | other => .error s!"no act: {other}"

/-- One handling as it is asked for: the act, whether it names a recipient, the handover of a receipt, whether
it gives days, and whether the bytes have their hashes at that time. -/
def act (name : String) (to : Bool := false) (of : Option Nat := none) (days : Bool := false)
    (intact : Bool := true) : Json :=
  json% { "act": $(name), "to": $(to), "of": $(of), "days": $(days), "intact": $(intact) }

/-- A place as the program writes it, such as `a1#L2-3`, beside what it says. -/
def placed (text : String) (artifact : Nat) (place : Cases.Place) : String × Cases.Cite :=
  (text, ⟨artifact, place⟩)

/-- The places that the cases cite. -/
def places : List (String × Cases.Cite) := [
  placed "a1" 1 .whole, placed "a2" 2 .whole, placed "a3" 3 .whole, placed "a4" 4 .whole, placed "a5" 5 .whole,
  placed "a0" 0 .whole, placed "a1#L1" 1 (.lines 1 1), placed "a1#L2" 1 (.lines 2 2),
  placed "a1#L1-3" 1 (.lines 1 3), placed "a1#L3" 1 (.lines 3 3), placed "a1#L2-4" 1 (.lines 2 4),
  placed "a1#L4" 1 (.lines 4 4), placed "a1#P1" 1 (.page 1), placed "a1#P2" 1 (.page 2),
  placed "a2#P1" 2 (.page 1), placed "a2#P2" 2 (.page 2), placed "a2#P3" 2 (.page 3), placed "a2#P4" 2 (.page 4),
  placed "a2#L1" 2 (.lines 1 1), placed "a3#L1" 3 (.lines 1 1), placed "a4#L1" 4 (.lines 1 1)]

def placeNamed (text : String) : Except String Cases.Cite :=
  match places.find? (·.1 == text) with
  | some (_, cite) => return cite
  | none => throw s!"no place {text}"

/-- The case they are cited in: three lines, three pages, a picture, and a text that was changed afterwards. -/
def shelf : List Json := [
  json% { "by": "lines", "holds": [true, false, true], "intact": true },
  json% { "by": "pages", "holds": [true, false, true], "intact": true },
  json% { "by": "none", "holds": [], "intact": true },
  json% { "by": "lines", "holds": [true], "intact": false }]

/-- A text of lines is one page, and a text of pages without a line break is one line. -/
def artifactOf (one : Json) : Except String Cases.Artifact := do
  let holds ← field (List Bool) one "holds"
  let intact ← field Bool one "intact"
  match ← field String one "by" with
  | "lines" => return { intact, text := true, lines := holds, pages := [holds.any id] }
  | "pages" => return { intact, text := true, lines := [holds.any id], pages := holds }
  | _ => return { intact, text := false, lines := [], pages := [] }

/-- The entries of a case, with the proof that each of them is `Sound`. -/
abbrev Entered :=
  { log : List Handling.Entry // ∀ place x, log[place]? = some x → Handling.Sound log place x }

def Entered.and (past : Entered) (e : Handling.Entry) : Entered :=
  ⟨Handling.enter past.1 e, Handling.enter_sound past.1 e past.2⟩

def host (x : Nat) : Json := toJson x
def idle (most : Nat) : Json := toJson [most]

/-- Every question. A border stands beside what lies on either side of it. -/
def questions : List Question := [
  { name := "score"
    cases := [0, 1, 100, 299, 300, 301, most64 - 1000].flatMap fun gap =>
      [0, 1, 300, most64].flatMap fun window => [true, false].map fun model =>
        json% { "gap": $(gap), "window": $(window), "model": $(model) }
    answer := fun case => do
      let b := Correlation.base (← field Bool case "model")
      return toJson (Correlation.score (← field Nat case "gap") b (← field Nat case "window")) },
  { name := "modes"
    cases := ["introspect", "orchestrate", "exec"].map fun mode => json% { "mode": $(mode) }
    answer := fun case => do
      match ← field String case "mode" with
      | "introspect" => return toJson defaultModes.introspect
      | "orchestrate" => return toJson defaultModes.orchestrate
      | _ => return toJson defaultModes.exec },
  { name := "exec"
    cases := [true, false].flatMap fun on =>
      ["", " ", "secret", "exec-token-of-thirty-one-letter", "exec-token-of-thirty-two-letters"].map fun token =>
      json% { "on": $(on), "token": $(token) }
    answer := fun case => do
      let modes := { defaultModes with exec := ← field Bool case "on" }
      return toJson (execAllowed { modes, execToken := ← field String case "token" }) },
  { name := "effect"
    cases := ["true", "false", ""].flatMap fun reads => ["true", "false", ""].flatMap fun opens =>
      ["read", "change", "emit", ""].flatMap fun word => [true, false].map fun allowed =>
        json% { "read_only": $(reads), "open_world": $(opens), "operator": $(word),
          "allowed": $(allowed) }
    answer := fun case => do
      let word ← effectNamed (← field String case "operator")
      let reads := hint (← field String case "read_only")
      let effect := Tools.effectOf reads (hint (← field String case "open_world")) word
      let allowed ← field Bool case "allowed"
      return json% { "effect": $(effectName effect), "runs": $(Tools.runs effect allowed) } },
  { name := "asks"
    cases := ["true", "false", ""].flatMap fun reads => ["true", "false", ""].flatMap fun destroys =>
      ["read", "change", "emit", ""].flatMap fun word => [true, false].map fun named =>
        json% { "read_only": $(reads), "destructive": $(destroys), "operator": $(word),
          "named": $(named) }
    answer := fun case => do
      let word ← effectNamed (← field String case "operator")
      let reads := hint (← field String case "read_only")
      let destroys := hint (← field String case "destructive")
      return toJson (Tools.asks reads destroys word (← field Bool case "named")) },
  { name := "needs"
    cases := [true, false].flatMap fun shows => [true, false].flatMap fun introspect =>
      [true, false].map fun orchestrate =>
        json% { "shows": $(shows), "introspect": $(introspect), "orchestrate": $(orchestrate) }
    answer := fun case => do
      let needs := if ← field Bool case "shows" then .introspect else .orchestrate
      let modes := { defaultModes with
        introspect := ← field Bool case "introspect", orchestrate := ← field Bool case "orchestrate" }
      return toJson (Tools.met needs modes) },
  { name := "decision"
    cases := [true, false].flatMap fun own => [0, 1, 2].flatMap fun approved => [true, false].flatMap fun pinned =>
      [true, false].map fun run =>
        json% { "own": $(own), "approved": $(approved), "pinned": $(pinned), "run": $(run) }
    -- The tool has the hash 1. Nought says that `approved` does not name it.
    answer := fun case => do
      let approved ← field Nat case "approved"
      let decision := Catalogue.decide {
        own := ← field Bool case "own", approved := if approved = 0 then none else some approved,
        pinned := ← field Bool case "pinned", run := ← field Bool case "run" } 1
      return json% { "decision": $(decisionName decision), "open": $(decision.opens) } },
  { name := "fitting"
    cases := [[], [3], [10], [11], [4, 6], [4, 7], [4, 6, 1], [11, 1], [2, 9, 1], [1, 1, 1, 1]].flatMap
      fun (sizes : List Nat) => [0, 10].map fun room => json% { "room": $(room), "sizes": $(sizes) }
    answer := fun case => do
      return toJson (Catalogue.fitting (← field Nat case "room") (← field (List Nat) case "sizes")) },
  { name := "danger"
    cases := [true, false].flatMap fun signs => [true, false].flatMap fun raised =>
      [true, false].flatMap fun plugin => [true, false].flatMap fun read =>
        [(false, true), (true, false), (true, true)].flatMap fun (code, strict) =>
        [0, 1, 2].flatMap fun bound => ["low", "medium", "high", ""].map fun rule =>
          json% { "code": $(code), "strict": $(strict), "signs": $(signs), "raised": $(raised), "plugin": $(plugin), "read": $(read),
            "bound": $(bound), "rule": $(rule) }
    -- The capability has the hash 1. A rule with nought has none.
    answer := fun case => do
      let own := Danger.coded (Danger.found (← field Bool case "signs")) (← field Bool case "code")
        (← field Bool case "strict")
      let own := Danger.through own (← field Bool case "raised")
      let bound ← field Nat case "bound"
      let hash := if bound = 0 then none else some bound
      let rule := (← levelNamed (← field String case "rule")).map (Danger.Rule.mk · hash)
      let now := if ← field Bool case "read" then some 1 else none
      let level := Danger.settled own ⟨← field Bool case "plugin", now⟩ rule
      return json% { "level": $(levelName level), "closed": $(!Danger.permitted level false),
        "elevated": $(Danger.permitted level true) } },
  { name := "begins"
    cases := [(true, true), (false, true), (true, false)].flatMap fun (signs, read) =>
      ["low", "high", ""].flatMap fun rule => [0, 1, 2].flatMap fun bound => [0, 1, 2].flatMap fun wanted =>
        [true, false].map fun elevated =>
          json% { "signs": $(signs), "read": $(read), "rule": $(rule), "bound": $(bound), "wanted": $(wanted),
            "elevated": $(elevated) }
    -- What is there now has the hash 1. Nought says that the rule is for none, or that the caller names none.
    answer := fun case => do
      let hash := fun (n : Nat) => if n = 0 then none else some n
      let bound ← field Nat case "bound"
      let rule := (← levelNamed (← field String case "rule")).map (Danger.Rule.mk · (hash bound))
      let now := if ← field Bool case "read" then some 1 else none
      return toJson (Danger.begins (Danger.found (← field Bool case "signs")) ⟨false, now⟩ rule
        (hash (← field Nat case "wanted")) (← field Bool case "elevated")) },
  -- Person 1 ends at 1000, the agent 2 acts for them and has no end of its own, the agent 3 ends before its
  -- person 4, who has none. Nobody of the list is 9.
  { name := "in_force"
    cases := [999, 1000, 1001].flatMap fun now =>
      Json.mkObj [("now", toJson now)] :: ([(1, 0), (2, 1), (3, 4), (4, 0), (9, 0)] : Ranges).map fun (id, acts) =>
        json% { "now": $(now), "id": $(id), "acts_for": $(acts) }
    answer := fun case => do
      let all : List Who.Principal := [⟨1, some 1000⟩, ⟨2, none⟩, ⟨3, some 999⟩, ⟨4, none⟩]
      let who := (field Nat case "id").toOption.map fun id =>
        Who.Asks.mk id ((field Nat case "acts_for").toOption.filter (· ≠ 0))
      return toJson (Who.inForce all (← field Nat case "now") who) },
  -- The lines of a log, oldest first: [0, run, whom] begins, [1, run, 0] ended well, [2, run, 0] failed and
  -- [3, 0, 0] is another line. Asked is what provider 1 is known for.
  { name := "seen"
    cases := ([[], [[0, 1, 1]], [[1, 1, 0]], [[0, 1, 1], [1, 1, 0]], [[0, 1, 1], [2, 1, 0]],
        [[0, 1, 2], [1, 1, 0]], [[1, 1, 0], [0, 1, 1]], [[0, 1, 1], [3, 0, 0], [1, 1, 0], [3, 0, 0]],
        [[0, 1, 1], [1, 1, 0], [2, 1, 0]], [[0, 1, 1], [0, 2, 1], [1, 2, 0], [1, 1, 0]],
        [[0, 1, 1], [0, 2, 2], [2, 2, 0], [1, 1, 0]], [[0, 1, 1], [1, 1, 0], [0, 2, 1], [2, 2, 0]],
        [[0, 1, 1], [2, 1, 0], [0, 1, 1], [1, 1, 0]], [[0, 1, 1], [1, 3, 0], [2, 1, 0], [1, 1, 0]]]
        : List (List (List Nat))).map fun log => json% { "log": $(log) }
    answer := fun case => do
      let log ← (← field (List (List Nat)) case "log").mapM fun
        | [0, run, whom] => .ok (Seen.Line.begins run whom)
        | [1, run, _] => .ok (Seen.Line.ends run true)
        | [2, run, _] => .ok (Seen.Line.ends run false)
        | [3, _, _] => .ok Seen.Line.other
        | line => throw s!"no line {line}"
      return json% { "answered": $(Seen.last 1 true log.reverse), "failed": $(Seen.last 1 false log.reverse) } },
  { name := "starts"
    cases := ["passive", "active", "local"].flatMap fun mode => [true, false].flatMap fun limits =>
      [("none", false), ("hand", false), ("mcp", false), ("mcp", true)].flatMap fun (given, opened) =>
        [true, false].flatMap fun granted => [true, false].flatMap fun orchestrate =>
          [true, false].map fun elevated =>
            json% { "mode": $(mode), "limits": $(limits), "given": $(given), "opened": $(opened),
              "granted": $(granted), "orchestrate": $(orchestrate), "elevated": $(elevated) }
    answer := fun case => do
      -- The one local program that there is.
      let jq := (← field String case "mode") == "local"
      let run : Arsenal.Run := {
        jq, opened := ← field Bool case "opened"
        mode := ← (match ← field String case "mode" with
          | "passive" => .ok .passive
          | "active" => .ok .active
          | "local" => .ok .byHand
          | other => throw s!"no mode {other}")
        limits := ← field Bool case "limits", granted := ← field Bool case "granted"
        given := ← (match ← field String case "given" with
          | "none" => .ok none
          | "hand" => .ok (some .hand)
          | "mcp" => .ok (some .mcp)
          | other => throw s!"no door {other}")
        modes := { defaultModes with orchestrate := ← field Bool case "orchestrate" }
        elevated := ← field Bool case "elevated" }
      return json% { "starts": $(Arsenal.starts run), "looked_up": $(Arsenal.starts (Arsenal.lookedUp run)) } },
  { name := "cited"
    cases :=
      let one := places.flatMap fun (place, _) => [([place], []), (["a1"], [place])]
      let more : List (List String × List String) :=
        [([], []), ([], ["a1"]), ([], ["a5"]), (["a1#L1", "a1#L4"], []), (["a1#L1", "a2#P3"], ["a1#L3"])]
      (one ++ more).flatMap fun (supports, contradicts) => [true, false].map fun needs =>
        json% { "case": $(shelf), "needs": $(needs), "supports": $(supports), "contradicts": $(contradicts) }
    answer := fun case => do
      let shelf ← (← field (List Json) case "case").mapM artifactOf
      let cites := fun name => do (← field (List String) case name).mapM placeNamed
      return toJson (Cases.accepted shelf (← field Bool case "needs") (← cites "supports") (← cites "contradicts")) },
  { name := "handling"
    cases :=
      let given := act "handed_over" (to := true)
      let receipt := fun n => act "receipt_confirmed" (of := some n)
      ([[given, receipt 1, receipt 1], [receipt 1, given, receipt 1], [receipt 0, receipt 1],
        [act "copied", given, receipt 1, receipt 2, receipt 3, receipt 4], [act "handed_over", receipt 1],
        [act "receipt_confirmed", act "copied" (to := true), act "copied" (days := true)],
        [given, act "copied" (of := some 1), act "copy_disposed", receipt 3, receipt 1],
        [act "verified", act "verified" (intact := false), act "copied" (intact := false), act "verified"],
        [act "retention_changed", act "retention_changed" (days := true), act "exported"],
        [act "handed_over" (to := true) (days := true), act "retention_changed" (to := true) (days := true)]]
        : List (List Json)).map fun all => json% { "all": $(all) }
    -- Which of them are taken.
    answer := fun case => do
      let all ← (← field (List Json) case "all").mapM fun one => do
        return Handling.Entry.mk (← actNamed (← field String one "act")) (← field Bool one "to")
          (← field (Option Nat) one "of") (← field Bool one "days") (← field Bool one "intact")
      let none : Entered := ⟨[], by simp⟩
      let (_, taken) := all.foldl (fun (past, out) e =>
        let now := past.and e
        (now, out ++ [decide (past.1.length < now.1.length)])) (none, [])
      return toJson taken },
  { name := "drift"
    cases := [true, false].flatMap fun read => [0, 1, 2].flatMap fun before =>
      [0, 1, 2].map fun after =>
        json% { "read": $(read), "before": $(before), "after": $(after) }
    -- Nought says that the manifest does not name it.
    answer := fun case => do
      let hash := fun (n : Nat) => if n = 0 then none else some n
      let state := Danger.state (← field Bool case "read") (hash (← field Nat case "before"))
        (hash (← field Nat case "after"))
      return toJson (state.map driftName) },
  { name := "review"
    cases := [true, false].flatMap fun action => Cases.State.all.flatMap fun s => Cases.State.all.map fun t =>
      json% { "action": $(action), "from": $(stateName s), "to": $(stateName t) }
    answer := fun case => do
      let s ← stateNamed (← field String case "from")
      let t ← stateNamed (← field String case "to")
      return toJson (if ← field Bool case "action" then Cases.moves s t else Cases.judges s t) },
  { name := "went"
    cases := [[], ["draft"], ["reviewed"], ["reviewed", "draft"],
        ["verified", "performed", "authorized", "reviewed", "draft"], ["verified", "performed", "reviewed", "draft"],
        ["verified", "authorized", "reviewed", "draft"], ["performed", "authorized", "draft"],
        ["verified", "unverified", "performed", "authorized", "reviewed", "draft"],
        ["verified", "performed", "authorized", "reviewed"], ["cancelled", "reviewed", "draft"]].map
      fun (way : List String) => json% { "way": $(way) }
    answer := fun case => do
      let way ← (← field (List String) case "way").mapM stateNamed
      return toJson (Cases.went way) },
  { name := "together"
    cases := [[], ["found"], ["nothing_found"], ["partial"], ["found", "nothing_found"],
        ["nothing_found", "nothing_found"], ["found", "unavailable"], ["nothing_found", "denied"],
        ["cancelled", "cancelled"], ["found", "found", "limit_exceeded"]].map fun (all : List String) =>
      json% { "all": $(all) }
    answer := fun case => do
      let all ← field (List String) case "all"
      let told := Cases.together (all.map fun word =>
        { whole := word == "found" || word == "nothing_found", found := word == "found" })
      -- What was found beside a part is told by the runs, so only a whole answer says it here.
      return json% { "whole": $(told.whole), "found": $(told.whole && told.found) } },
  { name := "ending"
    cases := [0, 1].flatMap fun left => [true, false].flatMap fun decided => [true, false].flatMap fun cannot =>
      [true, false].map fun asks =>
        json% { "left": $(left), "decided": $(decided), "cannot_decide": $(cannot), "asks": $(asks) }
    answer := fun case => do
      let stands : Cases.Stands := {
        left := ← field Nat case "left", decided := ← field Bool case "decided",
        cannotDecide := ← field Bool case "cannot_decide", asks := ← field Bool case "asks" }
      return toJson (match Cases.ending stands with
        | .open => "open" | .answered => "answered" | .cannotDecide => "cannot_decide") },
  { name := "verdict"
    cases := [true, false].flatMap fun broken => [true, false].flatMap fun out => [1, 4].flatMap fun lines =>
      [0, 1, 3, 4].map fun confirmed =>
        json% { "broken": $(broken), "left_out": $(out), "lines": $(lines), "confirmed": $(Nat.min confirmed lines) }
    answer := fun case => do
      let seen : Evidence.Seen := {
        broken := ← field Bool case "broken", leftOut := ← field Bool case "left_out",
        lines := ← field Nat case "lines", confirmed := ← field Nat case "confirmed" }
      return toJson (match Evidence.verdict seen with
        | .holds => "holds" | .unknown => "cannot tell" | .broken => "BROKEN") },
  { name := "signs"
    cases := [[], [(4, 4)], [(4, 4), (6, 6)]].flatMap fun (past : Ranges) => [3, 4, 5, 6, 7].flatMap fun lines =>
      [4, 6].map fun head => json% { "past": $(pairs past), "lines": $(lines), "head": $(head) }
    answer := fun case => do
      let past := (← ranges case "past").foldl Evidence.asked []
      return toJson (Evidence.signs past (← field Nat case "lines") (← field Nat case "head")) },
  { name := "eyes"
    cases :=
      let all := ["", "person 1", "person 2", "agent 1", "agent 2", "service 1"]
      all.flatMap fun wrote => all.map fun reviewed => json% { "wrote": $(wrote), "reviewed": $(reviewed) }
    answer := fun case => do
      let who := fun (word : String) => match word with
        | "person 1" => some (⟨.person, 1, 0⟩ : Evidence.Who)
        | "person 2" => some ⟨.person, 2, 0⟩
        | "agent 1" => some ⟨.agent, 3, 1⟩
        | "agent 2" => some ⟨.agent, 3, 2⟩
        | "service 1" => some ⟨.service, 1, 0⟩
        | _ => none
      return toJson (match Evidence.eyes (who (← field String case "wrote")) (who (← field String case "reviewed")) with
        | .two => "two" | .same => "same" | .unknown => "unknown") },
  { name := "image"
    cases := [true, false].flatMap fun refused => [true, false].flatMap fun read => [true, false].flatMap fun stored =>
      [true, false].flatMap fun same => [true, false].flatMap fun errors => [true, false].map fun success =>
        json% { "refused": $(refused), "read": $(read), "stored": $(stored), "same": $(same), "errors": $(errors),
          "success": $(success) }
    answer := fun case => do
      let seen : Images.Seen := {
        refused := ← field Bool case "refused", read := ← field Bool case "read", stored := ← field Bool case "stored",
        same := ← field Bool case "same", errors := ← field Bool case "errors", success := ← field Bool case "success" }
      let word := fun (a : String) => match a with
        | "yes" => Images.Agrees.yes | "no" => .no | "not_compared" => .notCompared | _ => .notGiven
      let copied := ["not_given", "yes", "no", "not_compared"].filter fun a => Images.mayCopy (Images.judge seen) (word a) true
      let verdict := match Images.judge seen with
        | .whole => "whole" | .damaged => "damaged" | .cutShort => "cut_short" | .noImage => "no_image"
        | .notKnown => "not_known"
      return json% { "verdict": $(verdict), "copied": $(copied) } },
  { name := "guard"
    cases := [0, 1, 2].flatMap fun limit => [0, 5, 10].flatMap fun window =>
      [0, 4, 5, 6].map fun every =>
        json% { "limit": $(limit), "window": $(window), "every": $(every), "count": 7 }
    answer := fun case => do
      let g : Guard := ⟨0, ← field Nat case "limit", ← field Nat case "window"⟩
      return toJson (fired g (← field Nat case "every") (← field Nat case "count")) },
  { name := "depth"
    cases := [0, 4, most32].flatMap fun most => [0, 1, 4, 5, most32].map fun depth =>
      json% { "most": $(most), "depth": $(depth) }
    answer := fun case => do
      let g : Guard := ⟨← field Nat case "most", 1, 1⟩
      return toJson (decide (admits g (← field Nat case "depth") 0 [])) },
  { name := "firings"
    cases :=
      let events : List Ranges := [[], [(0, 0)], [(0, 3), (0, 3), (0, 3), (0, 3), (0, 3), (0, 3)],
        [(0, 0), (1, 0), (2, 0), (3, 0), (1, 0)], [(0, 0), (0, 4), (0, 0), (0, 1), (0, 4), (0, 1)],
        [(3, 0), (0, 9), (3, 1), (1, 0), (0, 10), (0, 100)]]
      events.flatMap fun events => [0, 1, 2, 3].flatMap fun limit => [0, 5, 10].map fun window =>
        json% { "most": 2, "limit": $(limit), "window": $(window), "events": $(pairs events) }
    answer := fun case => do
      let g : Guard := ⟨← field Nat case "most", ← field Nat case "limit", ← field Nat case "window"⟩
      let ⟨(last, _, log), _⟩ := walk g (← ranges case "events")
      return json% { "log": $(log), "inside": $((kept g last log).length) } },
  { name := "tries"
    cases :=
      let wrong := fun n later => List.replicate n (false, later)
      let histories : List (List (Bool × Nat)) := [[], [(true, 0)], wrong 9 0 ++ [(true, 0), (false, 0), (true, 5)],
        wrong 10 0 ++ [(true, 0), (true, 59999), (true, 1)], wrong 12 1000 ++ [(false, 48000), (true, 1000), (true, 0)],
        wrong 10 6000 ++ [(true, 5999), (false, 1), (true, 0), (true, 6000)]]
      histories.map toJson
    answer := fun case => do
      let shown : List (Bool × Nat) ← fromJson? case
      let g : Guard := ⟨0, 10, 60000⟩
      return toJson (heard g shown) },
  { name := "chain"
    cases := [0, 1, 4].flatMap fun most => [0, 1, 3, 4, 5, 9].map fun tries =>
      json% { "most": $(most), "tries": $(tries) }
    answer := fun case => do
      let g : Guard := ⟨← field Nat case "most", 1, 1⟩
      return toJson (grow g (← field Nat case "tries")).1.2 },
  { name := "cascade"
    cases := [0, 1, 2, 7, 30].flatMap fun most => [0, 1, 2, 3].flatMap fun each => [0, 1, 2].map fun deep =>
      json% { "most": $(most), "each": $(each), "deep": $(deep) }
    answer := fun case => do
      let each ← field Nat case "each"
      let deep ← field Nat case "deep"
      -- What is due is the depth of an event. One that is not too deep causes `each` more.
      let causes := fun (_ depth : Nat) => if depth < deep then List.replicate each (depth + 1) else []
      let (firings, left) := cascade causes (← field Nat case "most") [0]
      return json% { "firings": $(firings.length), "left": $(left) } },
  { name := "door"
    cases := [
        ("", "x", false, false),
        ("http://127.0.0.1:8787", "127.0.0.1:8787", true, true),
        ("https://127.0.0.1:8787", "127.0.0.1:8787", true, false),
        ("http://127.0.0.1:9999", "127.0.0.1:8787", true, false),
        ("https://a.example", "127.0.0.1:8787", true, false),
        ("https://b.example", "127.0.0.1:8787", true, false),
        ("null", "127.0.0.1:8787", true, false),
        ("http://evil.example:8787", "evil.example:8787", false, true)
      ].flatMap fun (origin, host, loopback, own) =>
        [[], ["https://a.example"]].map fun (listed : List String) =>
          let page := if origin.isEmpty then Json.null else toJson origin
          json% { "origin": $(page), "host": $(host), "loopback": $(loopback), "own": $(own),
            "listed": $(listed) }
    answer := fun case => do
      let own ← field Bool case "own"
      let loopback ← field Bool case "loopback"
      let origin := (field String case "origin").toOption
      let listed ← field (List String) case "listed"
      let host ← field String case "host"
      return toJson (welcome (fun _ _ => own) (fun _ => loopback) listed ⟨origin, host⟩) },
  { name := "permits"
    cases :=
      let one := [(10, 20)]
      let scopes : List (Ranges × Ranges) := [
        (one, one), (one, [(9, 20)]), (one, [(10, 21)]), (one, [(15, 15)]), (one, []), ([], one),
        ([], []), (one, [(12, 13), (40, 41)]), ([(10, 20), (30, 40)], [(12, 13), (30, 40)]),
        ([(10, 20), (30, 40)], [(20, 30)]), ([(0, most32)], [(0, most32)]),
        ([(0, most32 - 1)], [(most32, most32)])]
      scopes.map (fun (granted, asked) => request granted asked 100 60 0 true)
        ++ [0, 99, 101, most64].map (request one one · 60 0 true)
        ++ [0, 59, 61, most64].map (request one one 100 · 0 true)
        ++ [999, 1000, 1001, most64].map (request one one 100 60 · true)
        ++ [request one one 100 60 0 false]
    answer := fun case => do
      let token : Token := ⟨← ranges case "granted", 100, 60, 1000, 7⟩
      let nonce := if ← field Bool case "same" then 7 else 8
      let asked : Request :=
        ⟨← ranges case "asked", ← field Nat case "rate", ← field Nat case "deadline", nonce⟩
      return toJson (decide (permits token asked (← field Nat case "now"))) },
  { name := "covers"
    cases := ([
        ([(10, 20)], [], [(10, 20)]), ([(10, 20)], [], []), ([(10, 20)], [], [(9, 20)]),
        ([(10, 20)], [], [(10, 21)]), ([(10, 20)], [(15, 16)], [(10, 14), (17, 20)]),
        ([(10, 20)], [(15, 16)], [(10, 15)]), ([(10, 20)], [(15, 16)], [(16, 20)]),
        ([(10, 20)], [(12, 12)], [(11, 13)]), ([(10, 20)], [(0, 9), (21, 30)], [(10, 20)]),
        ([(10, 20), (30, 40)], [], [(11, 12), (30, 40)]), ([(10, 20), (30, 40)], [], [(20, 30)]),
        ([(0, most32)], [], [(0, most32)]), ([(0, most32)], [(most32, most32)], [(0, most32)])
      ] : List (Ranges × Ranges × Ranges)).map fun (scope, excluded, planned) =>
        json% { "scope": $(pairs scope), "excluded": $(pairs excluded), "planned": $(pairs planned) }
    answer := fun case => do
      let (scope, excluded) := (← ranges case "scope", ← ranges case "excluded")
      return toJson (decide (covers scope excluded (← ranges case "planned"))) },
  { name := "changes"
    cases :=
      let scans : List (List Nat) := [[], [1], [1, 2], [2, 3], [0, 65535]]
      scans.flatMap fun before => scans.map fun after =>
        json% { "before": $(before), "after": $(after) }
    answer := fun case => do
      let (before, after) := (← field (List Nat) case "before", ← field (List Nat) case "after")
      let ports := [0, 1, 2, 3, 65535]
      let opened := ports.filter fun p => decide (Findings.opened (· ∈ before) (· ∈ after) p)
      let closed := ports.filter fun p => decide (Findings.closed (· ∈ before) (· ∈ after) p)
      return json% { "opened": $(opened), "closed": $(closed) } },
  { name := "unanswered"
    cases :=
      let scans : List (List Nat) := [[], [1], [1, 2]]
      let silent : List (List Nat) := [[], [1], [2, 3], [0, 1, 2, 65535]]
      scans.flatMap fun before => scans.flatMap fun after =>
        silent.flatMap fun first => silent.map fun second =>
          json% { "before": $(before), "after": $(after), "silent_before": $(first), "silent_after": $(second) }
    answer := fun case => do
      let (before, after) := (← field (List Nat) case "before", ← field (List Nat) case "after")
      let first ← field (List Nat) case "silent_before"
      let second ← field (List Nat) case "silent_after"
      let ports := [0, 1, 2, 3, 65535]
      let opened := ports.filter fun p =>
        decide (Findings.toldOpened (· ∈ before) (· ∈ after) (· ∈ first) p)
      let closed := ports.filter fun p =>
        decide (Findings.toldClosed (· ∈ before) (· ∈ after) (· ∈ second) p)
      let unknown := ports.filter fun p =>
        decide (Findings.unanswered (· ∈ before) (· ∈ after) (· ∈ first) (· ∈ second) p)
      return json% { "opened": $(opened), "closed": $(closed), "unanswered": $(unknown) } },
  { name := "read"
    cases := [
        -- the job's records, those of a page, what the job and the page call the total, the skew
        (0, 5, 0, 0, 0), (1, 5, 1, 1, 0), (5, 5, 5, 5, 0), (6, 5, 6, 6, 0), (10, 5, 10, 10, 0),
        (6, 5, 7, 6, 0), (6, 5, 5, 6, 0), (6, 5, 6, 7, 0), (6, 5, 6, 5, 0), (6, 5, 6, 6, 1),
        (6, 0, 6, 6, 0), (1000, 1, 1000, 1000, 0), (1001, 1, 1001, 1001, 0)
      ].map fun (job, page, count, total, skew) =>
        json% { "job": $(job), "page": $(page), "count": $(count), "total": $(total),
          "skew": $(skew), "pages": 1000 }
    answer := fun case => do
      let ask := scanner (← field Nat case "job") (← field Nat case "page")
        (← field Nat case "total") (← field Nat case "skew")
      let got := Findings.read ask (← field Nat case "count") (← field Nat case "pages") []
      return toJson (got.map (·.length)) },
  { name := "follow"
    cases := [0, 1, 5].flatMap fun log => [0, 2].flatMap fun cursor =>
      ([[], [0], [1], [2, 2], [2, 0, 2, 2], [5], [9]] : List (List Nat)).map fun pages =>
        json% { "log": $(log), "cursor": $(cursor), "pages": $(pages) }
    answer := fun case => do
      let log := List.range (← field Nat case "log")
      let (kept, cursor) := Follow.follow log (← field Nat case "cursor") (← field (List Nat) case "pages")
      return json% { "kept": $(kept), "cursor": $(cursor) } },
  { name := "loss"
    cases :=
      let logs : List (List Bool) := [[], [false], [true], [false, true], [true, false, true]]
      logs.flatMap fun old => (logs ++ [[true, true, false, false]]).flatMap fun new =>
        (List.range (old.length + 1)).flatMap fun start =>
          (List.range (start + 1)).map fun held =>
            json% { "old": $(old), "new": $(new), "start": $(start), "held": $(held) }
    answer := fun case => return toJson (Follow.toldLost (← field (List Bool) case "old")
      (← field (List Bool) case "new") (← field Nat case "start") (← field Nat case "held")) },
  { name := "joined"
    cases := ([[], [(5, 9)], [(1, 2), (3, 4)], [(1, 2), (4, 5)], [(1, 9), (2, 3), (11, 12)],
        [(1, 4), (1, 6), (7, 7)], [(0, most32), (3, 4)], [(0, most32 - 1), (most32, most32)],
        [(0, 0), (most32, most32)]] : List Ranges).map fun of => json% { "of": $(pairs of) }
    answer := fun case => return pairs (joined (← ranges case "of")) },
  { name := "handed"
    cases :=
      let targets : List Ranges := [[(8, 15)], [(7, 16)], [(0, 1), (3, 3)], [(0, most32)],
        [(most32 - 2, most32)]]
      let holes : List Ranges := [[], [(8, 8)], [(15, 20)], [(9, 14), (11, 12)], [(0, most32)],
        [(most32, most32)], [(0, 7), (16, most32)]]
      targets.flatMap fun of => holes.map fun without =>
        json% { "of": $(pairs of), "without": $(pairs without) }
    answer := fun case => return pairs (handed (← ranges case "of") (← ranges case "without")) },
  -- A number of `all` is a host that was found, and `[n]` an idle step that takes at most so many.
  -- Each asks for 10 to 20 and 30 without 15 to 16.
  { name := "flow"
    cases := ([[], [host 10], [host 9, host 10, host 20, host 21, idle 9],
        [host 14, host 15, host 16, host 17, idle 9], [host 30, host 29, host 31, idle 1],
        [host 12, host 12, idle 9, host 12, idle 9], [idle 3, host 11, idle 0, idle 1, idle 1],
        [host 13, host 11, host 12, idle 2, host 10, host 13, idle 1, idle 5]] : List (List Json)).map
      fun all => json% { "of": [[10, 20], [30, 30]], "without": [[15, 16]], "all": $(all) }
    answer := fun case => do
      let ok := allowed (← ranges case "of") (← ranges case "without")
      let all ← (← field (List Json) case "all").mapM fun one => match fromJson? (α := Nat) one with
        | .ok x => .ok (Happens.found x)
        | .error _ => return Happens.idle (← fromJson? (α := List Nat) one).sum
      let line := Line.run ok all
      -- A batch is told in order, since the code tells it as ranges.
      let begun := line.begun.map (·.mergeSort)
      return json% { "begun": $(begun), "waiting": $(line.waiting.length),
        "known": $(line.known.length) } },
  -- The rates of the open jobs after each thing that happens. Every step begins without work.
  { name := "lent"
    cases :=
      let all (steps : List (String × Nat)) : List Json := steps.map fun (what, n) => json% [$(what), $(n)]
      ([(100, 2, [("start", 0), ("work", 0), ("start", 0), ("work", 1), ("start", 1), ("end", 0), ("start", 1),
            ("start", 0), ("start", 0), ("rest", 1), ("end", 1), ("start", 1), ("end", 0), ("start", 0)]),
        (100, 2, [("work", 0), ("work", 1), ("start", 0), ("start", 1), ("rest", 0), ("end", 0), ("end", 1), ("start", 1)]),
        (100, 3, [("work", 0), ("start", 0), ("work", 1), ("work", 2), ("start", 2), ("end", 0), ("start", 2),
            ("start", 1), ("start", 0), ("end", 1), ("start", 1), ("start", 0)]),
        (100, 3, [("work", 1), ("work", 0), ("start", 0), ("work", 2), ("start", 2), ("start", 1), ("end", 0),
            ("start", 1), ("start", 9), ("end", 9), ("start", 0)]),
        (3, 2, [("work", 0), ("work", 1), ("start", 1), ("start", 0), ("end", 1), ("start", 1)]),
        (1, 2, [("work", 0), ("start", 0)])] : List (Nat × Nat × List (String × Nat))).map
        fun (rate, steps, happens) =>
          -- A step that is not there is none of the code's.
          let here := happens.filter (·.2 < steps)
          json% { "rate": $(rate), "steps": $(steps), "all": $(all here) }
    answer := fun case => do
      let (rate, steps) := (← field Nat case "rate", ← field Nat case "steps")
      let all ← (← field (List Json) case "all").mapM fun one => do
        let (what, n) ← fromJson? (α := String × Nat) one
        match what with
        | "work" => return Turns.work n true
        | "rest" => return Turns.work n false
        | "start" => return Turns.starts n
        | _ => return Turns.ends n
      let after := (List.range all.length).map fun n => turns rate steps (all.take (n + 1))
      unless after.all (inUse · ≤ rate) do throw "more than the rate"
      return toJson (after.map fun steps => steps.map (·.rate)) },
  -- The jobs of a first step that gets these rates one after another.
  { name := "slices"
    cases := ([([(10, 20), (30, 30)], [(15, 16)], 2, [1, 1]), ([(0, 255)], [(9, 9)], 2, [4, 2, 2, 4]),
        ([(0, 255)], [(9, 9)], 2, [100, 100]), ([(0, 99)], [], 1000, [50, 100, 1]),
        ([(5, 9), (20, 29)], [(0, 7), (22, 22)], 60, [3, 1, 0, 2, 1]), ([(1, 3)], [(0, 9)], 1, [1]),
        ([(0, 239)], [], 1, [2, 2]), ([(0, 238)], [], 1, [2]),
        -- More ranges than one program takes.
        ([(0, 599)], (List.range 300).map fun n => (2 * n + 1, 2 * n + 1), 1, [100, 100])] :
        List (Ranges × Ranges × Nat × List Nat)).map fun (of, without, ports, rates) =>
      json% { "of": $(pairs of), "without": $(pairs without), "ports": $(ports), "rates": $(rates) }
    answer := fun case => do
      let rs := without (← ranges case "of") (← ranges case "without")
      let (jobs, left) := slices (← field Nat case "ports") (← field (List Nat) case "rates") rs
      let jobs := Json.arr (jobs.map pairs).toArray
      return json% { "jobs": $(jobs), "waiting": $((addresses left).length) } },
  { name := "sealed"
    cases :=
      let edits := ["none", "change", "number", "prev", "twice", "remove", "repeat", "insert", "begin", "swap", "cut", "rewrite"]
      -- The lines of the log, those from before the chain, the places of the edits and of the noted line.
      ([(0, 4), (2, 3)] : List (Nat × Nat)).flatMap fun (old, count) =>
        edits.flatMap fun edit => (List.range (if edit = "none" then 1 else 4)).flatMap fun at_ =>
          ([0, 2, 3] : List Nat).map fun noted =>
            json% { "old": $(old), "count": $(count), "edit": $(edit), "at": $(at_), "noted": $(noted) }
    answer := fun case => do
      let log := written (← field Nat case "old") (← field Nat case "count")
      let some noted := log[← field Nat case "noted"]? | throw "no such line"
      let log ← edited log (← field Nat case "at") (← field String case "edit")
      let sound := Log.whole Log.ideal log.reverse
      let chained := if sound then (Log.chain log.reverse).length else 0
      let held := Log.held Log.ideal (Log.ideal noted) log
      return json% { "breaks": $(Log.breaks Log.ideal none 1 log), "whole": $(sound),
        "chained": $(chained), "line": $(held.map (·.1 + 1)), "from": $(held.map (·.2 + 1)) } }]

/-- What a definition is made of, through the library and this file, and no further. -/
partial def reach (env : Environment) (seen : NameSet) (name : Name) : NameSet :=
  if seen.contains name || !(ours env name || (env.getModuleIdxFor? name).isNone) then seen
  else match env.find? name with
    | some info => info.getUsedConstantsAsSet.toList.foldl (reach env) (seen.insert name)
    | none => seen

/-- Whether Lean made it for a structure or for `deriving`, or it is an instance. -/
def made (env : Environment) (name : Name) : Bool :=
  isAuxRecursor env name || (name matches .str _ "noConfusion") || env.isProjectionFn name
    || Meta.isInstanceCore env name || Meta.isInstanceCore env name.getPrefix

/-- Whether it is what a structure puts where nobody names a value. Lean writes it, and we chose it. -/
def isDefault : Name → Bool
  | .str _ last => last == "_default" || last == "_inherited_default"
  | _ => false

/-- The definitions, structures and relations of the library that no question reaches. -/
def unasked : CoreM (List String) := do
  let env ← getEnv
  let asked := reach env {} ``questions
  let mut out := []
  for (name, info) in env.constants.map₁.toList do
    let stated := match info with
      | .defnInfo _ | .opaqueInfo _ => !made env name
      | .inductInfo _ => true
      | _ => false
    let written := (stated && (← findDeclarationRanges? name).isSome) || isDefault name
    if ours env name && written && !asked.contains name then
      out := name.toString :: out
  return out.mergeSort (· ≤ ·)

/-- What a theorem states, on one line. -/
def statement (name : Name) : CoreM String := do
  let said ← (PrettyPrinter.ppSignature name).run'
  let words := said.fmt.pretty (width := 1000000) |>.splitToList Char.isWhitespace
  return " ".intercalate (words.filter (· ≠ ""))

/-- The answers of one question, a case to a line. -/
def answers (q : Question) : Except String String := do
  let told ← q.cases.mapM fun case => return (case, ← q.answer case)
  if (told.map (·.2.compress)).eraseDups.length < 2 then
    throw s!"{q.name}: every case has the same answer"
  let lines := told.map fun (case, out) => "    " ++ (json% { "in": $(case), "out": $(out) }).compress
  return s!"  {(toJson q.name).compress}: [\n{",\n".intercalate lines}\n  ]"

#eval show CoreM Unit from do
  let mut bad := []
  for (name, axs) in ← theorems do
    IO.println s!"{name}: {if axs.isEmpty then "none" else ", ".intercalate (axs.map (·.toString))}"
    IO.println s!"    {← statement name}"
    unless axs.all [``propext, ``Classical.choice, ``Quot.sound].contains do
      bad := name :: bad
  unless bad.isEmpty do throwError "not proven from Lean's own axioms: {bad}"
  let about := "Written by scripts/lean.sh --write: what the models of lean/Weapon answer to the \
    questions of lean/Check.lean. Rust tests put the same cases to the code."
  let head := [s!"  \"about\": {(toJson about).compress}", s!"  \"unasked\": {(toJson (← unasked)).compress}"]
  match questions.mapM answers with
  | .error why => throwError why
  | .ok all =>
    let some path ← IO.getEnv "WEAPON_CASES" | throwError "WEAPON_CASES names the file to write"
    IO.FS.writeFile path s!"\{\n{",\n".intercalate (head ++ all)}\n}\n"
