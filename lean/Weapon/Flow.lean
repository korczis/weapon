/-
  How the hosts that one scanner found reach the next one, modelled after `Line` in
  `crates/weapon-flow/src/steps.rs`.

  A step hears of hosts in any order and any number of times, from a scanner that may be wrong or
  lied to. It takes some of those that wait whenever it is idle. We prove for every such history
  that only hosts inside what was asked for are ever in a batch, that none is taken twice, and that
  none is forgotten once nothing waits.

  The rate of a job is decided when it starts, and the first step gets its range in slices. We prove
  for every history of starts and ends that the open jobs together never have more than the rate that
  was asked for, that no job starts with nothing, and that the slices hold every address that was
  asked for once and no excluded one.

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

/-! ## The rate of each job (`lent`) -/

/-- What counts of a step when a job starts: the rate of its open job, 0 without one, and whether work
    waits for it. -/
structure Uses where
  rate : Nat
  waits : Bool

/-- The rates of all open jobs together. -/
def inUse (steps : List Uses) : Nat := (steps.map (·.rate)).sum

/-- The steps that could start a job now. -/
def could (steps : List Uses) : Nat := (steps.filter fun s => s.rate == 0 && s.waits).length

/-- The rate of a job that starts now: what is free without the shares of the other steps that could
    start, and at least a share. 0 when it has to wait, and also when the rate is not enough for a share
    of 1, which the plan of a flow refuses. -/
def lent (rate : Nat) (steps : List Uses) : Nat :=
  let share := rate / steps.length
  let free := rate - inUse steps
  if share = 0 ∨ free < share then 0 else max share (free - share * (could steps - 1))

/-- What can happen to the steps of a flow. A job that was lost sight of has no `ends`. -/
inductive Turns
  /-- Work waits for a step, or none does any more. -/
  | work (step : Nat) (waits : Bool)
  /-- A step that has work and no open job asks for a start. -/
  | starts (step : Nat)
  /-- The end of its job was read. -/
  | ends (step : Nat)

/-- One thing happens. -/
def turn (rate : Nat) (steps : List Uses) : Turns → List Uses
  | .work n waits => match steps[n]? with
    | some s => steps.set n { s with waits }
    | none => steps
  | .starts n => match steps[n]? with
    | some s => if s.rate = 0 ∧ s.waits = true then steps.set n { s with rate := lent rate steps } else steps
    | none => steps
  | .ends n => match steps[n]? with
    | some s => steps.set n { s with rate := 0 }
    | none => steps

/-- A whole history of a flow with so many steps, from one in which nothing has happened. -/
def turns (rate count : Nat) (all : List Turns) : List Uses :=
  all.foldl (turn rate) (List.replicate count ⟨0, false⟩)

/-- One step changes, and the sum changes by as much. -/
theorem inUse_set (steps : List Uses) (n : Nat) (s t : Uses) (h : steps[n]? = some s) :
    inUse (steps.set n t) + s.rate = inUse steps + t.rate := by
  induction steps generalizing n with
  | nil => simp at h
  | cons a more ih =>
    cases n with
    | zero =>
      simp only [List.getElem?_cons_zero, Option.some.injEq] at h
      subst h
      simp only [inUse, List.set_cons_zero, List.map_cons, List.sum_cons]
      omega
    | succ n =>
      have := ih n (by simpa using h)
      simp only [inUse, List.set_cons_succ, List.map_cons, List.sum_cons] at *
      omega

/-- A job gets no more than is free. -/
theorem lent_fits (rate : Nat) (steps : List Uses) : lent rate steps ≤ rate - inUse steps := by
  simp only [lent]
  split
  · exact Nat.zero_le _
  · next hf =>
    exact Nat.max_le.mpr ⟨Nat.le_of_not_lt fun less => hf (Or.inr less), Nat.sub_le _ _⟩

