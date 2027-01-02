/-
  Formal specification of weapon's safety gate.

  weapon exposes a local dev workspace over MCP and HTTP. The single most
  important invariant is that arbitrary command execution ("exec mode") is off
  unless it is both enabled *and* protected by a token that is long enough. These theorems
  prove that invariant about the model; the Rust implementation in
  `crates/weapon-core/src/config.rs` mirrors it, and its unit tests check the
  same facts on the real code.
-/

namespace Weapon

/-- The exposure modes weapon can offer. -/
structure Modes where
  introspect : Bool
  orchestrate : Bool
  exec : Bool
deriving Repr, DecidableEq

/-- The safe default: introspection and orchestration on, exec off. -/
def defaultModes : Modes :=
  { introspect := true, orchestrate := true, exec := false }

/-- Configuration relevant to the gate. -/
structure Config where
  modes : Modes
  execToken : String
deriving Repr

/-- The fewest characters of the token. -/
def shortest : Nat := 32

/-- Exec is allowed only when the flag is on *and* a token is set that is long enough. -/
def execAllowed (c : Config) : Bool :=
  c.modes.exec && decide (shortest ≤ c.execToken.length)

/-- Allowing exec is exactly: flag on and token long enough. -/
theorem allowed_iff (c : Config) :
    execAllowed c = true ↔ c.modes.exec = true ∧ shortest ≤ c.execToken.length := by
  simp [execAllowed]

/-- The default configuration never allows exec, whatever the token. -/
theorem default_exec_off (t : String) :
    execAllowed { modes := defaultModes, execToken := t } = false := by
  simp [execAllowed, defaultModes]

/-- If exec is disabled, no token value can switch it on. -/
theorem disabled_exec_stays_off (c : Config) (h : c.modes.exec = false) :
    execAllowed c = false := by
  simp [execAllowed, h]

/-- A token that is too short can never allow exec, and the empty one is the shortest. -/
theorem short_token_blocks (c : Config) (h : c.execToken.length < shortest) :
    execAllowed c = false := by
  simp [execAllowed, h]

/-- Allowing exec implies the flag is on. -/
theorem allowed_implies_flag (c : Config) (h : execAllowed c = true) :
    c.modes.exec = true :=
  ((allowed_iff c).mp h).1

/-- Allowing exec implies the token is long enough. -/
theorem allowed_implies_token (c : Config) (h : execAllowed c = true) :
    shortest ≤ c.execToken.length :=
  ((allowed_iff c).mp h).2

end Weapon
