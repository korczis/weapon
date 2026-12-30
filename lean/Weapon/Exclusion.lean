/-
  What a local scanner such as nmap is pointed at, modelled after `without` and `blocks` in
  `crates/weapon-arsenal/src/target.rs`.

  nmap gets networks on its command line and no list of exceptions, so the excluded addresses
  are cut out of the target first, and what is left is written as networks. We prove that both
  steps are exact: an address is in a network that nmap gets if and only if it is in the target
  and in no excluded range.

  Lean proves the model. A test in `target.rs` compares the Rust code with the same statement for
  every target and every pair of exclusions of a small address space.
-/
import Weapon.Egress

namespace Weapon

/-- An address lies in one of these ranges. -/
def among (rs : List Range) (x : Nat) : Prop := ∃ r ∈ rs, holds r x

/-- What one excluded range `h` leaves of `r`: nothing, one piece or two. -/
def cut (r h : Range) : List Range :=
  if h.2 < r.1 ∨ r.2 < h.1 then [r]
  else (if r.1 < h.1 then [(r.1, h.1 - 1)] else []) ++
       (if h.2 < r.2 then [(h.2 + 1, r.2)] else [])

/-- What all excluded ranges leave. -/
def without (rs : List Range) : List Range → List Range
  | [] => rs
  | h :: more => without (rs.flatMap (cut · h)) more

/-- One cut takes away the addresses of the excluded range and no other. -/
theorem cut_exact (r h : Range) (x : Nat) :
    among (cut r h) x ↔ holds r x ∧ ¬ holds h x := by
  unfold cut among holds
  by_cases h0 : h.2 < r.1 ∨ r.2 < h.1
  · simp [h0]; omega
  · by_cases h1 : r.1 < h.1 <;> by_cases h2 : h.2 < r.2 <;> simp [h0, h1, h2] <;> omega

/-- The same for several ranges. -/
theorem cut_all_exact (rs : List Range) (h : Range) (x : Nat) :
    among (rs.flatMap (cut · h)) x ↔ among rs x ∧ ¬ holds h x := by
  constructor
  · rintro ⟨p, hp, hx⟩
    obtain ⟨r, hr, hpr⟩ := List.mem_flatMap.mp hp
    have := (cut_exact r h x).mp ⟨p, hpr, hx⟩
    exact ⟨⟨r, hr, this.1⟩, this.2⟩
  · rintro ⟨⟨r, hr, hx⟩, hn⟩
    obtain ⟨p, hp, hpx⟩ := (cut_exact r h x).mpr ⟨hx, hn⟩
    exact ⟨p, List.mem_flatMap.mpr ⟨r, hr, hp⟩, hpx⟩

/-- What is left holds an address exactly when the target does and no exclusion does. -/
theorem without_exact (holes : List Range) (rs : List Range) (x : Nat) :
    among (without rs holes) x ↔ among rs x ∧ ∀ h ∈ holes, ¬ holds h x := by
  induction holes generalizing rs with
  | nil => simp [without]
  | cons h more ih =>
    rw [without, ih, cut_all_exact]
    simp [and_assoc]

/-! ## The networks (`blocks`) -/

/-- The largest `k` at most `m` for which a network of `2 ^ k` addresses can start at `n` and
    does not reach past `e`. Zero always fits, since a single address does. -/
