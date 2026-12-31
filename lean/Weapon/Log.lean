/-
  The chain of the audit log, modelled after `crates/weapon-core/src/chain.rs`. A line carries a number
  and the hash of the line before it; the writer and the check ask the same function what is due.

  Proved, for a hash that gives two different lines two different values:
  * a line that somebody noted by its hash fixes the lines it covers, which go back to the last break
    before it: of two logs that hold it, one has the lines that the other has. In a log without a break
    those are all numbered ones, so a line that is changed, removed or inserted before it is found;
  * a break hides no other: what follows a line is judged from that line alone;
  * what weapon writes is whole, and so is what anybody else writes in the same way: whoever can write
    the file can make a whole chain of any texts. Only a hash that was kept elsewhere tells the two apart.

  That no two lines have one hash is the assumption. SHA-256 has such pairs, and none is known. `ideal`
  is a hash without any, so the assumption can be met.

  Not modelled: a line that cannot be read, which the code joins to the line before it or, where there is
  none, to the first one after it; a log whose last line is too long to be found; two writers at once,
  which a lock of the file keeps apart; the salt; and what a line says, so neither which end belongs to
  which beginning nor an end that belongs to none. Tests in Rust hold those.
-/

namespace Weapon.Log

/-- A line: its number, none in a log from before the chain, the hash it carries, and the rest. -/
structure Line (Hash Text : Type) where
  n : Option Nat
  prev : Option Hash
  text : Text

variable {Hash Text : Type} [DecidableEq Hash]

/-- The number that is due after a line. -/
def due (last : Option (Line Hash Text)) : Nat := (last.bind (·.n)).getD 0 + 1

/-- What weapon writes after a line. -/
def next (hash : Line Hash Text → Hash) (last : Option (Line Hash Text)) (text : Text) :
    Line Hash Text :=
  { n := some (due last), prev := last.map hash, text }

/-- Whether a line may stand after another. One without a number stands only before the chain. -/
def follows (hash : Line Hash Text → Hash) (last : Option (Line Hash Text))
    (line : Line Hash Text) : Bool :=
  match line.n with
  | none => (last.bind (·.n)).isNone
  | some n => n = due last && line.prev = last.map hash

/-- The lines that do not go on from the one before them, by their places. The oldest line stands first,
as in the file. -/
def breaks (hash : Line Hash Text → Hash) (last : Option (Line Hash Text)) (at_ : Nat) :
    List (Line Hash Text) → List Nat
  | [] => []
  | line :: rest =>
    (if follows hash last line then [] else [at_]) ++ breaks hash (some line) (at_ + 1) rest

/-- The lines that the hash of the newest one covers, the newest first: back to a break, or to a line
without a number, which carries no hash. -/
def covered (hash : Line Hash Text → Hash) : List (Line Hash Text) → List (Line Hash Text)
  | [] => []
  | line :: older =>
    line :: if line.n.isSome && follows hash older.head? line then covered hash older else []

/-- Whether every line goes on from the one before it. Here the newest line stands first. -/
def whole (hash : Line Hash Text → Hash) : List (Line Hash Text) → Bool
  | [] => true
  | line :: older => follows hash older.head? line && whole hash older

/-- The lines of the chain, the newest first. What comes after them stands before the chain. -/
def chain (log : List (Line Hash Text)) : List (Line Hash Text) := log.takeWhile (·.n.isSome)

/-- Texts written one after another, the newest first. -/
def write (hash : Line Hash Text → Hash) (log : List (Line Hash Text)) (texts : List Text) :
    List (Line Hash Text) :=
  texts.foldl (fun log text => next hash log.head? text :: log) log

/-- The place of the first line with a noted hash, from 0. -/
def place (hash : Line Hash Text → Hash) (noted : Hash) (log : List (Line Hash Text)) : Option Nat :=
  log.findIdx? (hash · = noted)

/-- What the check answers of a noted hash: the place of the line and that of the first one it covers. -/
def held (hash : Line Hash Text → Hash) (noted : Hash) (log : List (Line Hash Text)) :
    Option (Nat × Nat) :=
  (place hash noted log).map fun at_ =>
    (at_, at_ + 1 - (covered hash (log.take (at_ + 1)).reverse).length)