theorem turn_keeps (rate : Nat) (steps : List Uses) (h : Turns) (ok : inUse steps ≤ rate) :
    inUse (turn rate steps h) ≤ rate := by
  cases h with
  | work n waits =>
    simp only [turn]
    split
    · next s hs => have := inUse_set steps n s { s with waits } hs; simp only at this; omega
    · exact ok
  | ends n =>
    simp only [turn]
    split
    · next s hs => have := inUse_set steps n s { s with rate := 0 } hs; simp only at this; omega
    · exact ok
  | starts n =>
    simp only [turn]
    split
    · next s hs =>
      split
      · next hw =>
        have := inUse_set steps n s { s with rate := lent rate steps } hs
        have := lent_fits rate steps
        simp only at *
        omega
      · exact ok
    · exact ok

/-- Whatever started and ended, and in which order: the open jobs together never have more than the
    rate that was asked for. Every moment of a flow is the end of such a history. -/
theorem rate_is_kept (rate count : Nat) (all : List Turns) : inUse (turns rate count all) ≤ rate := by
  have fold : ∀ (all : List Turns) (steps : List Uses), inUse steps ≤ rate →
      inUse (all.foldl (turn rate) steps) ≤ rate := by
    intro all
    induction all with
    | nil => intro steps ok; exact ok
    | cons h more ih => intro steps ok; exact ih _ (turn_keeps rate steps h ok)
  exact fold all _ (by simp [inUse])

/-- A job that starts has at least the share of its step, so it is never told a rate of 0, which a
    scanner could read as no limit. -/
theorem start_has_a_share (rate : Nat) (steps : List Uses) (h : lent rate steps ≠ 0) :
    0 < rate / steps.length ∧ rate / steps.length ≤ lent rate steps := by
  simp only [lent] at *
  split at h
  · exact absurd rfl h
  · next hf => rw [ite_eq_right hf]; exact ⟨Nat.pos_of_ne_zero fun e => hf (Or.inl e), Nat.le_max_left _ _⟩

/-- While no job is open, one can start, so the steps never wait for each other. -/
theorem idle_can_start (rate : Nat) (steps : List Uses) (hs : 0 < steps.length)
    (hr : steps.length ≤ rate) (none : inUse steps = 0) : 0 < lent rate steps := by
  have share : 0 < rate / steps.length := Nat.div_pos hr hs
  have less : rate / steps.length ≤ rate := Nat.div_le_self _ _
  simp only [lent, none, Nat.sub_zero]
  rw [ite_eq_right (by omega)]
  exact Nat.lt_of_lt_of_le share (Nat.le_max_left _ _)

/-- A step that is the only one with work, while nothing runs, gets the whole rate. -/
theorem alone_has_all (rate : Nat) (steps : List Uses) (hs : 0 < steps.length)
    (hr : steps.length ≤ rate) (none : inUse steps = 0) (one : could steps = 1) :
    lent rate steps = rate := by
  have share : 0 < rate / steps.length := Nat.div_pos hr hs
  have less : rate / steps.length ≤ rate := Nat.div_le_self _ _
  simp only [lent, none, one, Nat.sub_zero, Nat.sub_self, Nat.mul_zero]
  rw [ite_eq_right (by omega)]
  omega

/-! ## The slices of the first step (`Ahead`, `slice`) -/

/-- The addresses of some ranges, in order. -/
def addresses (rs : List Range) : List Nat := rs.flatMap fun r => List.range' r.1 (r.2 + 1 - r.1)

/-- How many ranges a program takes on its command line. -/
def mostRanges : Nat := 256

/-- The first addresses of some ranges, at most `most` of them in at most `many` ranges, and what is
    left. -/
def part (most many : Nat) : List Range → List Range × List Range
  | [] => ([], [])
  | r :: more =>
    if most = 0 ∨ many = 0 then ([], r :: more)
    else if r.2 + 1 - r.1 ≤ most then
      let (now, left) := part (most - (r.2 + 1 - r.1)) (many - 1) more
      (r :: now, left)
    else ([(r.1, r.1 + most - 1)], (r.1 + most, r.2) :: more)

/-- How many of those that wait a job takes, which looks at so many ports of each: what a minute at its
    rate is enough for, and all of them when less than that would be left. -/
