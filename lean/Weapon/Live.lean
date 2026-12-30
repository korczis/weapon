/-
  Which web page may talk to the server.

  Proven is what becomes of a request that names its page. A browser names it when a script sends the
  request, and not for a picture, a link or another plain GET: such a request passes this rule, only
  reads, and the browser keeps the answer from the page. The rule on the name of the host, which
  `refusal` applies first, is not modelled.

  A page can send a request, or open a WebSocket, to any address, loopback included.
  `crates/weapon/src/door.rs` therefore decides by the `Origin` header before any route runs; only
  `/live` has a list of other origins, everywhere else `listed` is empty. The model
  below mirrors `welcome`; the unit tests of that file check the same facts on the real code.
-/

namespace Weapon

/-- What the server knows about a client that knocks. `none` is a client that names no page: a
program that is no browser, or a browser with a plain GET. -/
structure Knock where
  origin : Option String
  host : String

/-- `ownPage o h`: `o` is the page that the host `h` itself serves. `loopback h`: `h` names this
machine and nothing else. Both are left open: the theorems hold for any reading of them. -/
def welcome (ownPage : String → String → Bool) (loopback : String → Bool)
    (listed : List String) (k : Knock) : Bool :=
  match k.origin with
  | none => true
  | some o => (loopback k.host && ownPage o k.host) || listed.contains o

variable (ownPage : String → String → Bool) (loopback : String → Bool)

/-- A page is let in exactly when it is the server's own on loopback, or is listed. -/
theorem page_welcome_iff (listed : List String) (o h : String) :
    welcome ownPage loopback listed ⟨some o, h⟩ = true ↔
      (loopback h = true ∧ ownPage o h = true) ∨ o ∈ listed := by
  simp [welcome]

/-- With nothing listed, a foreign page is refused when it is named, whatever it calls the host. -/
theorem foreign_page_refused (o h : String) (foreign : ownPage o h = false) :
    welcome ownPage loopback [] ⟨some o, h⟩ = false := by
  simp [welcome, foreign]

/-- DNS rebinding: a page whose own name resolves here agrees with its host and is still refused. -/
theorem rebinding_refused (o h : String) (name : loopback h = false) :
    welcome ownPage loopback [] ⟨some o, h⟩ = false := by
  simp [welcome, name]

/-- Listing one more origin shuts nobody out. -/
theorem listing_is_monotone (listed : List String) (more : String) (k : Knock)
    (h : welcome ownPage loopback listed k = true) :
    welcome ownPage loopback (more :: listed) k = true := by
  cases ho : k.origin with
  | none => simp [welcome, ho]
  | some o =>
    simp only [welcome, ho, Bool.or_eq_true, List.contains_cons] at h ⊢
    rcases h with h | h
    · exact Or.inl h
    · exact Or.inr (Or.inr h)

end Weapon
