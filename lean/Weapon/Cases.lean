/-
  The review of a case and what several runs say together.

  `State::leads_to` in `crates/weapon-cases/src/item.rs` says where a review may lead, `together` in
  `outcome.rs` what the outcomes of several runs add up to, and `progress` in `pack.rs` when a case is at
  its end. The theorems say that nothing is verified that nobody authorized and carried out, that a
  judgement stays, that a part never becomes the whole, and that a case with a step left is not answered.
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

end Weapon.Cases
