/-
  What a recipient may conclude from an export, what a witness signs, and whose eyes a review had.

  `verdict` is the end of `verify` in `crates/weapon-verify/src/lib.rs`, `signs` the comparison in
  `witness.rs`, and `eyes` the function of that name in `crates/weapon-cases/src/who.rs`. That two different
  journals have different hashes is assumed of SHA-256 and proved nowhere here. The theorems say nothing about
  the truth of a document, about who holds a token or a key, or about what happened before the first line.
-/
import Weapon.Basic

namespace Weapon.Evidence

inductive Verdict where
  | holds | unknown | broken
deriving Repr, DecidableEq

/-- What was found: whether a part contradicts another or a reference, whether something was left out, how many
    lines there are, and up to which one a reference from outside confirms them. -/
structure Seen where
  broken : Bool
  leftOut : Bool
  lines : Nat
  confirmed : Nat
deriving Repr, DecidableEq

def verdict (s : Seen) : Verdict :=
  if s.broken then .broken
  else if s.leftOut || s.confirmed == 0 || s.confirmed < s.lines then .unknown
  else .holds

/-- Without a reference from outside nothing holds, however well the parts fit each other. -/
theorem nothing_holds_by_itself (s : Seen) (h : s.confirmed = 0) : verdict s ≠ .holds := by
  unfold verdict
  split <;> simp [h]

/-- What holds is unbroken, whole and confirmed to its last line. -/
theorem holds_is_whole (s : Seen) (h : verdict s = .holds) :
    s.broken = false ∧ s.leftOut = false ∧ 0 < s.confirmed ∧ s.lines ≤ s.confirmed := by
  unfold verdict at h
  split at h
  · contradiction
  · split at h
    · contradiction
    · rename_i a b
      simp only [Bool.or_eq_true, beq_iff_eq, decide_eq_true_eq, not_or, Nat.not_lt] at b
      exact ⟨by simpa using a, by simpa using b.1.1, Nat.pos_of_ne_zero b.1.2, b.2⟩

/-- A contradiction is never told as something that is merely not known. -/
theorem a_contradiction_shows (s : Seen) (h : s.broken = true) : verdict s = .broken := by
  simp [verdict, h]

/-- What a witness signed about one case: a number of lines and the hash of the last. -/
abbrev Signed := List (Nat × Nat)

/-- It signs no shorter case, and no other last line for the same number. -/
def signs (past : Signed) (lines head : Nat) : Bool :=
  past.all fun p => p.1 < lines || (p.1 == lines && p.2 == head)

/-- The memory after a question. -/
def asked (past : Signed) (q : Nat × Nat) : Signed :=
  if signs past q.1 q.2 then q :: past else past

/-- If one number has one hash before a question, it has one after it. -/
theorem asked_agrees (past : Signed) (q : Nat × Nat) (h : ∀ a ∈ past, ∀ b ∈ past, a.1 = b.1 → a.2 = b.2) :
    ∀ a ∈ asked past q, ∀ b ∈ asked past q, a.1 = b.1 → a.2 = b.2 := by
  unfold asked
  split
  case isFalse => exact h
  case isTrue s =>
    have old : ∀ p ∈ past, p.1 = q.1 → p.2 = q.2 := by
      intro p hp same
      have := List.all_eq_true.mp s p hp
      simp only [Bool.or_eq_true, decide_eq_true_eq, Bool.and_eq_true, beq_iff_eq] at this
      omega
    intro a ha b hb same
    rcases List.mem_cons.mp ha with ea | ha <;> rcases List.mem_cons.mp hb with eb | hb
    · rw [ea, eb]
    · rw [ea]; exact (old b hb (by rw [← same, ea])).symm
    · rw [eb]; exact old a ha (by rw [same, eb])
    · exact h a ha b hb same

/-- Whatever a witness is asked and in whatever order, it never signs two different lines with one number. -/
theorem a_witness_never_signs_two_pasts (all : List (Nat × Nat)) :
    ∀ a ∈ all.foldl asked [], ∀ b ∈ all.foldl asked [], a.1 = b.1 → a.2 = b.2 := by
  suffices ∀ past : Signed, (∀ a ∈ past, ∀ b ∈ past, a.1 = b.1 → a.2 = b.2) →
      ∀ a ∈ all.foldl asked past, ∀ b ∈ all.foldl asked past, a.1 = b.1 → a.2 = b.2 from this [] (by simp)
  induction all with
  | nil => exact fun _ h => h
  | cons q rest ih => exact fun past h => ih _ (asked_agrees past q h)

/-- And it never signs a case that became shorter. -/
theorem a_shorter_case_is_not_signed (past : Signed) (p : Nat × Nat) (hp : p ∈ past) (lines head : Nat)
    (h : lines < p.1) : signs past lines head = false := by
  rw [signs, List.all_eq_false]
  exact ⟨p, hp, by simp; omega⟩

inductive Kind where
  | person | service | agent
deriving Repr, DecidableEq

/-- Somebody who showed a token of their own. An agent names the person it acts for. -/
structure Who where
  kind : Kind
  id : Nat
  actsFor : Nat
deriving Repr, DecidableEq

def person (w : Who) : Option Nat :=
  match w.kind with
  | .person => some w.id
  | .agent => some w.actsFor
  | .service => none

inductive Eyes where
  | two | same | unknown
deriving Repr, DecidableEq

def eyes (wrote reviewed : Option Who) : Eyes :=
  match wrote.bind person, reviewed.bind person with
  | some a, some b => if a = b then .same else .two
  | _, _ => .unknown

/-- An agent is no second person beside the one it acts for. -/
theorem an_agent_is_no_second_person (p a : Who) (hp : p.kind = .person) (ha : a.kind = .agent)
    (h : a.actsFor = p.id) : eyes (some p) (some a) = .same ∧ eyes (some a) (some p) = .same := by
  simp [eyes, person, hp, ha, h]

/-- Two persons are said only of two who both showed who they are. -/
theorem two_were_verified (w r : Option Who) (h : eyes w r = .two) :
    ∃ a b, w.bind person = some a ∧ r.bind person = some b ∧ a ≠ b := by
  unfold eyes at h
  split at h
  · rename_i a b ha hb
    exact ⟨a, b, ha, hb, fun e => by simp [e] at h⟩
  · contradiction

end Weapon.Evidence
