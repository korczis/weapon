/-
  What the audit log tells of a provider, modelled after `seen` in `crates/weapon-core/src/providers.rs`.

  A line that begins a run names whom it asks, and a line that ends one names the run. `weapon providers`
  tells the last end that went well and the last that failed. Runs and providers are numbers here: that the
  hash of a line names one line only is taken as given, and a log with more open runs than weapon remembers is
  not modelled. Every log is given newest first.
-/
namespace Weapon.Seen

inductive Line where
  | begins (run whom : Nat)
  | ends (run : Nat) (well : Bool)
  | other
deriving Repr, DecidableEq

/-- The runs that have begun and not ended, with whom each asks. -/
def opened : List Line → List (Nat × Nat)
  | [] => []
  | .begins run whom :: old => (run, whom) :: (opened old).filter (·.1 != run)
  | .ends run _ :: old => (opened old).filter (·.1 != run)
  | .other :: old => opened old

/-- Whether this run is open and asks this provider. -/
def asking (old : List Line) (run whom : Nat) : Bool := (opened old).contains (run, whom)

/-- The place, from 1, of the last line that ends a run of this provider in this way. -/
def last (whom : Nat) (well : Bool) : List Line → Option Nat
  | [] => none
  | .ends run how :: old =>
    if how == well && asking old run whom then some (old.length + 1) else last whom well old
  | _ :: old => last whom well old

theorem an_open_run_began (log : List Line) (run whom : Nat) (h : (run, whom) ∈ opened log) :
    .begins run whom ∈ log := by
  induction log with
  | nil => simp [opened] at h
  | cons line old ih =>
    cases line with
    | begins r w =>
      simp only [opened, List.mem_cons, List.mem_filter] at h
      rcases h with h | h
      · cases h; exact List.mem_cons_self
      · exact List.mem_cons_of_mem _ (ih h.1)
    | ends r well =>
      simp only [opened, List.mem_filter] at h
      exact List.mem_cons_of_mem _ (ih h.1)
    | other => exact List.mem_cons_of_mem _ (ih h)

/-- No end is told of a provider that nobody asked: the line that is named ends a run, and an older line
    began that run and asks this provider. -/
theorem a_told_end_has_its_beginning (whom n : Nat) (well : Bool) (log : List Line)
    (told : last whom well log = some n) :
    ∃ run newer old, log = newer ++ .ends run well :: old ∧ n = old.length + 1 ∧
      .begins run whom ∈ old := by
  induction log with
  | nil => simp [last] at told
  | cons line old ih =>
    have older (h : last whom well old = some n) : ∃ run newer rest,
        line :: old = newer ++ .ends run well :: rest ∧ n = rest.length + 1 ∧ .begins run whom ∈ rest := by
      obtain ⟨run, newer, rest, same, place, began⟩ := ih h
      exact ⟨run, line :: newer, rest, by simp [same], place, began⟩
    cases line with
    | begins r w => exact older told
    | other => exact older told
    | ends r how =>
      simp only [last] at told
      split at told
      · rename_i fits
        simp only [Bool.and_eq_true, beq_iff_eq, asking, List.contains_iff_mem] at fits
        refine ⟨r, [], old, by simp [fits.1], by simpa using told.symm, ?_⟩
        exact an_open_run_began old r whom fits.2
      · exact older told

/-- The newest end counts, whatever was told before. -/
theorem the_newest_end_is_told (run whom : Nat) (well : Bool) (old : List Line)
    (fits : asking old run whom = true) :
    last whom well (.ends run well :: old) = some (old.length + 1) := by
  simp [last, fits]

/-- A run that ended once tells nothing again, until it begins anew. -/
theorem an_end_counts_once (run whom : Nat) (well how : Bool) (old : List Line) :
    last whom well (.ends run well :: .ends run how :: old) = last whom well (.ends run how :: old) := by
  have gone : asking (.ends run how :: old) run whom = false := by simp [asking, opened]
  rw [last, gone]
  simp

end Weapon.Seen
