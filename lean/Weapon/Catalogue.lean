/-
  Which tool of a joined server waits for the operator, and how much of a list one answer shows.

  `Decision::of` and `fitting` in `crates/weapon-core/src/catalogue.rs` are the code. A hash is a number
  here. That a changed tool has another hash is the strength of SHA-256 and is not proved.
-/
import Weapon.Basic

namespace Weapon.Catalogue

/-- What the operator decided about a tool. -/
inductive Decision where
  | approved
  | own
  | unasked
  | waits
  | changed
deriving Repr, DecidableEq

/-- What the configuration says of a tool: whether its server is a part of weapon, the hash that was
approved, whether all tools of the server are pinned as they are, and whether new ones may run. -/
structure Entry where
  own : Bool
  approved : Option Nat
  pinned : Bool
  run : Bool

/-- The decision about a tool that has the hash `now`. -/
def decide (e : Entry) (now : Nat) : Decision :=
  if e.own then .own
  else match e.approved with
    | some seen => if seen = now then .approved else .changed
    | none => if e.pinned then .approved else if e.run then .unasked else .waits

/-- Whether the tool may be called, as far as this goes. -/
def Decision.opens : Decision → Bool
  | .waits | .changed => false
  | _ => true

/-- A tool that is not what was approved is closed, whatever wider word the entry holds. -/
theorem changed_is_closed (e : Entry) (seen now : Nat) (own : e.own = false)
    (was : e.approved = some seen) (other : seen ≠ now) : (decide e now).opens = false := by
  simp [decide, own, was, other, Decision.opens]

/-- A tool that nobody looked at is closed, unless the operator said a word about all of them. -/
theorem new_is_closed (e : Entry) (now : Nat) (own : e.own = false) (none_ : e.approved = none)
    (pinned : e.pinned = false) (run : e.run = false) : (decide e now).opens = false := by
  simp [decide, own, none_, pinned, run, Decision.opens]

/-- How many of these sizes, from the first on, fit into what is left of the room. -/
def more : Nat → List Nat → Nat
  | _, [] => 0
  | left, size :: rest => if size ≤ left then 1 + more (left - size) rest else 0

/-- How many one answer shows. The first is always shown. -/
def fitting (room : Nat) : List Nat → Nat
  | [] => 0
  | size :: rest => 1 + more (room - size) rest

theorem more_fits (left : Nat) (sizes : List Nat) :
    ((sizes.take (more left sizes)).sum) ≤ left := by
  induction sizes generalizing left with
  | nil => simp [more]
  | cons size rest ih =>
    unfold more
    split
    · rename_i fits
      have := ih (left - size)
      rw [Nat.add_comm 1, List.take_succ_cons, List.sum_cons]
      omega
    · simp

/-- What is shown stays in the room, however long the list is, when its first does. -/
theorem shown_fits (room size : Nat) (rest : List Nat) (first : size ≤ room) :
    (((size :: rest).take (fitting room (size :: rest))).sum) ≤ room := by
  have := more_fits (room - size) rest
  rw [fitting, Nat.add_comm 1, List.take_succ_cons, List.sum_cons]
  omega

/-- A page of a list that is not empty shows something, so whoever asks on comes to the end. -/
theorem page_moves_on (room size : Nat) (rest : List Nat) : 0 < fitting room (size :: rest) := by
  simp only [fitting]
  omega

end Weapon.Catalogue
