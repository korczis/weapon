/-
  How the hosts that one scanner found reach the next one, modelled after `Line` in
  `crates/weapon-flow/src/steps.rs`.

  A step hears of hosts in any order and any number of times, from a scanner that may be wrong or
  lied to. It takes some of those that wait whenever it is idle. We prove for every such history
  that only hosts inside what was asked for are ever in a batch, that none is taken twice, and that
  none is forgotten once nothing waits.

  Lean proves the model. A test in `steps.rs` plays random histories through the Rust code and
  holds them to the same statements, and another one puts the histories of `Check.lean` to it.
-/
import Weapon.Exclusion

namespace Weapon

/-- One step of a flow: the batches it began, and the hosts that wait for the next one. -/
structure Line where
  begun : List (List Nat)
  waiting : List Nat

/-- What can happen to a step. -/
inductive Happens
  /-- The step before says that it found this host. -/
  | found (host : Nat)
  /-- The step is idle and takes at most so many. -/
  | idle (most : Nat)

/-- Every host the step has accepted. -/
def Line.known (l : Line) : List Nat := l.begun.flatten ++ l.waiting

/-- Whether a host lies in the targets of the flow and in no exclusion. -/
def allowed (targets holes : List Range) (x : Nat) : Prop :=
  among targets x ∧ ∀ h ∈ holes, ¬ holds h x

instance (targets holes : List Range) : DecidablePred (allowed targets holes) := fun x => by
  unfold allowed holds; infer_instance

/-- One thing happens. A host outside, or a known one, changes nothing. -/
def Line.after (ok : Nat → Prop) [DecidablePred ok] (l : Line) : Happens → Line
  | .found x => if ok x ∧ x ∉ l.known then { l with waiting := l.waiting ++ [x] } else l
  | .idle n =>
    if l.waiting.take n = [] then l
    else { begun := l.begun ++ [l.waiting.take n], waiting := l.waiting.drop n }

/-- A whole history, from a step that knows nothing. -/
def Line.run (ok : Nat → Prop) [DecidablePred ok] (all : List Happens) : Line :=
  all.foldl (Line.after ok) ⟨[], []⟩

/-- Taking a batch neither loses a host nor adds one. -/
theorem idle_keeps (ok : Nat → Prop) [DecidablePred ok] (l : Line) (n : Nat) :
    (l.after ok (.idle n)).known = l.known := by
  by_cases h : l.waiting.take n = []
  · rw [Line.after, ite_eq_left h]
  · rw [Line.after, ite_eq_right h]
    simp [Line.known, List.append_assoc]

/-- A new host that is allowed joins the known ones, at the end. -/
theorem found_new (ok : Nat → Prop) [DecidablePred ok] (l : Line) (x : Nat) (h : ok x ∧ x ∉ l.known) :
    (l.after ok (.found x)).known = l.known ++ [x] := by
  rw [Line.after, ite_eq_left h]
  exact (List.append_assoc _ _ _).symm

/-- Any other changes nothing. -/
theorem found_other (ok : Nat → Prop) [DecidablePred ok] (l : Line) (x : Nat) (h : ¬ (ok x ∧ x ∉ l.known)) :
    l.after ok (.found x) = l := by
  rw [Line.after, ite_eq_right h]

/-- What holds of a step whatever has happened: it knows only what is allowed, and each once. -/
theorem after_sound (ok : Nat → Prop) [DecidablePred ok] (l : Line) (h : Happens)
    (s : (∀ x ∈ l.known, ok x) ∧ l.known.Nodup) :
    (∀ x ∈ (l.after ok h).known, ok x) ∧ (l.after ok h).known.Nodup := by
  cases h with
  | idle n => rw [idle_keeps]; exact s
  | found x =>
    by_cases hx : ok x ∧ x ∉ l.known
    · rw [found_new ok l x hx]
      refine ⟨?_, ?_⟩
      · intro y hy
        rcases List.mem_append.mp hy with hy | hy
        · exact s.1 y hy
        · rw [List.mem_singleton.mp hy]; exact hx.1
      · refine List.nodup_append.mpr ⟨s.2, by simp, ?_⟩
        intro a ha b hb hab
        rw [List.mem_singleton.mp hb] at hab
        exact hx.2 (hab ▸ ha)
    · rw [found_other ok l x hx]; exact s

theorem foldl_sound (ok : Nat → Prop) [DecidablePred ok] (all : List Happens) (l : Line)
    (s : (∀ x ∈ l.known, ok x) ∧ l.known.Nodup) :
    (∀ x ∈ (all.foldl (Line.after ok) l).known, ok x) ∧
      (all.foldl (Line.after ok) l).known.Nodup := by
  induction all generalizing l with
  | nil => exact s
  | cons h more ih => exact ih _ (after_sound ok l h s)