/-- What `ideal` makes of a line: the line itself. -/
inductive Ideal (Text : Type) where
  | first (n : Option Nat) (text : Text)
  | after (n : Option Nat) (prev : Ideal Text) (text : Text)
deriving DecidableEq

/-- A hash that keeps the whole line. -/
def ideal (line : Line (Ideal Text) Text) : Ideal Text :=
  match line.prev with
  | none => .first line.n line.text
  | some prev => .after line.n prev line.text

/-- The assumption of the theorems below can be met. -/
theorem ideal_has_no_collision (a b : Line (Ideal Text) Text) (same : ideal a = ideal b) : a = b := by
  obtain ⟨an, ap, at_⟩ := a
  obtain ⟨bn, bp, bt⟩ := b
  cases ap <;> cases bp <;> simp_all [ideal]

omit [DecidableEq Hash] in
private theorem chain_cons (line : Line Hash Text) (older : List (Line Hash Text)) :
    chain (line :: older) = if line.n.isSome then line :: chain older else [] := by
  simp only [chain, List.takeWhile_cons]

private theorem linked {hash : Line Hash Text → Hash} {x : Line Hash Text}
    {older : List (Line Hash Text)} (w : whole hash (x :: older) = true) (n : x.n.isSome) :
    x.prev = older.head?.map hash ∧ whole hash older = true := by
  obtain ⟨n, hx⟩ := Option.isSome_iff_exists.mp n
  unfold whole follows at w
  rw [hx] at w
  simp only [Bool.and_eq_true, decide_eq_true_eq] at w
  exact ⟨w.1.2, w.2⟩

/-- Two whole logs that end in lines of one hash have the same chain. -/
theorem the_last_hash_fixes_the_chain (hash : Line Hash Text → Hash)
    (unique : ∀ a b, hash a = hash b → a = b) (a b : List (Line Hash Text)) (x y : Line Hash Text)
    (wa : whole hash (x :: a) = true) (wb : whole hash (y :: b) = true) (same : hash x = hash y) :
    chain (x :: a) = chain (y :: b) := by
  obtain rfl := unique _ _ same
  clear same
  induction a generalizing x b with
  | nil =>
    cases n : x.n.isSome with
    | false => simp [chain, n]
    | true =>
      have link := (linked wa n).1.symm.trans (linked wb n).1
      cases b with
      | nil => rfl
      | cons k b => simp at link
  | cons m a ih =>
    cases n : x.n.isSome with
    | false => simp [chain, n]
    | true =>
      have link := (linked wa n).1.symm.trans (linked wb n).1
      cases b with
      | nil => simp at link
      | cons k b =>
        simp only [List.head?_cons, Option.map_some, Option.some.injEq] at link
        obtain rfl := unique _ _ link
        have older := ih b m (linked wa n).2 (linked wb n).2
        rw [chain_cons, chain_cons (older := m :: b), older]

private theorem whole_of_append (hash : Line Hash Text → Hash) (newer older : List (Line Hash Text))
    (w : whole hash (newer ++ older) = true) : whole hash older = true := by
  induction newer with
  | nil => simpa using w
  | cons line newer ih =>
    simp only [List.cons_append, whole, Bool.and_eq_true] at w
    exact ih w.2

private theorem no_break_after (hash : Line Hash Text → Hash) (log older : List (Line Hash Text))
    (at_ : Nat) (w : whole hash older = true) :
    (breaks hash older.head? at_ log).isEmpty = whole hash (log.reverse ++ older) := by
  induction log generalizing older at_ with
  | nil => simp [breaks, w]
  | cons line rest ih =>
    simp only [breaks, List.reverse_cons, List.append_assoc, List.singleton_append]
    cases f : follows hash older.head? line with
    | true =>
      have := ih (line :: older) (at_ + 1) (by simp [whole, f, w])
      simpa using this
    | false =>
      cases h : whole hash (rest.reverse ++ line :: older) with
      | false => simp
      | true =>
        have := whole_of_append hash _ _ h
        simp [whole, f] at this