def slice (waiting ports rate : Nat) : Nat :=
  let minute := max 1 ((rate * 60 + ports - 1) / ports)
  if waiting / 2 < minute then waiting else minute

/-- The jobs of a first step that are given such rates one after another, and what is left. -/
def slices (ports : Nat) : List Nat → List Range → List (List Range) × List Range
  | [], rs => ([], rs)
  | rate :: rates, rs =>
    let (now, left) := part (slice (addresses rs).length ports rate) mostRanges rs
    let (more, left) := slices ports rates left
    (now :: more, left)

/-- Cutting a part off loses no address, adds none and keeps their order. -/
theorem part_keeps (most many : Nat) (rs : List Range) :
    addresses (part most many rs).1 ++ addresses (part most many rs).2 = addresses rs := by
  induction rs generalizing most many with
  | nil => simp [part, addresses]
  | cons r more ih =>
    unfold part
    split
    · simp [addresses]
    · split
      · have := ih (most - (r.2 + 1 - r.1)) (many - 1)
        simp only [addresses, List.flatMap_cons, List.append_assoc] at *
        rw [this]
      · next h0 h1 =>
        simp only [addresses, List.flatMap_cons, List.flatMap_nil, List.append_nil]
        rw [← List.append_assoc]
        congr 1
        have a : r.1 + most - 1 + 1 - r.1 = most := by omega
        have b : r.2 + 1 - r.1 = most + (r.2 + 1 - (r.1 + most)) := by omega
        rw [a, b, ← List.range'_append_1]

/-- The slices in their order, and after them what is left, are the addresses that were there. -/
theorem slices_keep (ports : Nat) (rates : List Nat) (rs : List Range) :
    (slices ports rates rs).1.flatMap addresses ++ addresses (slices ports rates rs).2 =
      addresses rs := by
  induction rates generalizing rs with
  | nil => simp [slices]
  | cons rate more ih =>
    simp only [slices, List.flatMap_cons, List.append_assoc]
    rw [ih]
    exact part_keeps _ _ rs

theorem mem_addresses (rs : List Range) (x : Nat) : x ∈ addresses rs ↔ among rs x := by
  simp only [addresses, List.mem_flatMap, List.mem_range'_1, among, holds]
  constructor
  · rintro ⟨r, hr, h⟩; exact ⟨r, hr, by omega⟩
  · rintro ⟨r, hr, h⟩; exact ⟨r, hr, by omega⟩

/-- Ranges of which each ends before the next one begins hold no address twice. -/
theorem apart_once (rs : List Range) (h : rs.Pairwise fun a b => a.2 < b.1) : (addresses rs).Nodup := by
  induction rs with
  | nil => simp [addresses]
  | cons r more ih =>
    have ⟨first, rest⟩ := List.pairwise_cons.mp h
    have tail := ih rest
    simp only [addresses, List.flatMap_cons] at *
    refine List.nodup_append.mpr ⟨List.nodup_range', tail, ?_⟩
    intro a ha b hb hab
    subst hab
    obtain ⟨s, hs, inside⟩ := (mem_addresses more a).mp hb
    have := first s hs
    have := List.mem_range'_1.mp ha
    simp only [holds] at inside
    omega

/-- Cutting an exclusion out leaves the ranges apart. An exclusion that ends before it begins is none that
    the code can read. -/
theorem cut_apart (rs : List Range) (h : Range) (hh : h.1 ≤ h.2)
    (ok : rs.Pairwise fun a b => a.2 < b.1) :
    (rs.flatMap (cut · h)).Pairwise fun a b => a.2 < b.1 := by
  have inside : ∀ r : Range, ∀ p ∈ cut r h, r.1 ≤ p.1 ∧ p.2 ≤ r.2 := by
    intro r p hp
    unfold cut at hp
    split at hp
    · simp only [List.mem_singleton] at hp; subst hp; simp
    · rcases List.mem_append.mp hp with hp | hp <;> split at hp <;> simp at hp <;> subst hp <;>
        simp only <;> omega
  refine List.pairwise_flatMap.mpr ⟨?_, ok.imp ?_⟩
  · intro r _
    unfold cut
    split
    · simp
    · split <;> split <;> simp <;> omega
  · intro a b hab p hp q hq
    have := inside a p hp
    have := inside b q hq
    omega

theorem without_apart (holes rs : List Range) (hh : ∀ h ∈ holes, h.1 ≤ h.2)
    (ok : rs.Pairwise fun a b => a.2 < b.1) :
    (without rs holes).Pairwise fun a b => a.2 < b.1 := by
  induction holes generalizing rs with
  | nil => exact ok
  | cons h more ih =>
    exact ih _ (fun g hg => hh g (List.mem_cons_of_mem h hg)) (cut_apart rs h (hh h (by simp)) ok)

/-- No address is in two slices, or twice in one. -/
theorem no_address_twice (ports : Nat) (rates : List Nat) (targets holes : List Range)
    (ok : targets.Pairwise fun a b => a.2 < b.1) (hh : ∀ h ∈ holes, h.1 ≤ h.2) :
    ((slices ports rates (without targets holes)).1.flatMap addresses).Nodup := by
  have all := apart_once _ (without_apart holes targets hh ok)
  rw [← slices_keep ports rates] at all
  exact (List.nodup_append.mp all).1

/-- Once nothing is left, the slices hold an address exactly when it was asked for and not excluded. -/
theorem slices_hold_all (ports : Nat) (rates : List Nat) (targets holes : List Range)
    (done : (slices ports rates (without targets holes)).2 = []) (x : Nat) :
    (∃ job ∈ (slices ports rates (without targets holes)).1, among job x) ↔
      allowed targets holes x := by
  have all := slices_keep ports rates (without targets holes)
  rw [done] at all
  simp only [addresses, List.flatMap_nil, List.append_nil] at all
  rw [allowed, ← without_exact, ← mem_addresses, addresses, ← all, List.mem_flatMap]
  constructor
  · rintro ⟨job, hj, hx⟩; exact ⟨job, hj, (mem_addresses job x).mpr hx⟩
  · rintro ⟨job, hj, hx⟩; exact ⟨job, hj, (mem_addresses job x).mp hx⟩

/-- Also before that, no slice holds an address that was not asked for, or an excluded one. -/
theorem slice_stays_inside (ports : Nat) (rates : List Nat) (targets holes job : List Range)
    (hj : job ∈ (slices ports rates (without targets holes)).1) (x : Nat) (hx : among job x) :
    allowed targets holes x := by
  rw [allowed, ← without_exact, ← mem_addresses, ← slices_keep ports rates]
  exact List.mem_append_left _ (List.mem_flatMap.mpr ⟨job, hj, (mem_addresses job x).mpr hx⟩)

/-- A slice takes something as long as something waits, never more than that, and is at least a minute of
    work unless it is all that waits. -/
theorem slice_goes_on (waiting ports rate : Nat) (hw : 0 < waiting) (hp : 0 < ports) :
    0 < slice waiting ports rate ∧ slice waiting ports rate ≤ waiting ∧
      (slice waiting ports rate = waiting ∨ rate * 60 ≤ slice waiting ports rate * ports) := by
  have enough : rate * 60 ≤ (rate * 60 + ports - 1) / ports * ports := by
    have whole := Nat.div_add_mod (rate * 60 + ports - 1) ports
    have := Nat.mod_lt (rate * 60 + ports - 1) hp
    rw [Nat.mul_comm ports] at whole
    omega
  have more : (rate * 60 + ports - 1) / ports * ports ≤
      max 1 ((rate * 60 + ports - 1) / ports) * ports :=
    Nat.mul_le_mul_right _ (Nat.le_max_right _ _)
  simp only [slice]
  split
  · exact ⟨hw, Nat.le_refl _, Or.inl rfl⟩
  · exact ⟨by omega, by omega, Or.inr (Nat.le_trans enough more)⟩

/-- A share is never zero, which a scanner could read as no limit, when the rate is at least the
    number of steps. -/
theorem share_is_positive (rate steps : Nat) (hs : 0 < steps) (hr : steps ≤ rate) :
    0 < rate / steps := Nat.div_pos hr hs

end Weapon
