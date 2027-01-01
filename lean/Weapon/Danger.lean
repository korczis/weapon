/-
  How the danger of a capability is settled, and when a call of it begins.

  `crates/weapon-core/src/signs.rs` finds signs in a text, `settle` in `crates/weapon-core/src/risk.rs`
  puts the operator's rule over them, and `Modes.permit` closes what is high. The model takes the signs
  as given: that a text without a sign is harmless is neither stated nor proven. `state` says which list
  of `drift` in `crates/weapon-core/src/manifest.rs` a capability stands in.
-/
import Weapon.Basic

namespace Weapon.Danger

inductive Level where
  | low
  | medium
  | high
deriving Repr, DecidableEq

def Level.rank : Level → Nat
  | .low => 0
  | .medium => 1
  | .high => 2

/-- What a text gets: with a sign it is high, and without one it is never low. -/
def found (signs : Bool) : Level := if signs then .high else .medium

/-- What starts code that weapon does not read keeps its level, unless the operator set the one rule for
    all such code to high. -/
def coded (own : Level) (code strict : Bool) : Level := if code && strict then .high else own

/-- A recipe that leads to one that the operator marks high is high. -/
def through (own : Level) (raised : Bool) : Level := if raised then .high else own

/-- What is known of a capability now: whether it is a plugin, and its hash. There is none when it
    could not be read, or when a part of its own was not. -/
structure Known where
  plugin : Bool
  hash : Option Nat

/-- The operator's rule for one capability, and the hash of the definition that it was written for. -/
structure Rule where
  level : Level
  hash : Option Nat

/-- Whether the rule was written for what is there now. A rule without a hash is for none, and what was
    not read whole is what no rule was written for. -/
def Rule.fits (r : Rule) (k : Known) : Bool := k.hash.isSome && r.hash == k.hash

/-- A rule that raises always holds. One that lowers holds for its definition, and for no plugin. -/
def Rule.holds (r : Rule) (now : Level) (k : Known) : Bool :=
  now.rank ≤ r.level.rank || (r.fits k && !k.plugin)

def settled (now : Level) (k : Known) : Option Rule → Level
  | some r => if r.holds now k then r.level else now
  | none => now

/-- Whether a call may begin. -/
def permitted (level : Level) (elevated : Bool) : Bool := level != .high || elevated

/-- With elevated mode off nothing that is high begins. -/
theorem high_is_closed : permitted .high false = false := rfl

/-- A sign closes a capability of which the operator said nothing. -/
theorem a_sign_closes (raised : Bool) (k : Known) :
    permitted (settled (through (found true) raised) k none) false = false := by
  cases raised <;> rfl

/-- Without the operator's word nothing is low, so no text is called safe. -/
theorem nothing_is_low_by_itself (signs raised : Bool) (k : Known) :
    settled (through (found signs) raised) k none ≠ .low := by
  cases signs <;> cases raised <;> simp [settled, through, found]

/-- Unread code alone closes nothing: that it is there is told, not judged. -/
theorem unread_code_is_no_sign (code : Bool) : coded (found false) code false = .medium := by
  cases code <;> rfl

/-- With the operator's one rule all that starts unread code is closed. -/
theorem unread_code_is_closed_by_one_rule (own : Level) :
    permitted (coded own true true) false = false := rfl

/-- And that rule lowers nothing. -/
theorem the_rule_for_unread_code_only_raises (own : Level) (code strict : Bool) :
    own.rank ≤ (coded own code strict).rank := by
  cases own <;> cases code <;> cases strict <;> simp [coded, Level.rank]

/-- A rule for another definition never lowers. -/
theorem another_definition_is_not_lowered (now : Level) (k : Known) (r : Rule)
    (h : r.fits k = false) : now.rank ≤ (settled now k (some r)).rank := by
  by_cases low : now.rank ≤ r.level.rank <;> simp [settled, Rule.holds, h, low]

/-- Neither does a rule that names no definition. -/
theorem a_rule_without_a_hash_only_raises (now level : Level) (k : Known) :
    now.rank ≤ (settled now k (some ⟨level, none⟩)).rank := by
  apply another_definition_is_not_lowered
  rcases k with ⟨_, _ | _⟩ <;> rfl

/-- What was not read whole is lowered by no rule. -/
theorem what_is_not_read_is_not_lowered (now : Level) (plugin : Bool) (r : Rule) :
    now.rank ≤ (settled now ⟨plugin, none⟩ (some r)).rank :=
  another_definition_is_not_lowered now _ r rfl

/-- No rule opens a native plugin, which is always high. -/
theorem a_plugin_stays_high (hash : Option Nat) (r : Option Rule) :
    settled .high ⟨true, hash⟩ r = .high := by
  rcases r with _ | ⟨_ | _ | _, _⟩ <;> simp [settled, Rule.holds, Level.rank]

/-- What leads to a capability that was marked high is high, unless a rule of its own says else. -/
theorem raised_goes_on (own : Level) (k : Known) :
    settled (through own true) k none = .high := rfl

/-- In which list of a comparison a capability stands, by the hash of what it was and is. `unread` holds
    one whose hashes agree although a part of it was not read. -/
inductive State where
  | added
  | removed
  | changed
  | same
  | unread
deriving Repr, DecidableEq

def state (read : Bool) : Option Nat → Option Nat → Option State
  | none, none => none
  | none, some _ => some .added
  | some _, none => some .removed
  | some a, some b => some (if a = b then if read then .same else .unread else .changed)

/-- It stands in none exactly when neither manifest names it, so nothing is left out in silence. -/
theorem nothing_is_left_out (read : Bool) (before after : Option Nat) :
    state read before after = none ↔ before = none ∧ after = none := by
  cases before <;> cases after <;> simp [state]

/-- It is called the same only when both name it with one hash and all of it was read. -/
theorem same_is_equal (read : Bool) (before after : Option Nat)
    (h : state read before after = some .same) :
    before = after ∧ before ≠ none ∧ read = true := by
  rcases before with _ | a <;> rcases after with _ | b
  · simp [state] at h
  · simp [state] at h
  · simp [state] at h
  · by_cases equal : a = b <;> cases read <;> simp_all [state]

end Weapon.Danger