theorem run_sound (ok : Nat → Prop) [DecidablePred ok] (all : List Happens) :
    (∀ x ∈ (Line.run ok all).known, ok x) ∧ (Line.run ok all).known.Nodup :=
  foldl_sound ok all ⟨[], []⟩ ⟨by simp [Line.known], by simp [Line.known]⟩

/-- Whatever was found, a batch holds only hosts that were asked for and not excluded. -/
theorem batch_stays_inside (targets holes : List Range) (all : List Happens)
    (batch : List Nat) (hb : batch ∈ (Line.run (allowed targets holes) all).begun)
    (x : Nat) (hx : x ∈ batch) : allowed targets holes x :=
  (run_sound _ all).1 x (List.mem_append_left _ (List.mem_flatten.mpr ⟨batch, hb, hx⟩))

/-- With a permitted request, such a host lies in the engagement too. -/
theorem batch_stays_in_engagement (t : Token) (r : Request) (now : Nat) (hp : permits t r now)
    (holes : List Range) (all : List Happens)
    (batch : List Nat) (hb : batch ∈ (Line.run (allowed r.ranges holes) all).begun)
    (x : Nat) (hx : x ∈ batch) : ∃ g ∈ t.ranges, holds g x := by
  obtain ⟨target, hm, inside⟩ := (batch_stays_inside r.ranges holes all batch hb x hx).1
  obtain ⟨g, hg, hin⟩ := hp.2.2.2.2.2 target hm
  exact ⟨g, hg, Nat.le_trans hin.1 inside.1, Nat.le_trans inside.2 hin.2⟩

/-- No host is in two batches, or twice in one. -/
theorem no_host_twice (ok : Nat → Prop) [DecidablePred ok] (all : List Happens) :
    (Line.run ok all).begun.flatten.Nodup :=
  (List.nodup_append.mp (run_sound ok all).2).1

theorem known_grows (ok : Nat → Prop) [DecidablePred ok] (l : Line) (h : Happens) (x : Nat) (hx : x ∈ l.known) :
    x ∈ (l.after ok h).known := by
  cases h with
  | idle n => rw [idle_keeps]; exact hx
  | found y =>
    by_cases hy : ok y ∧ y ∉ l.known
    · rw [found_new ok l y hy]; exact List.mem_append_left _ hx
    · rw [found_other ok l y hy]; exact hx

theorem foldl_grows (ok : Nat → Prop) [DecidablePred ok] (all : List Happens) (l : Line) (x : Nat)
    (hx : x ∈ l.known) : x ∈ (all.foldl (Line.after ok) l).known := by
  induction all generalizing l with
  | nil => exact hx
  | cons h more ih => exact ih _ (known_grows ok l h x hx)

theorem found_is_known (ok : Nat → Prop) [DecidablePred ok] (l : Line) (x : Nat) (hx : ok x) :
    x ∈ (l.after ok (.found x)).known := by
  by_cases h : x ∈ l.known
  · exact known_grows ok l _ x h
  · rw [found_new ok l x ⟨hx, h⟩]; simp

theorem foldl_knows (ok : Nat → Prop) [DecidablePred ok] (all : List Happens) (l : Line) (x : Nat)
    (hm : Happens.found x ∈ all) (hx : ok x) : x ∈ (all.foldl (Line.after ok) l).known := by
  induction all generalizing l with
  | nil => cases hm
  | cons h more ih =>
    rcases List.mem_cons.mp hm with e | hm
    · subst e; exact foldl_grows ok more _ x (found_is_known ok l x hx)
    · exact ih _ hm

/-- When nothing waits any more, every host that was found and allowed is in a batch. -/
theorem none_forgotten (ok : Nat → Prop) [DecidablePred ok] (all : List Happens)
    (done : (Line.run ok all).waiting = []) (x : Nat)
    (hm : Happens.found x ∈ all) (hx : ok x) :
    ∃ batch ∈ (Line.run ok all).begun, x ∈ batch := by
  have known := foldl_knows ok all ⟨[], []⟩ x hm hx
  change x ∈ (Line.run ok all).known at known
  rw [Line.known, done, List.append_nil] at known
  obtain ⟨batch, hb, h⟩ := List.mem_flatten.mp known
  exact ⟨batch, hb, h⟩

/-- Every step gets an even share of the rate, and has one job at a time. Together they stay in
    what was asked for. -/
theorem shares_fit (rate steps : Nat) : steps * (rate / steps) ≤ rate :=
  Nat.mul_div_le rate steps

/-- A share is never zero, which a scanner could read as no limit, when the rate is at least the
    number of steps. -/
theorem share_is_positive (rate steps : Nat) (hs : 0 < steps) (hr : steps ≤ rate) :
    0 < rate / steps := Nat.div_pos hr hs

end Weapon
