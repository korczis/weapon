/-
  When a program of the arsenal starts, modelled after `judge` in `crates/weapon-arsenal/src/gate.rs`.

  A passive program asks registries and archives, an active one sends packets to its target, and a local one
  has no target and works on values that somebody gives it: a hand at the command line, or a caller over MCP
  where the configuration opens that program to it (ADR 0030). Which of the three a program is stands in
  `catalog.rs` and is taken as given: that whois sends its target nothing is a fact about whois. That a door is
  what it says, and not a word of the caller, is a fact about `mcp.rs`, which a test pins. What jq does once
  it runs is not modelled. `granted` says that the engagement permits the run and covers its plan; that judgement is
  modelled in `Egress.lean`. Whether the program is installed is left out.
-/
import Weapon.Basic

namespace Weapon.Arsenal

inductive Mode where
  | passive
  | active
  /-- A local one: it works on what somebody gives it. -/
  | byHand
deriving Repr, DecidableEq

/-- By which way the values of a local program came. -/
inductive Door where
  | hand
  | mcp
deriving Repr, DecidableEq

/-- One run as it is asked for, and what the configuration says of it. -/
structure Run where
  mode : Mode
  /-- Whether the program is jq, the one that has a key. -/
  jq : Bool
  /-- Whether the operator set that key. -/
  opened : Bool
  /-- Whether ports, a rate and a time came with it. -/
  limits : Bool
  /-- The door by which values for a local program came with it, if any did. Only the command
  `arsenal local` and the tool `weapon_jq` have a place for them. -/
  given : Option Door
  granted : Bool
  modes : Modes
  elevated : Bool

def starts (r : Run) : Bool := r.modes.orchestrate && match r.mode with
  | .passive => !r.limits && r.given.isNone
  | .active => r.elevated && r.limits && r.granted && r.given.isNone
  | .byHand => !r.limits && match r.given with
    | none => false
    | some .hand => true
    | some .mcp => r.opened && r.jq

/-- What `lookup` hands over, since its caller has no place to write limits or values. -/
def lookedUp (r : Run) : Run := { r with limits := false, given := none }

/-- The gate alone stops a lookup of a program that would send to its target or that is local, in every mode
and with every engagement. So the refusal that `lookup` gives before it is a second one. -/
theorem a_lookup_sends_nothing (r : Run) (h : starts (lookedUp r) = true) : r.mode = .passive := by
  cases mode : r.mode with
  | passive => rfl
  | active => simp [starts, lookedUp, mode] at h
  | byHand => simp [starts, lookedUp, mode] at h

/-- Whoever has no place to write values starts no local program, whatever else they hand over. That is a
lookup, a scan, every caller over HTTP and Rhai, and over MCP every tool but one. -/
theorem without_values_nothing_local_starts (r : Run) (none_ : r.given = none) (h : starts r = true) :
    r.mode ≠ .byHand := by
  intro mode
  simp [starts, mode, none_] at h

/-- A local program runs because a hand started it, or because it is jq, its values came by the door of MCP and
the operator had set its key. There is no third way. -/
theorem a_local_one_has_a_hand_or_the_open_door (r : Run) (mode : r.mode = .byHand) (h : starts r = true) :
    r.given = some .hand ∨ (r.given = some .mcp ∧ r.opened = true ∧ r.jq = true) := by
  cases given : r.given with
  | none => simp [starts, mode, given] at h
  | some door => cases door <;> simp_all [starts]

/-- The key opens nothing but that: without values by the door of MCP it changes no run. -/
theorem the_key_opens_one_door (r : Run) (other : r.given ≠ some .mcp) (opened : Bool) :
    starts { r with opened } = starts r := by
  cases given : r.given with
  | none => cases mode : r.mode <;> simp [starts, mode, given]
  | some door => cases door <;> cases mode : r.mode <;> simp_all [starts]

/-- Elevated mode and an engagement are not asked for a local program, and open nothing to it. -/
theorem nothing_granted_opens_a_local_one (r : Run) (mode : r.mode = .byHand) (granted elevated : Bool) :
    starts { r with granted, elevated } = starts r := by
  simp [starts, mode]

/-- Elevated mode and an engagement open nothing to a lookup that was closed without them. -/
theorem nothing_more_opens_a_lookup (r : Run) (granted elevated : Bool) :
    starts (lookedUp { r with granted, elevated }) = starts (lookedUp r) := by
  cases mode : r.mode <;> simp [starts, lookedUp, mode]

end Weapon.Arsenal
