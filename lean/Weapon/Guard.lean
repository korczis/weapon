/-
  The reaction guard, modelled after `crates/weapon-core/src/guard.rs`.

  Reactions can cause events that cause reactions. Two facts keep that finite:
  a chain of admitted events is no longer than the depth bound allows, and a
  handler never has more firings in its window than its limit.
-/

namespace Weapon

structure Guard where
  maxDepth : Nat
  limit : Nat
  window : Nat

/-- The firings still inside the window. -/
def kept (g : Guard) (now : Nat) (recent : List Nat) : List Nat :=
  recent.filter (fun t => decide (now < t + g.window))

/-- Whether an event of this depth runs. -/
def admits (g : Guard) (depth now : Nat) (recent : List Nat) : Prop :=
  depth ≤ g.maxDepth ∧ (kept g now recent).length < g.limit

instance (g : Guard) (d n : Nat) (r : List Nat) : Decidable (admits g d n r) :=
  inferInstanceAs (Decidable (_ ∧ _))

/-- The handler's memory after an event. -/
def step (g : Guard) (depth now : Nat) (recent : List Nat) : List Nat :=
  if admits g depth now recent then kept g now recent ++ [now] else recent

/-- The rate bound is an invariant: no event takes the memory over the limit. -/
theorem step_bounded (g : Guard) (depth now : Nat) (recent : List Nat)
    (h : recent.length ≤ g.limit) : (step g depth now recent).length ≤ g.limit := by
  unfold step
  split
  · rename_i ok
    have := ok.2
    simp only [List.length_append, List.length_singleton]
    omega
  · exact h

/-- A chain of admitted events: each is caused by the one before, one deeper. -/
inductive Chain (g : Guard) : Nat → Nat → Prop where
  | first : Chain g 0 1
  | next {depth length : Nat} :
      Chain g depth length → depth + 1 ≤ g.maxDepth → Chain g (depth + 1) (length + 1)

/-- Every chain ends: it holds at most `maxDepth + 1` events. -/
theorem chain_bounded (g : Guard) {depth length : Nat} (h : Chain g depth length) :
    length ≤ g.maxDepth + 1 := by
  have both : length = depth + 1 ∧ depth ≤ g.maxDepth := by
    induction h with
    | first => exact ⟨rfl, Nat.zero_le _⟩
    | next _ bound ih => exact ⟨by omega, bound⟩
  omega

end Weapon
