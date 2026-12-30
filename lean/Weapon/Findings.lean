/-
  The difference of two scans and the reading of their records, modelled after
  `changes` and `read` in `crates/weapon-core/src/findings.rs`. A scan is the set
  of ports it saw open, here a predicate; a job is the list of its records.

  Proved: what opened and what closed never overlap, and together they turn the
  first scan into the second, so nothing is lost and nothing is made up. A port that
  the other scan heard nothing from is told apart (`unanswered`), and every difference
  stands in exactly one of the three lists. That a
  port really changed is not proved: a lost packet looks like a closed port.

  Proved of the reading: it ends after so many pages, whatever the server says; a
  list it returns has as many records as the server's total, and no fewer than the
  job told; and from a server that gives the records in order it returns exactly
  the job's records. A server that lies about every number is not caught.
-/

namespace Weapon.Findings

variable {Port : Type}

/-- Open in the second scan and not in the first. -/
def opened (before after : Port → Prop) (p : Port) : Prop := after p ∧ ¬ before p

/-- Open in the first scan and not in the second. -/
def closed (before after : Port → Prop) (p : Port) : Prop := before p ∧ ¬ after p

/-- No port both opened and closed. -/
theorem disjoint (before after : Port → Prop) (p : Port) :
    ¬ (opened before after p ∧ closed before after p) :=
  fun ⟨o, c⟩ => o.2 c.1

/-- The first scan, without what closed and with what opened, is the second. -/
theorem rebuilds (before after : Port → Prop) (p : Port) :
    after p ↔ (before p ∧ ¬ closed before after p) ∨ opened before after p := by
  unfold opened closed
  by_cases b : before p <;> by_cases a : after p <;> simp [a, b]

/-- Told as opened: the first scan had an answer from the port, or did not ask it. -/
def toldOpened (before after silentBefore : Port → Prop) (p : Port) : Prop :=
  opened before after p ∧ ¬ silentBefore p

/-- Told as closed: the second scan did not just hear nothing. -/
def toldClosed (before after silentAfter : Port → Prop) (p : Port) : Prop :=
  closed before after p ∧ ¬ silentAfter p

/-- A difference that nobody knows: the scan that did not see the port open heard nothing from it. -/
def unanswered (before after silentBefore silentAfter : Port → Prop) (p : Port) : Prop :=
  (opened before after p ∧ silentBefore p) ∨ (closed before after p ∧ silentAfter p)

/-- No difference is lost and none is made up by telling the silent ports apart. -/
theorem told_all (before after silentBefore silentAfter : Port → Prop) (p : Port) :
    (opened before after p ∨ closed before after p) ↔
      (toldOpened before after silentBefore p ∨ toldClosed before after silentAfter p ∨
        unanswered before after silentBefore silentAfter p) := by
  unfold toldOpened toldClosed unanswered
  by_cases sb : silentBefore p <;> by_cases sa : silentAfter p <;> simp [sb, sa, or_comm]

/-- A port that is told as opened or closed is not told as unanswered too. -/
theorem told_once (before after silentBefore silentAfter : Port → Prop) (p : Port) :
    ¬ ((toldOpened before after silentBefore p ∨ toldClosed before after silentAfter p) ∧
      unanswered before after silentBefore silentAfter p) := by
  intro ⟨told, silent⟩
  have apart := disjoint before after p
  rcases told with ⟨o, ns⟩ | ⟨c, ns⟩ <;> rcases silent with ⟨o', s⟩ | ⟨c', s⟩
  · exact ns s
  · exact apart ⟨o, c'⟩
  · exact apart ⟨o', c⟩
  · exact ns s

/-- One page: its records, where the next one starts (none after the last), and the total. -/
structure Page (Record : Type) where
  records : List Record
  next : Option Nat
  total : Nat

variable {Record : Type}

/-- Read on from `got`. `ask` is the server, `count` what the job told, `pages` the bound. -/
def read (ask : Nat → Page Record) (count : Nat) : Nat → List Record → Option (List Record)
  | 0, _ => none
  | pages + 1, got =>
    let page := ask got.length
    let now := got ++ page.records
    match page.next with
    | none => if page.total = now.length ∧ count ≤ now.length then some now else none
    | some next =>
      if next = now.length ∧ page.records ≠ [] then read ask count pages now else none

/-- A list that is returned ended with a last page, matches its total and is not short. -/
theorem read_counts (ask : Nat → Page Record) (count pages : Nat) (got all : List Record)
    (h : read ask count pages got = some all) :
    count ≤ all.length ∧ ∃ at_, (ask at_).next = none ∧ (ask at_).total = all.length := by
  induction pages generalizing got with
  | zero => simp [read] at h
  | succ pages ih =>
    unfold read at h
    simp only at h
    split at h
    · rename_i last
      split at h
      · rename_i ok
        cases h
        exact ⟨ok.2, got.length, last, ok.1⟩
      · cases h
    · split at h
      · exact ih _ h
      · cases h

/-- From a server that gives the job's records in order, and their true total with the last page,
    a list that is returned is the job's list: nothing left out, nothing twice. -/
theorem read_whole (ask : Nat → Page Record) (job : List Record) (count pages : Nat)
    (honest : ∀ n, (ask n).records <+: job.drop n)
    (total : ∀ n, (ask n).next = none → (ask n).total = job.length)
    (got all : List Record) (start : got <+: job)
    (h : read ask count pages got = some all) : all = job := by
  induction pages generalizing got with
  | zero => simp [read] at h
  | succ pages ih =>
    have further : got ++ (ask got.length).records <+: job := by
      obtain ⟨rest, whole⟩ := start
      have here := honest got.length
      rw [← whole, List.drop_left] at here
      rw [← whole]
      exact (List.prefix_append_right_inj got).mpr here
    unfold read at h
    simp only at h
    split at h
    · rename_i last
      split at h
      · rename_i ok
        cases h
        exact further.eq_of_length (ok.1.symm.trans (total _ last))
      · cases h
    · split at h
      · exact ih _ further h
      · cases h

end Weapon.Findings
