import Weapon.Guard

/-
  The limit of wrong exec tokens, modelled after `Tries` in `crates/weapon-core/src/secret.rs`.

  One caller is modelled: each has a memory of their own. The guard of the reactions counts here as well,
  and what it counts are the wrong tokens alone. The clock only has to go forward.
-/

namespace Weapon.Tries

/-- What a caller hears: whether the token was right, or nothing while they have to wait. -/
def answer (g : Guard) (now : Nat) (right : Bool) (recent : List Nat) : Option Bool :=
  if admits g 0 now recent then some right else none

/-- The memory, and every wrong token that was ever answered, after one more was shown. -/
def after (g : Guard) (now : Nat) (right : Bool) (state : List Nat × List Nat) :
    List Nat × List Nat :=
  if right then state else stepLog g 0 now state

/-- How long the caller has to wait for the next answer. -/
def wait (g : Guard) (now : Nat) (recent : List Nat) : Nat :=
  ((kept g now recent).headD now) + g.window - now

/-- The states that tokens shown at times which never go back can reach. -/
inductive Shown (g : Guard) : Nat → List Nat × List Nat → Prop where
  | start : Shown g 0 ([], [])
  | token {last now : Nat} {state : List Nat × List Nat} (right : Bool) :
      Shown g last state → last ≤ now → Shown g now (after g now right state)

/-- A right token leaves no trace, so what is reached was reached by the wrong ones alone. -/
theorem shown_reached (g : Guard) {last : Nat} {state : List Nat × List Nat}
    (h : Shown g last state) : ∃ before, before ≤ last ∧ Reached g before state := by
  induction h with
  | start => exact ⟨0, Nat.le_refl _, .start⟩
  | @token last now state right _ forward ih =>
    obtain ⟨before, le, reached⟩ := ih
    cases right with
    | true => exact ⟨before, Nat.le_trans le forward, reached⟩
    | false => exact ⟨now, Nat.le_refl _, .event reached (Nat.le_trans le forward)⟩

/-- No window, wherever it ends, holds more answers to a wrong token than the limit. -/
theorem wrong_bounded (g : Guard) {last : Nat} {state : List Nat × List Nat}
    (h : Shown g last state) {now : Nat} (later : last ≤ now) :
    (kept g now state.2).length ≤ g.limit := by
  obtain ⟨_, le, reached⟩ := shown_reached g h
  exact firings_bounded g reached (Nat.le_trans le later)

/-- While a caller has to wait, a right token and a wrong one are told the same. -/
theorem waiting_tells_nothing (g : Guard) (now : Nat) (recent : List Nat)
    (h : ¬admits g 0 now recent) : answer g now true recent = answer g now false recent := by
  simp [answer, h]

/-- What is shown while a caller has to wait changes nothing, so it makes no wait longer. -/
theorem waiting_is_not_counted (g : Guard) (now : Nat) (right : Bool) (state : List Nat × List Nat)
    (h : ¬admits g 0 now state.1) : after g now right state = state := by
  cases right <;> simp [after, stepLog, h]

/-- The wait ends by itself: once one of the wrong tokens has left the window, the next is answered. -/
theorem wait_ends (g : Guard) {now t : Nat} {recent : List Nat} (most : recent.length ≤ g.limit)
    (one : t ∈ recent) (past : t + g.window ≤ now) : admits g 0 now recent := by
  refine ⟨Nat.zero_le _, Nat.lt_of_lt_of_le ?_ most⟩
  exact List.length_filter_lt_length_iff_exists.mpr ⟨t, one, by simp; omega⟩

end Weapon.Tries
