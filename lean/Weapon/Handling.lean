/-
  What may be entered of the material of a case, and in which order.

  `takes` is `handling_to_add` in `crates/weapon-cases/src/case.rs` with the look at the bytes in `handle` of
  `store.rs`. The model keeps what decides: the act, which facts are given, the handover that a receipt names,
  and whether the bytes still have their hashes. Who did it, when and why is the word of the one who entered
  it, and nothing here says that it is true.
-/
import Weapon.Basic

namespace Weapon.Handling

inductive Act where
  | verified | copied | exported | handedOver | receiptConfirmed | retentionChanged | copyDisposed
deriving Repr, DecidableEq

structure Entry where
  act : Act
  /-- Whether it says who got the material. -/
  to : Bool
  /-- The handover that it confirms, by its number. The first entry has the number 1. -/
  of : Option Nat
  /-- Whether it gives a number of days. -/
  days : Bool
  /-- Whether the bytes had their hashes at that time. -/
  intact : Bool
deriving Repr, DecidableEq

/-- Each fact belongs to one act, and that act needs it. -/
def fits (e : Entry) : Bool :=
  e.to == (e.act == .handedOver) && e.of.isSome == (e.act == .receiptConfirmed) &&
    e.days == (e.act == .retentionChanged)

/-- Whether the entry with this number is a handover. The oldest stands first. -/
def handed (past : List Entry) : Nat → Bool
  | 0 => false
  | n + 1 => past[n]?.any (·.act == .handedOver)

def takes (past : List Entry) (e : Entry) : Bool :=
  fits e && e.of.all (handed past) && (e.act != .verified || e.intact)

/-- The entries after one more was asked for. -/
def enter (past : List Entry) (e : Entry) : List Entry := if takes past e then past ++ [e] else past

/-- What holds of an entry at this place: a handover that it confirms stands before it. -/
def Sound (log : List Entry) (place : Nat) (e : Entry) : Prop :=
  (e.act = .verified → e.intact = true) ∧ (e.act = .handedOver → e.to = true) ∧
  (e.act = .receiptConfirmed →
    ∃ (before : Nat) (given : Entry), before < place ∧ e.of = some (before + 1) ∧ log[before]? = some given ∧
      given.act = .handedOver)

theorem enter_sound (past : List Entry) (e : Entry)
    (h : ∀ (place : Nat) (x : Entry), past[place]? = some x → Sound past place x) :
    ∀ (place : Nat) (x : Entry), (enter past e)[place]? = some x → Sound (enter past e) place x := by
  unfold enter
  split
  case isFalse => exact h
  case isTrue ok =>
    have further : ∀ (before : Nat) (given : Entry), past[before]? = some given → (past ++ [e])[before]? = some given := by
      intro before given at_
      have short := (List.getElem?_eq_some_iff.mp at_).1
      rw [List.getElem?_append_left short, at_]
    intro place x at_
    by_cases old : place < past.length
    · rw [List.getElem?_append_left old] at at_
      obtain ⟨verified, named, receipt⟩ := h place x at_
      refine ⟨verified, named, fun is => ?_⟩
      obtain ⟨before, given, first, of, there, act⟩ := receipt is
      exact ⟨before, given, first, of, further _ _ there, act⟩
    · have short := (List.getElem?_eq_some_iff.mp at_).1
      simp only [List.length_append, List.length_singleton] at short
      have last : place = past.length := by omega
      subst last
      simp only [List.getElem?_concat_length, Option.some.injEq] at at_
      subst at_
      simp only [takes, fits, Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true, bne_iff_ne, ne_eq] at ok
      obtain ⟨⟨⟨⟨named, has⟩, _⟩, handover⟩, bytes⟩ := ok
      refine ⟨fun is => bytes.resolve_left (· is), fun is => by simp [named, is], fun is => ?_⟩
      rw [is] at has
      obtain ⟨n, of⟩ := Option.isSome_iff_exists.mp has
      rw [of] at handover
      cases n with
      | zero => simp [handed] at handover
      | succ before =>
        simp only [Option.all_some, handed, Option.any_eq_true, beq_iff_eq] at handover
        obtain ⟨given, there, act⟩ := handover
        exact ⟨before, given, (List.getElem?_eq_some_iff.mp there).1, of, further _ _ there, act⟩

/-- Whatever is asked for and in whatever order, each entry of a case is sound. -/
theorem every_entry_is_sound (all : List Entry) :
    ∀ (place : Nat) (x : Entry), (all.foldl enter [])[place]? = some x → Sound (all.foldl enter []) place x := by
  suffices ∀ past : List Entry, (∀ (place : Nat) (x : Entry), past[place]? = some x → Sound past place x) →
      ∀ (place : Nat) (x : Entry), (all.foldl enter past)[place]? = some x → Sound (all.foldl enter past) place x from
    this [] (by simp)
  induction all with
  | nil => exact fun _ h => h
  | cons e rest ih => exact fun past h => ih _ (enter_sound past e h)

/-- So a receipt never stands in a case before the handover that it confirms. -/
theorem a_receipt_follows_its_handover (all : List Entry) (place : Nat) (e : Entry)
    (here : (all.foldl enter [])[place]? = some e) (is : e.act = .receiptConfirmed) :
    ∃ (before : Nat) (given : Entry), before < place ∧ e.of = some (before + 1) ∧
      (all.foldl enter [])[before]? = some given ∧ given.act = .handedOver :=
  (every_entry_is_sound all place e here).2.2 is

/-- And nothing that was entered is changed or lost by what comes after it. -/
theorem nothing_entered_is_lost (past all : List Entry) : past <+: all.foldl enter past := by
  induction all generalizing past with
  | nil => exact List.prefix_refl past
  | cons e rest ih =>
    refine List.IsPrefix.trans ?_ (ih (enter past e))
    unfold enter
    split
    · exact List.prefix_append past [e]
    · exact List.prefix_refl past

end Weapon.Handling
