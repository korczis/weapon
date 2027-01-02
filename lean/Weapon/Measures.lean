/-
  When a measure on a device may be sent, and when it may be sent once more.

  `leadsTo` and `mayRepeat` are the functions of `Stage` in `crates/weapon-cases/src/measure.rs`; `permits` is the
  decision of `Case::permits` in `crates/weapon-cases/src/case.rs`, which is asked again while the case is locked and
  before anything is sent. That a system says the truth about its devices is assumed and proved nowhere here, and so
  is that `failed` and `absent` mean that nothing happened.
-/
import Weapon.Basic

namespace Weapon.Measures

inductive Stage where
  | notKnown | absent | accepted | confirmed | failed
deriving Repr, DecidableEq

def Stage.leadsTo : Stage → Stage → Bool
  | .notKnown, _ => true
  | .accepted, to => to != .absent
  | _, _ => false

def Stage.mayRepeat : Stage → Bool
  | .absent | .failed => true
  | _ => false

/-- Who authorized a measure and who starts it: whether each showed a token of their own as a person, and whether they
    are two. -/
structure Hands where
  authorized : Bool
  permitted : Bool
  starts : Bool
  two : Bool
deriving Repr, DecidableEq

/-- An order: what is known of it, and whether the system once named it. -/
structure Sent where
  stage : Stage
  named : Bool
deriving Repr, DecidableEq

/-- An order that the system named did arrive there, so nobody says later that it did not. -/
def Sent.hears (s : Sent) (to : Stage) : Sent :=
  if s.stage.leadsTo to && !(s.named && to == .absent) then ⟨to, s.named || to == .accepted⟩ else s

/-- `sent` holds each order of one action, the newest first. -/
def permits (h : Hands) (sent : List Sent) : Bool :=
  h.authorized && h.permitted && h.starts && h.two && (sent.head?.map (·.stage.mayRepeat)).getD true

/-- What may happen to the orders of an action: somebody asks for it to be sent, or the system says something of the
    newest one. Before any word its stage is not known, because the answer may have been lost. -/
inductive Happens where
  | ask (h : Hands)
  | told (to : Stage)
deriving Repr

def step (sent : List Sent) : Happens → List Sent
  | .ask h => if permits h sent then ⟨.notKnown, false⟩ :: sent else sent
  | .told to => match sent with
    | [] => []
    | now :: older => now.hears to :: older

def run (all : List Happens) : List Sent := all.foldl step []

/-- Nothing is sent without two persons, each with a token of their own, and without an authorization. -/
theorem two_persons_send (h : Hands) (sent : List Sent) (p : permits h sent = true) :
    h.authorized = true ∧ h.permitted = true ∧ h.starts = true ∧ h.two = true := by
  simp only [permits, Bool.and_eq_true] at p
  exact ⟨p.1.1.1.1, p.1.1.1.2, p.1.1.2, p.1.2⟩

/-- What is not known, accepted or confirmed is not sent again, whoever asks. -/
theorem no_blind_repeat (h : Hands) (now : Sent) (older : List Sent) (n : now.stage.mayRepeat = false) :
    permits h (now :: older) = false := by
  simp [permits, n]

/-- A system that accepted a measure is never said not to have got it, whatever it says in between. -/
theorem accepted_was_there (older : List Stage) (s : Sent) (n : s.named = true) (a : s.stage ≠ .absent) :
    (older.foldl Sent.hears s).stage ≠ .absent := by
  induction older generalizing s with
  | nil => exact a
  | cons to rest ih =>
    simp only [List.foldl_cons]
    by_cases c : (s.stage.leadsTo to && !(s.named && to == .absent)) = true
    · have e : s.hears to = ⟨to, s.named || to == .accepted⟩ := ite_eq_left c
      rw [e]
      apply ih
      · simp [n]
      · intro h
        simp only [n, Bool.true_and, Bool.and_eq_true, Bool.not_eq_true'] at c
        have l := c.2
        simp only at h
        simp [h] at l
    · have e : s.hears to = s := ite_eq_right c
      rw [e]
      exact ih s n a

/-- What ended stays. -/
theorem an_end_stays (now to : Stage) (h : now = .absent ∨ now = .confirmed ∨ now = .failed) :
    now.leadsTo to = false := by
  rcases h with h | h | h <;> subst h <;> rfl

theorem step_keeps (sent : List Sent) (e : Happens) (h : ∀ s ∈ sent.tail, s.stage.mayRepeat = true) :
    ∀ s ∈ (step sent e).tail, s.stage.mayRepeat = true := by
  cases sent with
  | nil =>
    cases e with
    | ask hands => by_cases p : permits hands [] = true <;> simp [step, p]
    | told to => simp [step]
  | cons now older =>
    cases e with
    | ask hands =>
      by_cases p : permits hands (now :: older) = true
      · have r : now.stage.mayRepeat = true := by
          simp only [permits, Bool.and_eq_true] at p
          simpa using p.2
        intro s hs
        simp only [step, p, ite_true, List.tail_cons, List.mem_cons] at hs
        rcases hs with hs | hs
        · exact hs ▸ r
        · exact h s hs
      · simpa [step, p] using h
    | told to =>
      simpa [step] using h

theorem fold_keeps (all : List Happens) (sent : List Sent) (h : ∀ s ∈ sent.tail, s.stage.mayRepeat = true) :
    ∀ s ∈ (all.foldl step sent).tail, s.stage.mayRepeat = true := by
  induction all generalizing sent with
  | nil => exact h
  | cons e rest ih => exact ih (step sent e) (step_keeps sent e h)

/-- However often somebody asks and whatever the system says: of all the orders of an action, only the newest may have
    done anything. Each older one failed or never arrived. -/
theorem at_most_one_may_have_happened (all : List Happens) : ∀ s ∈ (run all).tail, s.stage.mayRepeat = true :=
  fold_keeps all [] (by simp)

end Weapon.Measures
