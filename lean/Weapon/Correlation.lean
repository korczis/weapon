/-
  Cross-layer correlation scoring, modelled after `score` in
  `crates/weapon-core/src/correlation.rs` (ADR 0001 §3).

  A lone vendor + time-window coincidence is cheap, so the scoring is
  disciplined: a base weight (at most the cap) less a temporal penalty that
  grows with the gap. We model the integer score exactly — Nat subtraction
  saturates at zero, like Rust's `saturating_sub` — and prove the two claims
  the ADR makes:

   * **the cap binds**: no vendor+time score ever exceeds the cap, whatever the
     gap, window or model match (weak evidence stays weak); and
   * **time proximity only lowers**: a wider temporal gap never raises the score.

  Lean proves the arithmetic. That a join emits nothing is a type-level fact of
  the Rust crate (a `Correlation` is not an `EgressPermit`), tested there.
-/

namespace Weapon.Correlation

/-- The confidence cap for a single vendor + time-window coincidence (percent). -/
def cap : Nat := 25

/-- The base weight before the temporal penalty: the full cap with a model
    match, half of it without. Always ≤ `cap`. -/
def base (modelMatch : Bool) : Nat := if modelMatch then cap else cap / 2

theorem base_le_cap (modelMatch : Bool) : base modelMatch ≤ cap := by
  cases modelMatch <;> decide

/-- The temporal penalty: grows with the gap, scaled by the window. `max window 1`
    mirrors the Rust `window_s.max(1)` guard against division by zero. -/
def penalty (gap b window : Nat) : Nat := gap * b / max window 1

/-- The score: the base less the penalty, saturating at zero (Nat `-`). -/
def score (gap b window : Nat) : Nat := b - penalty gap b window

/-- The cap binds for any base that is itself within the cap. -/
theorem score_le_cap (gap b window : Nat) (hb : b ≤ cap) :
    score gap b window ≤ cap := by
  unfold score
  exact Nat.le_trans (Nat.sub_le b (penalty gap b window)) hb

/-- The cap binds at the real base: whatever the gap, window and model match,
    a vendor+time score is at most the cap. -/
theorem score_capped (gap window : Nat) (modelMatch : Bool) :
    score gap (base modelMatch) window ≤ cap :=
  score_le_cap gap (base modelMatch) window (base_le_cap modelMatch)

/-- The penalty is monotone in the temporal gap. -/
theorem penalty_mono {g₁ g₂ : Nat} (b window : Nat) (h : g₁ ≤ g₂) :
    penalty g₁ b window ≤ penalty g₂ b window := by
  unfold penalty
  exact Nat.div_le_div_right (Nat.mul_le_mul h (Nat.le_refl b))

/-- Time proximity only lowers: a wider gap never raises the score. -/
theorem score_antitone_in_gap {g₁ g₂ : Nat} (b window : Nat) (h : g₁ ≤ g₂) :
    score g₂ b window ≤ score g₁ b window := by
  unfold score
  have hp := penalty_mono b window h
  omega

end Weapon.Correlation
