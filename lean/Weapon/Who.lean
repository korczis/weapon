/-
  Who is in force, modelled after `in_force_at` in `crates/weapon-core/src/config.rs`.

  Every operation asks this before its modes, and a session asks it again before each thing that runs. The
  model takes the one who asks as known: whose token was shown is not modelled, and neither is the
  clock. A principal is somebody of the configuration, with the time when their right ends.
-/
import Weapon.Evidence

namespace Weapon.Who

structure Principal where
  id : Nat
  /-- When the right ends. Without it, it lasts as long as the entry. -/
  ends : Option Nat
deriving Repr, DecidableEq

/-- One who asks. `actsFor` is the person of an agent. -/
structure Asks where
  id : Nat
  actsFor : Option Nat
deriving Repr, DecidableEq

/-- Whether the right of a principal is one that this caller stands on: their own, or their person's. -/
def standsOn (who : Asks) (p : Principal) : Bool := p.id == who.id || who.actsFor == some p.id

def ended (p : Principal) (now : Nat) : Bool := match p.ends with
  | some last => decide (last ≤ now)
  | none => false

/-- Whether nobody this caller stands on has lost the right. One without a name stands on nobody. -/
def inForce (all : List Principal) (now : Nat) : Option Asks → Bool
  | none => true
  | some who => all.all fun p => !(standsOn who p && ended p now)

/-- The right of an agent ends with that of its person, whatever its own entry says. -/
theorem an_agent_ends_with_its_person (all : List Principal) (now last : Nat) (agent : Asks)
    (p : Principal) (here : p ∈ all) (acts : agent.actsFor = some p.id) (ends : p.ends = some last)
    (over : last ≤ now) : inForce all now (some agent) = false := by
  rw [inForce, List.all_eq_false]
  exact ⟨p, here, by simp [standsOn, ended, acts, ends, over]⟩

/-- What ended does not come back: no later time opens it. -/
theorem an_end_is_final (all : List Principal) (now later : Nat) (who : Option Asks) (h : now ≤ later)
    (over : inForce all now who = false) : inForce all later who = false := by
  cases who with
  | none => simp [inForce] at over
  | some who =>
    rw [inForce, List.all_eq_false] at over ⊢
    obtain ⟨p, here, lost⟩ := over
    refine ⟨p, here, ?_⟩
    simp only [Bool.not_eq_true', Bool.not_eq_false, Bool.and_eq_true] at lost ⊢
    refine ⟨lost.1, ?_⟩
    have was := lost.2
    unfold ended at was ⊢
    split at was
    · simp only [decide_eq_true_eq] at was ⊢
      omega
    · contradiction

/-- Nobody is refused for the end of somebody else's right. -/
theorem only_their_own_end_refuses (all : List Principal) (now : Nat) (who : Asks)
    (over : inForce all now (some who) = false) :
    ∃ p ∈ all, (p.id = who.id ∨ who.actsFor = some p.id) ∧ ∃ last, p.ends = some last ∧ last ≤ now := by
  rw [inForce, List.all_eq_false] at over
  obtain ⟨p, here, lost⟩ := over
  simp only [Bool.not_eq_true', Bool.not_eq_false, Bool.and_eq_true] at lost
  refine ⟨p, here, by simpa [standsOn] using lost.1, ?_⟩
  have was := lost.2
  unfold ended at was
  split at was
  · rename_i last ends
    exact ⟨last, ends, by simpa using was⟩
  · contradiction

end Weapon.Who