/-- The check, which reads forward, finds no break exactly in a whole log. -/
theorem no_break_is_whole (hash : Line Hash Text → Hash) (log : List (Line Hash Text)) :
    (breaks hash none 0 log).isEmpty = whole hash log.reverse := by
  simpa using no_break_after hash log [] 0 rfl

/-- The breaks after a line are those of a log that begins with it, whatever stands before. -/
theorem a_break_hides_no_other (hash : Line Hash Text → Hash) (log rest : List (Line Hash Text))
    (line : Line Hash Text) (last : Option (Line Hash Text)) (at_ : Nat) :
    breaks hash last at_ (log ++ line :: rest) =
      breaks hash last at_ (log ++ [line]) ++ breaks hash (some line) (at_ + log.length + 1) rest := by
  induction log generalizing last at_ with
  | nil => simp [breaks]
  | cons first log ih =>
    simp only [List.cons_append, breaks, List.append_assoc, List.length_cons]
    rw [ih, show at_ + 1 + log.length + 1 = at_ + (log.length + 1) + 1 by omega]

private theorem covered_cons (hash : Line Hash Text → Hash) (line : Line Hash Text)
    (older : List (Line Hash Text)) : covered hash (line :: older) =
      line :: if line.n.isSome && follows hash older.head? line then covered hash older else [] := rfl

/-- Two logs that both hold a noted hash have the same lines for as far back as it covers both. -/
theorem a_held_hash_fixes_what_it_covers (hash : Line Hash Text → Hash)
    (unique : ∀ a b, hash a = hash b → a = b) (a b : List (Line Hash Text)) (x y : Line Hash Text)
    (same : hash x = hash y) :
    covered hash (x :: a) <+: covered hash (y :: b) ∨
      covered hash (y :: b) <+: covered hash (x :: a) := by
  obtain rfl := unique _ _ same
  clear same
  induction a generalizing x b with
  | nil => exact .inl (by simp [covered])
  | cons m a ih =>
    cases b with
    | nil => exact .inr (by simp [covered])
    | cons k b =>
      rw [covered_cons (older := m :: a), covered_cons (older := k :: b)]
      cases fa : (x.n.isSome && follows hash (m :: a).head? x) with
      | false => exact .inl (by simp)
      | true =>
        cases fb : (x.n.isSome && follows hash (k :: b).head? x) with
        | false => exact .inr (by simp)
        | true =>
          simp only [Bool.and_eq_true] at fa fb
          obtain ⟨n, hn⟩ := Option.isSome_iff_exists.mp fa.1
          have la := fa.2
          have lb := fb.2
          unfold follows at la lb
          rw [hn] at la lb
          simp only [List.head?_cons, Option.map_some, Bool.and_eq_true] at la lb
          have link := (of_decide_eq_true la.2).symm.trans (of_decide_eq_true lb.2)
          simp only [Option.some.injEq] at link
          obtain rfl := unique _ _ link
          simpa using ih b m

/-- In a whole log a hash covers the whole chain before it. -/
theorem a_whole_chain_is_covered (hash : Line Hash Text → Hash) (log : List (Line Hash Text))
    (w : whole hash log = true) : chain log <+: covered hash log := by
  induction log with
  | nil => simp [chain, covered]
  | cons line older ih =>
    simp only [whole, Bool.and_eq_true] at w
    rw [chain_cons, covered]
    cases n : line.n.isSome with
    | false => simp
    | true => simpa [w.1] using ih w.2

omit [DecidableEq Hash] in
private theorem chain_of_numbered (log : List (Line Hash Text)) (all : ∀ l ∈ log, l.n.isSome) :
    chain log.reverse = log.reverse := by
  have all : ∀ l ∈ log.reverse, l.n.isSome := by simpa using all
  revert all
  induction log.reverse with
  | nil => simp [chain]
  | cons l rest ih =>
    intro all
    rw [chain_cons, all l (by simp), ih fun l h => all l (by simp [h])]
    rfl