def fit (n e : Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => if 2 ^ (k + 1) ∣ n ∧ n + 2 ^ (k + 1) ≤ e + 1 then k + 1 else fit n e k

/-- What fits starts on its own boundary and stays inside. -/
theorem fit_fits (n e m : Nat) (h : n ≤ e) :
    2 ^ fit n e m ∣ n ∧ n + 2 ^ fit n e m ≤ e + 1 := by
  induction m with
  | zero => simp [fit]; omega
  | succ k ih =>
    unfold fit
    split
    · assumption
    · exact ih

/-- The networks from `n` to `e`, each as its first address and the number of free bits. -/
def blocks (n e : Nat) : List (Nat × Nat) :=
  if h : n ≤ e then (n, fit n e 32) :: blocks (n + 2 ^ fit n e 32) e else []
termination_by e + 1 - n
decreasing_by
  have := Nat.two_pow_pos (fit n e 32)
  omega

/-- The addresses of a network. -/
def network (b : Nat × Nat) : Range := (b.1, b.1 + 2 ^ b.2 - 1)

/-- Every network starts on its own boundary, so `first/length` names it and nothing more. -/
theorem blocks_aligned (n e : Nat) : ∀ b ∈ blocks n e, 2 ^ b.2 ∣ b.1 := by
  induction n using blocks.induct e with
  | case1 n h ih =>
    intro b hb
    rw [blocks, dite_eq_left h] at hb
    rcases List.mem_cons.mp hb with rfl | hb
    · exact (fit_fits n e 32 h).1
    · exact ih b hb
  | case2 n h => intro b hb; rw [blocks, dite_eq_right h] at hb; cases hb

/-- The networks hold the addresses of the range and no other. -/
theorem blocks_exact (n e x : Nat) :
    among ((blocks n e).map network) x ↔ holds (n, e) x := by
  induction n using blocks.induct e with
  | case1 n h ih =>
    have hf := (fit_fits n e 32 h).2
    have hp := Nat.two_pow_pos (fit n e 32)
    rw [blocks, dite_eq_left h]
    have split : among (((n, fit n e 32) :: blocks (n + 2 ^ fit n e 32) e).map network) x ↔
        holds (network (n, fit n e 32)) x ∨
          among ((blocks (n + 2 ^ fit n e 32) e).map network) x := by
      simp [among]
    rw [split, ih]
    simp only [holds, network]
    omega
  | case2 n h =>
    rw [blocks, dite_eq_right h]
    simp only [among, holds, List.map_nil, List.not_mem_nil, false_and, exists_false, false_iff]
    omega

/-! ## Together -/

/-- The networks a program gets for one target. -/
def handed (target : Range) (holes : List Range) : List Range :=
  (without [target] holes).flatMap fun r => (blocks r.1 r.2).map network

/-- An address is handed over exactly when the target holds it and no exclusion does. -/
theorem handed_exact (target : Range) (holes : List Range) (x : Nat) :
    among (handed target holes) x ↔ holds target x ∧ ∀ h ∈ holes, ¬ holds h x := by
  have whole : among (handed target holes) x ↔ among (without [target] holes) x := by
    constructor
    · rintro ⟨p, hp, hx⟩
      obtain ⟨r, hr, hpr⟩ := List.mem_flatMap.mp hp
      exact ⟨r, hr, (blocks_exact r.1 r.2 x).mp ⟨p, hpr, hx⟩⟩
    · rintro ⟨r, hr, hx⟩
      obtain ⟨p, hp, hpx⟩ := (blocks_exact r.1 r.2 x).mpr hx
      exact ⟨p, List.mem_flatMap.mpr ⟨r, hr, hp⟩, hpx⟩
  rw [whole, without_exact]
  simp [among]

/-- An excluded address is never handed over. -/
theorem excluded_never_handed (target : Range) (holes : List Range) (h : Range)
    (hm : h ∈ holes) (x : Nat) (hx : holds h x) : ¬ among (handed target holes) x :=
  fun hh => ((handed_exact target holes x).mp hh).2 h hm hx

/-- With a permitted request, every address handed over lies in the engagement. -/
theorem handed_stays_in_engagement (t : Token) (r : Request) (now : Nat) (hp : permits t r now)
    (target : Range) (hm : target ∈ r.ranges) (holes : List Range) (x : Nat)
    (hx : among (handed target holes) x) : ∃ g ∈ t.ranges, holds g x := by
  have inside := ((handed_exact target holes x).mp hx).1
  obtain ⟨g, hg, hin⟩ := hp.2.2.2.2.2 target hm
  exact ⟨g, hg, Nat.le_trans hin.1 inside.1, Nat.le_trans inside.2 hin.2⟩

end Weapon
