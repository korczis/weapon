/-
  When a program of the arsenal starts, modelled after `judge` in `crates/weapon-arsenal/src/gate.rs`.

  A passive program asks registries and archives, an active one sends packets to its target, and a local one
  has no target and works on values that only the command line gives. Which of the three a program is stands in `catalog.rs` and is taken as given: that whois sends its target nothing is a fact
  about whois. `granted` says that the engagement permits the run and covers its plan; that judgement is
  modelled in `Egress.lean`. Whether the program is installed is left out.
-/
import Weapon.Basic

namespace Weapon.Arsenal

inductive Mode where
  | passive
  | active
  /-- A local one: what it works on comes from the hand at the command line. -/
  | byHand
deriving Repr, DecidableEq

/-- One run as it is asked for, and what the configuration says of it. -/
structure Run where
  mode : Mode
  /-- Whether ports, a rate and a time came with it. -/
  limits : Bool
  /-- Whether values for a local program came with it. Only the command `arsenal local` has a place for them. -/
  given : Bool
  granted : Bool
  modes : Modes
  elevated : Bool

def starts (r : Run) : Bool := r.modes.orchestrate && match r.mode with
  | .passive => !r.limits && !r.given
  | .active => r.elevated && r.limits && r.granted && !r.given
  | .byHand => r.given && !r.limits

/-- What `lookup` hands over, since its caller has no place to write limits or values. -/
def lookedUp (r : Run) : Run := { r with limits := false, given := false }

/-- The gate alone stops a lookup of a program that would send to its target or that is local, in every mode
and with every engagement. So the refusal that `lookup` gives before it is a second one. -/
theorem a_lookup_sends_nothing (r : Run) (h : starts (lookedUp r) = true) : r.mode = .passive := by
  cases mode : r.mode with
  | passive => rfl
  | active => simp [starts, lookedUp, mode] at h
  | byHand => simp [starts, lookedUp, mode] at h

/-- Whoever has no place to write values starts no local program, whatever else they hand over. That is a
lookup, a scan, and every caller over HTTP, MCP and Rhai. -/
theorem without_values_nothing_local_starts (r : Run) (none_ : r.given = false) (h : starts r = true) :
    r.mode ≠ .byHand := by
  intro mode
  simp [starts, mode, none_] at h

/-- Elevated mode and an engagement are not asked for a local program, and open nothing to it. -/
theorem nothing_granted_opens_a_local_one (r : Run) (mode : r.mode = .byHand) (granted elevated : Bool) :
    starts { r with granted, elevated } = starts r := by
  simp [starts, mode]

/-- Elevated mode and an engagement open nothing to a lookup that was closed without them. -/
theorem nothing_more_opens_a_lookup (r : Run) (granted elevated : Bool) :
    starts (lookedUp { r with granted, elevated }) = starts (lookedUp r) := by
  cases mode : r.mode <;> simp [starts, lookedUp, mode]

end Weapon.Arsenal
