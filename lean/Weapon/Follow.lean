/-
  Following a job over a socket that may be lost, modelled after `follow_from` in
  `crates/weapon-core/src/jobs.rs` and the frames of `crates/weapon/src/follow.rs`.
  A scanner keeps a list of events; a page is a stretch of it behind a cursor, and
  the cursor moves only past a page that was told whole.

  Proved: what a reader keeps is exactly the stretch between its first and its last
  cursor, wherever the follow was cut. So one that goes on from its last cursor ends
  with every event once and in order. The list only grows: that
  is the assumption. A scanner that forgets events is not modelled: it says how
  many are missing, and that number is told as `missed`.

  A scanner that is started again numbers its events anew, so the cursor points into another
  list and what lies before it there is never asked for. Proved for it: a reader that brings
  back how many records it holds is told a loss exactly when a record was passed over or the
  new list ends before the cursor. One that brings only the cursor has to take every event before it for a
  record, and `a_cursor_alone_hides_a_loss` is a history in which it misses one in silence.
  Assumed is that the job goes on counting the records of both lists.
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

/-- The records of a list; an event is one or it is not. -/
def records (log : List Bool) : Nat := log.count true

/-- `jobs::end`: the follow heard the old list from `start` to its end, then the new list behind the
cursor, which is the length of the old one. `held` is what it holds from before `start`. It tells a loss
when that is less than the job counts, and when the new list ends before the cursor. -/
def toldLost (old new : List Bool) (start held : Nat) : Bool :=
  decide (held + records (old.drop start) + records (new.drop old.length) < records old + records new) ||
    decide (new.length < old.length)

/-- With the right number in hand, a loss is told exactly when a record was passed over or the new list
ends before the cursor. So none is passed over in silence. -/
theorem a_loss_is_told (old new : List Bool) (start : Nat) :
    toldLost old new start (records (old.take start)) = true ↔
      0 < records (new.take old.length) ∨ new.length < old.length := by
  have a : records (old.take start) + records (old.drop start) = records old := by
    simp only [records, ← List.count_append, List.take_append_drop]
  have b : records (new.take old.length) + records (new.drop old.length) = records new := by
    simp only [records, ← List.count_append, List.take_append_drop]
  simp only [toldLost, Bool.or_eq_true, decide_eq_true_eq]
  omega

/-- A reader that says only where it stood can miss a record and not be told. -/
theorem a_cursor_alone_hides_a_loss :
    0 < records ([true].take 1) ∧ toldLost [false] [true] 1 1 = false := by decide

end Weapon.Follow
