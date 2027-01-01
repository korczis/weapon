/-
  When a program of the arsenal starts, modelled after `judge` in `crates/weapon-arsenal/src/gate.rs`.

  A passive program asks registries and archives, an active one sends packets to its target. Which of the two
  a program is stands in `catalog.rs` and is taken as given: that whois sends its target nothing is a fact
  about whois. `granted` says that the engagement permits the run and covers its plan; that judgement is
  modelled in `Egress.lean`. Whether the program is installed is left out.
-/
import Weapon.Basic

namespace Weapon.Arsenal

inductive Mode where
  | passive
  | active
deriving Repr, DecidableEq

/-- One run as it is asked for, and what the configuration says of it. -/
structure Run where
  mode : Mode
  /-- Whether ports, a rate and a time came with it. -/
  limits : Bool
  granted : Bool
  modes : Modes
  elevated : Bool

def starts (r : Run) : Bool := r.modes.orchestrate && match r.mode with
  | .passive => !r.limits
  | .active => r.elevated && r.limits && r.granted

/-- What `lookup` hands over, since its caller has no place to write limits. -/
def lookedUp (r : Run) : Run := { r with limits := false }

/-- The gate alone stops a lookup that would send to its target, in every mode and with every engagement. So
the refusal that `lookup` gives before it is a second one. -/
theorem a_lookup_sends_nothing (r : Run) (h : starts (lookedUp r) = true) : r.mode = .passive := by
  cases mode : r.mode with
  | passive => rfl
  | active => simp [starts, lookedUp, mode] at h

/-- Elevated mode and an engagement open nothing to a lookup that was closed without them. -/
theorem nothing_more_opens_a_lookup (r : Run) (granted elevated : Bool) :
    starts (lookedUp { r with granted, elevated }) = starts (lookedUp r) := by
  cases mode : r.mode <;> simp [starts, lookedUp, mode]

end Weapon.Arsenal