/-- Other lines before the noted one are found, whatever they are. -/
theorem other_lines_before_it_are_found (hash : Line Hash Text → Hash)
    (unique : ∀ a b, hash a = hash b → a = b) (log other : List (Line Hash Text))
    (noted : Line Hash Text) (w : whole hash (log ++ [noted]).reverse = true)
    (n : noted.n.isSome) (all : ∀ l ∈ log, l.n.isSome) (allOther : ∀ l ∈ other, l.n.isSome)
    (differ : other ≠ log) : whole hash (other ++ [noted]).reverse = false := by
  cases h : whole hash (other ++ [noted]).reverse with
  | false => rfl
  | true =>
    simp only [List.reverse_append, List.reverse_singleton, List.singleton_append] at w h
    have same := the_last_hash_fixes_the_chain hash unique _ _ _ _ w h rfl
    simp only [chain_cons, n, ite_true, List.cons.injEq, true_and, chain_of_numbered log all,
      chain_of_numbered other allOther] at same
    exact absurd (List.reverse_inj.mp same).symm differ

/-- A changed line before the noted one is found. -/
theorem a_changed_line_is_found (hash : Line Hash Text → Hash)
    (unique : ∀ a b, hash a = hash b → a = b) (log : List (Line Hash Text))
    (noted line : Line Hash Text) (w : whole hash (log ++ [noted]).reverse = true)
    (n : noted.n.isSome) (all : ∀ l ∈ log, l.n.isSome) (i : Nat) (inside : i < log.length)
    (numbered : line.n.isSome) (differ : line ≠ log[i]) :
    whole hash (log.set i line ++ [noted]).reverse = false := by
  refine other_lines_before_it_are_found hash unique log _ noted w n all ?_ ?_
  · intro l h
    rcases List.mem_or_eq_of_mem_set h with h | rfl
    · exact all l h
    · exact numbered
  · intro same
    have : (log.set i line)[i]? = log[i]? := by rw [same]
    simp [inside] at this
    exact differ this

/-- A line removed before the noted one is found. -/
theorem a_removed_line_is_found (hash : Line Hash Text → Hash)
    (unique : ∀ a b, hash a = hash b → a = b) (log : List (Line Hash Text))
    (noted : Line Hash Text) (w : whole hash (log ++ [noted]).reverse = true)
    (n : noted.n.isSome) (all : ∀ l ∈ log, l.n.isSome) (i : Nat) (inside : i < log.length) :
    whole hash (log.eraseIdx i ++ [noted]).reverse = false := by
  refine other_lines_before_it_are_found hash unique log _ noted w n all ?_ ?_
  · exact fun l h => all l (List.mem_of_mem_eraseIdx h)
  · intro same
    have := congrArg List.length same
    rw [List.length_eraseIdx_of_lt inside] at this
    omega

/-- A line inserted before the noted one is found. -/
theorem an_inserted_line_is_found (hash : Line Hash Text → Hash)
    (unique : ∀ a b, hash a = hash b → a = b) (log : List (Line Hash Text))
    (noted line : Line Hash Text) (w : whole hash (log ++ [noted]).reverse = true)
    (n : noted.n.isSome) (all : ∀ l ∈ log, l.n.isSome) (i : Nat) (inside : i ≤ log.length)
    (numbered : line.n.isSome) :
    whole hash (log.insertIdx i line ++ [noted]).reverse = false := by
  refine other_lines_before_it_are_found hash unique log _ noted w n all ?_ ?_
  · intro l h
    rcases (List.mem_insertIdx inside).mp h with rfl | h
    · exact numbered
    · exact all l h
  · intro same
    have := congrArg List.length same
    rw [List.length_insertIdx_of_le_length inside] at this
    omega

/-- Any texts written in weapon's way make a whole log, whoever writes them. -/
theorem what_is_written_is_whole (hash : Line Hash Text → Hash) (log : List (Line Hash Text))
    (texts : List Text) (w : whole hash log = true) : whole hash (write hash log texts) = true := by
  induction texts generalizing log with
  | nil => simpa [write] using w
  | cons text texts ih =>
    exact ih (next hash log.head? text :: log) (by simp [whole, follows, next, w])

end Weapon.Log
