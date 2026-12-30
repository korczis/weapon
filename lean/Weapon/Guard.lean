/-
  The reaction guard, modelled after `crates/weapon-core/src/guard.rs`.

  Reactions can cause events that cause reactions. Two facts keep that finite:
  a chain of admitted events is no longer than the depth bound allows, and a
  handler never fires more often within its window than its limit, at the times
  the guard is told. The reactor tells it the time of each firing, not of the event.
  Keys, which only refuse more, are not modelled.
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

/-! ## The bound in time

  `step_bounded` speaks of the memory alone, and a guard that forgot everything would keep it. So the
  firings themselves are written down as well, in `log`, which nothing is ever taken from. The
  clock only has to go forward. -/

/-- What `step` remembers, and every firing there ever was. -/
def stepLog (g : Guard) (depth now : Nat) (state : List Nat × List Nat) : List Nat × List Nat :=
  if admits g depth now state.1 then (step g depth now state.1, state.2 ++ [now]) else state

/-- The states that events at times which never go back can reach. The last one is `last`. -/
inductive Reached (g : Guard) : Nat → List Nat × List Nat → Prop where
  | start : Reached g 0 ([], [])
  | event {last depth now : Nat} {state : List Nat × List Nat} :
      Reached g last state → last ≤ now → Reached g now (stepLog g depth now state)

/-- What was dropped at one time has left the window at every later one. -/
theorem kept_kept (g : Guard) {now later : Nat} (h : now ≤ later) (recent : List Nat) :
    kept g later (kept g now recent) = kept g later recent := by
  unfold kept
  rw [List.filter_filter]
  apply List.filter_congr
  intro t _
  by_cases a : later < t + g.window
  · have b : now < t + g.window := by omega
    simp [a, b]
  · simp [a]

/-- No firing that is still inside the window is forgotten. -/
theorem nothing_forgotten (g : Guard) {last : Nat} {state : List Nat × List Nat}
    (h : Reached g last state) {now : Nat} (later : last ≤ now) :
    kept g now state.1 = kept g now state.2 := by
  induction h generalizing now with
  | start => rfl
  | @event last depth at_ state _ forward ih =>
    have before := ih (Nat.le_trans forward later)
    unfold stepLog
    split
    · rename_i ok
      simp only [step, ite_eq_left ok]
      have dropped := kept_kept g later state.1
      unfold kept at before dropped ⊢
      rw [List.filter_append, List.filter_append, dropped, before]
    · exact before

/-- Whatever the events were, the memory is within the limit. -/
theorem reached_bounded (g : Guard) {last : Nat} {state : List Nat × List Nat}
    (h : Reached g last state) : state.1.length ≤ g.limit := by
  induction h with
  | start => exact Nat.zero_le _
  | @event _ depth now state _ _ ih =>
    unfold stepLog
    split
    · exact step_bounded g depth now state.1 ih
    · exact ih

/-- The rate bound: no window, wherever it ends, holds more firings than the limit. -/
theorem firings_bounded (g : Guard) {last : Nat} {state : List Nat × List Nat}
    (h : Reached g last state) {now : Nat} (later : last ≤ now) :
    (kept g now state.2).length ≤ g.limit := by
  rw [← nothing_forgotten g h later]
  exact Nat.le_trans (List.length_filter_le _ _) (reached_bounded g h)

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
