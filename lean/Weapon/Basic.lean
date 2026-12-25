/-
  Formal specification of weapon's safety gate.

  weapon exposes a local dev workspace over MCP and HTTP. The single most
  important invariant is that arbitrary command execution ("exec mode") is off
  unless it is both enabled *and* protected by a non-empty token. These theorems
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

/-- Exec is allowed only when the flag is on *and* a non-empty token is set. -/
def execAllowed (c : Config) : Bool :=
  c.modes.exec && !c.execToken.isEmpty

/-- Allowing exec is exactly: flag on and token non-empty. -/
theorem allowed_iff (c : Config) :
    execAllowed c = true ↔ c.modes.exec = true ∧ c.execToken.isEmpty = false := by
  simp [execAllowed]

/-- The default configuration never allows exec, whatever the token. -/
theorem default_exec_off (t : String) :
    execAllowed { modes := defaultModes, execToken := t } = false := by
  simp [execAllowed, defaultModes]

/-- If exec is disabled, no token value can switch it on. -/
theorem disabled_exec_stays_off (c : Config) (h : c.modes.exec = false) :
    execAllowed c = false := by
  simp [execAllowed, h]

/-- An empty token can never allow exec. -/
theorem empty_token_blocks (c : Config) (h : c.execToken.isEmpty = true) :
    execAllowed c = false := by
  simp [execAllowed, h]

/-- Allowing exec implies the flag is on. -/
theorem allowed_implies_flag (c : Config) (h : execAllowed c = true) :
    c.modes.exec = true :=
  ((allowed_iff c).mp h).1

/-- Allowing exec implies the token is non-empty. -/
theorem allowed_implies_token (c : Config) (h : execAllowed c = true) :
    c.execToken.isEmpty = false :=
  ((allowed_iff c).mp h).2

end Weapon
