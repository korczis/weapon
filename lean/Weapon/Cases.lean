/-
  The review of a case and what several runs say together.

  `State::leads_to` in `crates/weapon-cases/src/item.rs` says where a review may lead, `together` in
  `outcome.rs` what the outcomes of several runs add up to, and `progress` in `pack.rs` when a case is at
  its end. `Cite::excerpt` in `cite.rs` says whether the place that a statement cites is there, and
  `Cases::say` in `store.rs` that it is asked for each. The theorems say that nothing is verified that nobody authorized and carried out, that a
  judgement stays, that a part never becomes the whole, that a case with a step left is not answered, and
  that no statement is accepted whose place is missing.
  They say nothing about the truth of a document or of a review.
-/
import Weapon.Basic

namespace Weapon.Cases

inductive State where
  | draft | confirmed | undecided | rejected | reviewed | authorized
  | performed | verified | unverified | failed | cancelled
deriving Repr, DecidableEq

def State.all : List State :=
  [.draft, .confirmed, .undecided, .rejected, .reviewed, .authorized,
   .performed, .verified, .unverified, .failed, .cancelled]

/-- Where the review of a statement may lead. -/
def judges : State → State → Bool
  | .draft, .confirmed | .draft, .undecided | .draft, .rejected => true
  | .undecided, .confirmed | .undecided, .rejected => true
  | _, _ => false

/-- Where an action may go. -/
def moves : State → State → Bool
  | .draft, .reviewed | .draft, .rejected | .draft, .cancelled => true
  | .reviewed, .authorized | .reviewed, .rejected | .reviewed, .cancelled => true
  | .authorized, .performed | .authorized, .failed | .authorized, .cancelled => true
  | .performed, .verified | .performed, .unverified | .performed, .failed => true
  | .unverified, .verified | .unverified, .failed => true
  | _, _ => false

/-- Whether an action can have gone this way. The last state stands first, and the way begins as a draft. -/
def went : List State → Bool
  | [] => false
  | [s] => s == .draft
  | t :: s :: rest => moves s t && went (s :: rest)

/-- What holds of the past of every action, for the states that matter. -/
theorem what_went_before (been : List State) : ∀ s, went (s :: been) = true →
    (s = .authorized → State.reviewed ∈ been) ∧
    (s = .performed → State.authorized ∈ been) ∧
    (s = .unverified ∨ s = .verified → State.authorized ∈ been ∧ State.performed ∈ been) := by
  induction been with
  | nil => intro s h; cases s <;> simp_all [went]
  | cons p rest ih =>
    intro s h
    simp only [went, Bool.and_eq_true] at h
    have before := ih p h.2
    cases s <;> cases p <;> simp_all [moves]

/-- Whatever way an action went, a verified one was authorized and carried out before. -/
theorem verified_was_authorized_and_performed (been : List State) (h : went (.verified :: been) = true) :
    State.authorized ∈ been ∧ State.performed ∈ been := (what_went_before been _ h).2.2 (.inr rfl)

/-- And nothing is carried out that nobody authorized. -/
theorem performed_was_authorized (been : List State) (h : went (.performed :: been) = true) :
    State.authorized ∈ been := (what_went_before been _ h).2.1 rfl

/-- What was confirmed or rejected stays: a correction is another statement. -/
theorem a_judgement_stays (t : State) :
    judges .confirmed t = false ∧ judges .rejected t = false := by
  cases t <;> exact ⟨rfl, rfl⟩

/-- What a run says: whether it looked at all it was asked to, and whether it found something. -/
structure Outcome where
  whole : Bool
  found : Bool
deriving Repr, DecidableEq

/-- Several runs that answer one question. No run at all is not whole. -/
def together (all : List Outcome) : Outcome :=
  { whole := !all.isEmpty && all.all (·.whole), found := all.any (·.found) }

/-- One run that did not see everything is enough: the whole answer is a part. -/
theorem a_part_never_becomes_the_whole (all : List Outcome) (one : Outcome) (h : one ∈ all)
    (part : one.whole = false) : (together all).whole = false := by
  have : all.all (·.whole) = false := by
    rw [List.all_eq_false]
    exact ⟨one, h, by simp [part]⟩
  simp [together, this]

/-- "Nothing is there" is said only when every run looked at everything and found nothing. -/
theorem nothing_needs_all (all : List Outcome) (w : (together all).whole = true)
    (n : (together all).found = false) :
    all ≠ [] ∧ ∀ one ∈ all, one.whole = true ∧ one.found = false := by
  simp [together] at w n
  exact ⟨w.1, fun one h => ⟨w.2 one h, n one h⟩⟩

inductive End where
  | open | answered | cannotDecide
deriving Repr, DecidableEq

/-- What the end of a case depends on. -/
structure Stands where
  /-- Steps and registers of the service that are not done and not optional. -/
  left : Nat
  decided : Bool
  cannotDecide : Bool
  /-- Whether it says what is not known. -/
  asks : Bool
deriving Repr, DecidableEq

def ending (s : Stands) : End :=
  match s.cannotDecide, s.decided with
  | true, true => .open
  | true, false => if s.asks then .cannotDecide else .open
  | false, true => if s.left = 0 then .answered else .open
  | false, false => .open

