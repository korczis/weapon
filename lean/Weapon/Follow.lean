/-
  Following a job over a socket that may be lost, modelled after `follow_from` in
  `crates/weapon-core/src/jobs.rs` and the frames of `crates/weapon/src/follow.rs`.
  A scanner keeps a list of events; a page is a stretch of it behind a cursor, and
  the cursor moves only past a page that was told whole.

  Proved: what a reader keeps is exactly the stretch between its first and its last
  cursor, wherever the follow was cut. So one that goes on from its last cursor ends
  with every event once and in order. The list only grows: that
  is the assumption. A scanner that forgets events is not modelled: it says how
  many are missing, and that number is told as `missed`. Nor is one that numbers its
  events anew after a restart: the end of the follow then says that events were lost.
-/

namespace Weapon.Follow

variable {Event : Type}

/-- A page of at most `most` events behind `cursor`. -/
def page (log : List Event) (cursor most : Nat) : List Event := (log.drop cursor).take most

/-- The events kept and the last cursor after pages of these sizes, from `cursor`. -/
def follow (log : List Event) (cursor : Nat) : List Nat → List Event × Nat
  | [] => ([], cursor)
  | most :: rest =>
    let told := page log cursor most
    let next := follow log (cursor + told.length) rest
    (told ++ next.1, next.2)

/-- What is kept fills the log from the first cursor to the last one, no more and no less. -/
theorem kept_is_the_stretch (log : List Event) (pages : List Nat) (cursor : Nat) :
    log.take cursor ++ (follow log cursor pages).1 = log.take (follow log cursor pages).2 := by
  induction pages generalizing cursor with
  | nil => simp [follow]
  | cons most rest ih =>
    simp only [follow]
    rw [← ih, List.take_add, ← List.append_assoc]
    congr 2
    simp [page, List.take_eq_take_iff]

/-- Cut anywhere and gone on from the last cursor: once the end is reached, the two parts are the
whole log, so nothing is missing and nothing is there twice. -/
theorem resumed_is_whole (log : List Event) (first second : List Nat)
    (ended : (follow log (follow log 0 first).2 second).2 = log.length) :
    (follow log 0 first).1 ++ (follow log (follow log 0 first).2 second).1 = log := by
  have one := kept_is_the_stretch log first 0
  have two := kept_is_the_stretch log second (follow log 0 first).2
  rw [ended, List.take_length, ← one] at two
  simpa using two

end Weapon.Follow
