/-
  What may be said of an image from what a program said of it, and when a working copy gets a name.

  `judge` is the function of that name in `crates/weapon-cases/src/image.rs`, and `may_copy` is `copied_from`
  there together with the comparison of the hashes in `crates/weapon-core/src/images.rs`. That the program tells the
  hash of what it read, and that two contents have two hashes, is assumed and proved nowhere here. The theorems say
  nothing about who made an image, of what, and whether the hash that came another way is the right one.
-/
import Weapon.Basic

namespace Weapon.Images

inductive Verdict where
  | whole | damaged | cutShort | noImage | notKnown
deriving Repr, DecidableEq

/-- What was seen in the answer: that it could not open the image; that it told the hash of what it read; that the
    image holds a hash; that both are the same; that sectors failed their own checksum; that it said it succeeded. -/
structure Seen where
  refused : Bool
  read : Bool
  stored : Bool
  same : Bool
  errors : Bool
  success : Bool
deriving Repr, DecidableEq

def judge (s : Seen) : Verdict :=
  if s.refused && !s.read && !s.success then .noImage
  else if s.refused || !s.read then .notKnown
  else if !s.stored then (if s.errors && !s.success then .cutShort else .notKnown)
  else if s.same && !s.errors && s.success then .whole
  else if s.success || (s.same && !s.errors) then .notKnown
  else .damaged

/-- What a hash that came another way says of the content. -/
inductive Agrees where
  | notGiven | yes | no | notCompared
deriving Repr, DecidableEq

/-- Whether a copy gets a name: the image was whole, no hash from elsewhere speaks against it, and the content that
    was written has the hash of the one that was verified. -/
def mayCopy (v : Verdict) (a : Agrees) (equal : Bool) : Bool :=
  v == .whole && (a == .yes || a == .notGiven) && equal

/-- An image is whole only when it was read to its end, holds a hash, has it, and no sector failed. The words of
    success alone never make it so. -/
theorem whole_needs_everything (s : Seen) (h : judge s = .whole) :
    s.refused = false ∧ s.read = true ∧ s.stored = true ∧ s.same = true ∧ s.errors = false ∧ s.success = true := by
  rcases s with ⟨a, b, c, d, e, f⟩
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> simp_all [judge]

/-- An image without its own hash is never called whole or damaged: nobody can tell what its content was. -/
theorem without_a_hash_nothing_is_compared (s : Seen) (h : s.stored = false) :
    judge s ≠ .whole ∧ judge s ≠ .damaged := by
  rcases s with ⟨a, b, c, d, e, f⟩
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> simp_all [judge]

/-- A content that differs from its hash is told as damaged, unless the program contradicts itself. -/
theorem a_difference_shows (s : Seen) (r : s.refused = false) (b : s.read = true) (c : s.stored = true)
    (h : s.same = false) (f : s.success = false) : judge s = .damaged := by
  simp [judge, r, b, c, h, f]

/-- No part of an image becomes a copy: what gets a name was whole and has the hash of the whole. -/
theorem no_part_is_copied (s : Seen) (a : Agrees) (equal : Bool) (h : mayCopy (judge s) a equal = true) :
    s.errors = false ∧ s.same = true ∧ a ≠ .no ∧ equal = true := by
  simp only [mayCopy, Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true] at h
  obtain ⟨⟨v, w⟩, e⟩ := h
  have all := whole_needs_everything s v
  refine ⟨all.2.2.2.2.1, all.2.2.2.1, ?_, e⟩
  rcases w with w | w <;> simp [w]

end Weapon.Images