/-- An answered case has a confirmed decision, no step left and no decision that says the opposite. -/
theorem answered_is_complete (s : Stands) (h : ending s = .answered) :
    s.decided = true ∧ s.cannotDecide = false ∧ s.left = 0 := by
  unfold ending at h
  split at h <;> simp_all
  split at h <;> simp_all

/-- "It cannot be decided" always comes with the question that is left. -/
theorem undecided_says_why (s : Stands) (h : ending s = .cannotDecide) :
    s.cannotDecide = true ∧ s.asks = true := by
  unfold ending at h
  split at h <;> simp_all
  · split at h <;> simp_all

/-- An artifact of a case, as far as a citation depends on it. -/
structure Artifact where
  /-- Whether its bytes are still those that were put in. -/
  intact : Bool
  text : Bool
  /-- Its lines, and for each whether anything but blanks stands there. -/
  lines : List Bool
  pages : List Bool
deriving Repr, DecidableEq

inductive Place where
  | whole
  /-- Both ends included. -/
  | lines (first last : Nat)
  | page (n : Nat)
deriving Repr, DecidableEq

structure Cite where
  /-- The number of the artifact. The first one of a case has the number 1. -/
  artifact : Nat
  place : Place
deriving Repr, DecidableEq

/-- What has a number that counts from 1. Nought names nothing. -/
def numbered {α : Type} (all : List α) : Nat → Option α
  | 0 => none
  | n + 1 => all[n]?

/-- Whether something stands at a place of an artifact. -/
def holds (a : Artifact) : Place → Bool
  | .whole => a.intact
  | .lines first last =>
    a.intact && a.text && (1 ≤ first && first ≤ last && last ≤ a.lines.length) &&
      ((a.lines.drop (first - 1)).take (last + 1 - first)).any id
  | .page n => a.intact && a.text && numbered a.pages n == some true

def stands (case : List Artifact) (c : Cite) : Bool :=
  (numbered case c.artifact).any (holds · c.place)

/-- Whether a statement may enter a case. Some kinds need a place that supports them. -/
def accepted (case : List Artifact) (needs : Bool) (supports contradicts : List Cite) : Bool :=
  !(needs && supports.isEmpty) && (supports ++ contradicts).all (stands case)

theorem numbered_there {α : Type} (all : List α) (n : Nat) (low : 1 ≤ n) (high : n ≤ all.length) :
    (numbered all n).isSome := by
  cases n with
  | zero => omega
  | succ n =>
    have inside : n < all.length := by omega
    simp [numbered, inside]

/-- Each place that an accepted statement cites is in an artifact of the case that is still what was put in:
every line from the first to the last, or a page with something on it. -/
theorem accepted_cites_what_is_there (case : List Artifact) (needs : Bool) (supports contradicts : List Cite)
    (h : accepted case needs supports contradicts = true) (c : Cite) (cited : c ∈ supports ++ contradicts) :
    ∃ a, numbered case c.artifact = some a ∧ a.intact = true ∧
      (∀ first last, c.place = .lines first last →
        ∀ n, first ≤ n → n ≤ last → (numbered a.lines n).isSome) ∧
      (∀ n, c.place = .page n → numbered a.pages n = some true) := by
  simp only [accepted, Bool.and_eq_true, List.all_eq_true] at h
  have there := h.2 c cited
  simp only [stands, Option.any_eq_true] at there
  obtain ⟨a, found, good⟩ := there
  refine ⟨a, found, ?_, ?_, ?_⟩
  · cases p : c.place <;> simp_all [holds]
  · intro first last p n low high
    simp only [p, holds, Bool.and_eq_true, decide_eq_true_eq] at good
    exact numbered_there a.lines n (by omega) (by omega)
  · intro n p
    simp only [p, holds, Bool.and_eq_true, beq_iff_eq] at good
    exact good.2

/-- One line that is missing is enough to refuse the statement, whatever else it cites. -/
theorem a_missing_line_refuses (case : List Artifact) (needs : Bool) (supports contradicts : List Cite)
    (c : Cite) (cited : c ∈ supports ++ contradicts) (first last n : Nat) (place : c.place = .lines first last)
    (low : first ≤ n) (high : n ≤ last)
    (gone : ∀ a, numbered case c.artifact = some a → numbered a.lines n = none) :
    accepted case needs supports contradicts = false := by
  rw [Bool.eq_false_iff]
  intro h
  obtain ⟨a, found, _, lines, _⟩ := accepted_cites_what_is_there case needs supports contradicts h c cited
  have := lines first last place n low high
  simp [gone a found] at this

/-- An artifact that is missing or changed refuses every statement that cites it, also one that cites the whole. -/
theorem a_missing_artifact_refuses (case : List Artifact) (needs : Bool) (supports contradicts : List Cite)
    (c : Cite) (cited : c ∈ supports ++ contradicts)
    (gone : ∀ a, numbered case c.artifact = some a → a.intact = false) :
    accepted case needs supports contradicts = false := by
  rw [Bool.eq_false_iff]
  intro h
  obtain ⟨a, found, intact, _⟩ := accepted_cites_what_is_there case needs supports contradicts h c cited
  simp [gone a found] at intact

end Weapon.Cases
