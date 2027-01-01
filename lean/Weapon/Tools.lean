/-
  What a tool of a joined server may do, and which modes an operation needs.

  `effect_of`, `runs` and `asks` in `crates/weapon-core/src/remote.rs` judge a tool by the two hints its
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

/-- So the ordinary path never calls it, unless it may be asked as a lookup, see `asks`. -/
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

/-- Whether a tool that reaches outside may be asked as a lookup: the operator `named` it, its server
says that it only reads and not that it destroys, and the operator calls it nothing worse. -/
def asks (readOnly destroys : Option Bool) (operator : Option Effect) (named : Bool) : Bool :=
  named && readOnly == some true && destroys != some true && operator.getD .read == .read

/-- A lookup that nobody named is never asked. -/
theorem unnamed_never_asks (r d : Option Bool) (o : Option Effect) : asks r d o false = false := by
  simp [asks]

/-- Naming a tool does not open one that says it writes, or says nothing. -/
theorem writer_never_asks (r d : Option Bool) (o : Option Effect) (named : Bool)
    (h : r ≠ some true) : asks r d o named = false := by
  simp [asks, h]

/-- Nor one that says it destroys. -/
theorem destroyer_never_asks (r : Option Bool) (o : Option Effect) (named : Bool) :
    asks r (some true) o named = false := by
  simp [asks]

/-- A tool that starts scans is raised to `emit` on every server, so naming it opens nothing. -/
theorem raised_never_asks (r d : Option Bool) (named : Bool) : asks r d (some .emit) named = false := by
  simp [asks]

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
