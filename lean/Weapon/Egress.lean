/-
  The egress scope gate, modelled after `authorize` in
  `crates/weapon-core/src/egress.rs` (ADR 0001 §4).

  A request is permitted only when the token has not expired, the nonce binds
  it to this request, it names a target, its rate and deadline are within
  budget, and every requested range lies inside a granted range. The decision
  is decidable, hence total. We prove the positive direction (a contained,
  in-budget, unexpired, nonce-matching request is permitted) and that each way
  a request can be out of bounds is refused — the Rust `Denied` cases.

  Lean proves the *predicate*. That the I/O layer actually calls it is the job
  of the type-level chokepoint and its negative tests in the Rust crate.
-/

namespace Weapon

/-- A closed, inclusive range as `(start, end)`. -/
abbrev Range := Nat × Nat

/-- `r` lies entirely within `g`. -/
def within (r g : Range) : Prop := g.1 ≤ r.1 ∧ r.2 ≤ g.2

instance (r g : Range) : Decidable (within r g) := by
  unfold within; infer_instance

structure Token where
  ranges : List Range
  ratePps : Nat
  deadline : Nat
  expiresAt : Nat
  nonce : Nat

structure Request where
  ranges : List Range
  ratePps : Nat
  deadline : Nat
  nonce : Nat

/-- The gate, exactly as `egress::authorize`. -/
def permits (t : Token) (r : Request) (now : Nat) : Prop :=
  now < t.expiresAt ∧
  r.nonce = t.nonce ∧
  r.ranges ≠ [] ∧
  r.ratePps ≤ t.ratePps ∧
  r.deadline ≤ t.deadline ∧
  (∀ rng ∈ r.ranges, ∃ g ∈ t.ranges, within rng g)

/-- The decision is decidable, so `authorize` is total: every input decides. -/
instance (t : Token) (r : Request) (now : Nat) : Decidable (permits t r now) := by
  unfold permits; infer_instance

/-- Positive direction (ADR: `request ⊆ token ⇒ permit`): a contained,
    in-budget, unexpired, nonce-matching request with a target is granted. -/
theorem contained_in_budget_permits
    (t : Token) (r : Request) (now : Nat)
    (hexp : now < t.expiresAt)
    (hnonce : r.nonce = t.nonce)
    (htarget : r.ranges ≠ [])
    (hrate : r.ratePps ≤ t.ratePps)
    (hdl : r.deadline ≤ t.deadline)
    (hcontained : ∀ rng ∈ r.ranges, ∃ g ∈ t.ranges, within rng g) :
    permits t r now :=
  ⟨hexp, hnonce, htarget, hrate, hdl, hcontained⟩

/-- An expired token refuses, whatever else holds (`Denied::Expired`). -/
theorem expired_refused (t : Token) (r : Request) (now : Nat)
    (h : t.expiresAt ≤ now) : ¬ permits t r now := by
  intro hp; have := hp.1; omega

/-- A request whose nonce is not the token's refuses (`Denied::NonceMismatch`). -/
theorem nonce_mismatch_refused (t : Token) (r : Request) (now : Nat)
    (h : r.nonce ≠ t.nonce) : ¬ permits t r now := by
  intro hp; exact h hp.2.1

/-- A request with no target refuses (`Denied::NoTargets`). -/
theorem no_targets_refused (t : Token) (r : Request) (now : Nat)
    (h : r.ranges = []) : ¬ permits t r now := by
  intro hp; exact hp.2.2.1 h

/-- Over the rate ceiling refuses (`Denied::RateExceeded`). -/
theorem rate_exceeded_refused (t : Token) (r : Request) (now : Nat)
    (h : t.ratePps < r.ratePps) : ¬ permits t r now := by
  intro hp; have := hp.2.2.2.1; omega

/-- Over the deadline ceiling refuses (`Denied::DeadlineExceeded`). -/
theorem deadline_exceeded_refused (t : Token) (r : Request) (now : Nat)
    (h : t.deadline < r.deadline) : ¬ permits t r now := by
  intro hp; have := hp.2.2.2.2.1; omega

/-- A requested range outside every grant refuses (`Denied::OutOfScope`). This
    is the containment half of the gate, the one the confused-deputy closure
    relies on: it is checked on the resolved request. -/
theorem out_of_scope_refused (t : Token) (r : Request) (now : Nat)
    (rng : Range) (hmem : rng ∈ r.ranges)
    (hout : ∀ g ∈ t.ranges, ¬ within rng g) : ¬ permits t r now := by
  intro hp
  obtain ⟨g, hg, hin⟩ := hp.2.2.2.2.2 rng hmem
  exact hout g hg hin

/-! ## The scanner's plan (`Permit::covers`)

  After the decision the scanner says what it understood. weapon goes on only when every planned
  range lies in a permitted one and meets no excluded one, and there is one. The code joins ranges that
  touch before it compares; the model takes them joined. The ports, the rate and `offline` are held by
  tests alone. -/

/-- Two closed ranges share an address. -/
def meets (a b : Range) : Prop := a.1 ≤ b.2 ∧ b.1 ≤ a.2

/-- An address lies in a range. -/
def holds (r : Range) (x : Nat) : Prop := r.1 ≤ x ∧ x ≤ r.2

/-- The comparison of a plan, ranges only. -/
def covers (scope excluded planned : List Range) : Prop :=
  planned ≠ [] ∧
  (∀ p ∈ planned, ∃ g ∈ scope, within p g) ∧ (∀ p ∈ planned, ∀ e ∈ excluded, ¬ meets p e)

/-- An address the scanner plans was permitted. -/
theorem planned_address_permitted (scope excluded planned : List Range)
    (h : covers scope excluded planned) (p : Range) (hp : p ∈ planned) (x : Nat)
    (hx : holds p x) : ∃ g ∈ scope, holds g x := by
  obtain ⟨g, hg, hin⟩ := h.2.1 p hp
  exact ⟨g, hg, Nat.le_trans hin.1 hx.1, Nat.le_trans hx.2 hin.2⟩

/-- An excluded address is never planned. -/
theorem excluded_address_unplanned (scope excluded planned : List Range)
    (h : covers scope excluded planned) (e : Range) (he : e ∈ excluded) (x : Nat)
    (hx : holds e x) : ∀ p ∈ planned, ¬ holds p x := by
  intro p hp hpx
  exact h.2.2 p hp e he ⟨Nat.le_trans hpx.1 hx.2, Nat.le_trans hx.1 hpx.2⟩

/-- Permission is transitive: a plan inside the request, and the request inside the engagement,
    puts every planned address inside the engagement. -/
theorem plan_stays_in_engagement (t : Token) (r : Request) (now : Nat)
    (excluded planned : List Range) (hp : permits t r now)
    (hc : covers r.ranges excluded planned) (p : Range) (hm : p ∈ planned) (x : Nat)
    (hx : holds p x) : ∃ g ∈ t.ranges, holds g x := by
  obtain ⟨a, ha, hax⟩ := planned_address_permitted r.ranges excluded planned hc p hm x hx
  obtain ⟨g, hg, hin⟩ := hp.2.2.2.2.2 a ha
  exact ⟨g, hg, Nat.le_trans hin.1 hax.1, Nat.le_trans hax.2 hin.2⟩

end Weapon
