/-
  What a tool of a joined server may do, and which modes an operation needs.

  `effect_of` and `runs` in `crates/weapon-core/src/remote.rs` judge a tool by the two hints its
  server publishes and by the operator's word. `Needs` in `crates/weapon-core/src/operations.rs` says
  which modes stand before an operation. The theorems say what no hint, no word and no mode can open.
-/
import Weapon.Basic

namespace Weapon.Tools

/-- What a call does, from the least to the most. -/
inductive Effect where
  | read
  | change
  | emit
deriving Repr, DecidableEq

def Effect.rank : Effect → Nat
  | .read => 0
  | .change => 1
  | .emit => 2

/-- What the server says: `readOnlyHint` and `openWorldHint`, each of them possibly absent. -/
def said : Option Bool → Option Bool → Option Effect
  | _, some true => some .emit
  | some true, _ => some .read
  | _, some false => some .change
  | none, none => none
  | some false, none => some .emit

/-- The operator's word fills a silence and otherwise only raises the effect. -/
def effectOf (readOnly openWorld : Option Bool) (operator : Option Effect) : Effect :=
  match said readOnly openWorld, operator with
  | some s, some o => if s.rank ≤ o.rank then o else s
  | some s, none => s
  | none, some o => o
  | none, none => .emit

/-- Whether the ordinary path may call a tool; `allowed` says that the operator listed it. -/
def runs (effect : Effect) (allowed : Bool) : Bool :=
  effect == .read || (effect == .change && allowed)

/-- A tool that says it reaches outside its server emits, whatever else is said of it. -/
theorem open_world_emits (r : Option Bool) (o : Option Effect) :
    effectOf r (some true) o = .emit := by
  rcases o with _ | (_ | _ | _) <;> simp [effectOf, said, Effect.rank]

/-- So the ordinary path never calls it. -/
theorem open_world_never_runs (r : Option Bool) (o : Option Effect) (allowed : Bool) :
    runs (effectOf r (some true) o) allowed = false := by
  rw [open_world_emits]; rfl

/-- The operator never lowers what the server said. -/
theorem operator_never_lowers (r w : Option Bool) (o : Option Effect) (s : Effect)
    (h : said r w = some s) : s.rank ≤ (effectOf r w o).rank := by
  unfold effectOf
  rw [h]
  cases o with
  | none => exact Nat.le_refl _
  | some o =>
    simp only
    split
    · assumption
    · exact Nat.le_refl _

/-- A tool of which nobody says anything counts as one that emits. -/
theorem silence_emits : effectOf none none none = .emit := rfl

/-- What an operation needs: its answer shows a neighbour or the engagement, or it does not. -/
inductive Needs where
  | orchestrate
  | introspect
deriving Repr, DecidableEq

/-- Whether the modes let an operation begin. -/
def met (needs : Needs) (m : Modes) : Bool :=
  match needs with
  | .orchestrate => m.orchestrate
  | .introspect => m.introspect && m.orchestrate

/-- With orchestrate mode off no operation begins, so no neighbour is asked anything. -/
theorem nothing_without_orchestrate (n : Needs) (m : Modes) (h : m.orchestrate = false) :
    met n m = false := by
  cases n <;> simp [met, h]

/-- What shows a neighbour or the engagement never begins with introspect mode off. -/
theorem nothing_shown_without_introspect (m : Modes) (h : m.introspect = false) :
    met .introspect m = false := by
  simp [met, h]

end Weapon.Tools
