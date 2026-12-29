/-
  The difference of two scans, modelled after `changes` in
  `crates/weapon-core/src/findings.rs`. A scan is the set of ports it saw open,
  here a predicate.

  Proved: what opened and what closed never overlap, and together they turn the
  first scan into the second, so nothing is lost and nothing is made up. That a
  port really changed is not proved: a lost packet looks like a closed port.
-/

namespace Weapon.Findings

variable {Port : Type}

/-- Open in the second scan and not in the first. -/
def opened (before after : Port → Prop) (p : Port) : Prop := after p ∧ ¬ before p

/-- Open in the first scan and not in the second. -/
def closed (before after : Port → Prop) (p : Port) : Prop := before p ∧ ¬ after p

/-- No port both opened and closed. -/
theorem disjoint (before after : Port → Prop) (p : Port) :
    ¬ (opened before after p ∧ closed before after p) :=
  fun ⟨o, c⟩ => o.2 c.1

/-- The first scan, without what closed and with what opened, is the second. -/
theorem rebuilds (before after : Port → Prop) (p : Port) :
    after p ↔ (before p ∧ ¬ closed before after p) ∨ opened before after p := by
  unfold opened closed
  by_cases b : before p <;> by_cases a : after p <;> simp [a, b]

end Weapon.Findings
