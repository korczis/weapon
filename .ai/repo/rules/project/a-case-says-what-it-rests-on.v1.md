---
id: project.a-case-says-what-it-rests-on
version: 1
kind: rule
title: A case says what it rests on
description: Every statement of a case cites a place that exists, a run that did not see everything is never told as nothing found, a correction keeps what it corrects, and no text of a client stands in the audit log.
statement: Never add a kind of statement, a reader, a service or a report that shows something without its source, its review and its limits, that turns an incomplete run into an empty result, that rewrites a line of a journal, or that writes a text of a client into the audit log.
status: active
class: blocking
depends_on: [project.refusals-are-logged-and-doors-closed@1, project.weak-evidence-stays-weak@1, project.nothing-private-is-published@1]
tags: [cases, evidence, privacy]
---

# Rationale

A report is read by someone who cannot ask the program. If "the register did not answer" is printed as
"no record", or a guess stands beside a document without a word, the client decides on something that
nobody knows. ADR 0018 says how a case is kept.

# Required behaviour

- A new kind stands in `KINDS` of `crates/weapon-cases/src/item.rs` with the facts it needs and whether it cites.
  The form, the check, the words of the console and the tables of the documents follow from it.
- A run ends with one of the outcomes in `outcome.rs`. Only `found` and `nothing_found` are whole, and several
  runs are whole together only when each is.
- An artifact is kept as it came. What is read out of it is another artifact that names its run.
- A link that rests on a shared name, address, country or domain is a candidate and cannot be confirmed.
- A line of a journal is never changed. A new form of a line gets a new version, and
  `crates/weapon-cases/tests/form-1` stays readable.
- A typed name is a claim. Who showed a token of their own stands beside it, and an agent is no second person beside the one it acts for.
- That something ran, that it was kept and that it was confirmed are told as three results. A lost answer is never told as an empty one.
- How an image or a recording came to be is the word of a person, with what its kind cannot show. It is never read out of the file.
- A file is taken over by its plain name from the folder `intake`, and no program gets the file that the case keeps.
- A working copy has a name only when its hash is the one that was verified. A part that a program left behind is removed, and no handling stands for it.
- An export is called whole only when a reference from outside confirms its last line and nothing was left out. `weapon-verify` takes no code from the crates that write exports.
- An action is performed or verified only with a place that shows it.
- A measure on a device is one of the three in `measure.rs` and never a command or a script that a caller names. One person authorizes it, another one
  starts it, a person closes it, and none of them is a script or an agent. Who may do that is judged under the lock of the journal. A permission holds 24 hours. The order is written before it is sent, and one that is not known, accepted or confirmed is never sent again (ADR 0028).
- A service is a file in `crates/weapon-cases/packs` with its limits, in both languages, and every operation it needs exists.
- A register of a service says who gets an answer, what it shows and what it leaves out. A required one that was not asked about
  everyone keeps the case open, and one that the people show only to each other is refused (ADR 0024).
- The view Cases of the console (`crates/weapon/assets/desk.js`) names no kind, state, outcome or service. It gets them with their words
  from `weapon_cases::report::words` and builds its forms from the schemas of the operations. A citation is a link to its place.
- The audit log holds ids, hashes and counts of a case. A new field of an operation that can hold a text of a client is hashed there.
- The cases of the tests and the site are constructed, and say so.

The features this rule binds: [Cases](../../features/cases.md), [Audit log](../../features/audit-log.md).

# Failure behaviour

`cargo test` fails when one of the tests below does, and `scripts/lean.sh` when a model changes. No check judges
whether a statement is true or a review was careful.

# Verification

```sh
cargo test -p weapon-cases -p weapon-verify -p weapon-core
cargo test -p weapon --test cases --test who --test evidence --test images --test measures
bash scripts/lean.sh
```

```json
{
  "gates": ["coverage", "lean", "site-browser"],
  "tests": [
    "crates/weapon-cases/tests/cases.rs::a_statement_stands_on_what_is_there",
    "crates/weapon-cases/tests/cases.rs::a_source_that_did_not_answer_is_told_from_one_without_a_record",
    "crates/weapon-cases/tests/cases.rs::a_secret_leaves_in_no_line_and_in_no_cut",
    "crates/weapon-cases/tests/cases.rs::a_journal_that_is_gone_is_an_error",
    "crates/weapon-cases/tests/cases.rs::a_correction_keeps_what_it_corrects",
    "crates/weapon-cases/tests/cases.rs::a_shared_name_stays_a_candidate",
    "crates/weapon-cases/tests/cases.rs::an_action_is_verified_by_evidence_only",
    "crates/weapon-cases/tests/cases.rs::a_case_of_the_first_form_is_read_for_ever",
    "crates/weapon-cases/tests/cases.rs::every_service_can_be_followed",
    "crates/weapon-cases/tests/cases.rs::a_register_is_asked_about_each_of_the_two",
    "crates/weapon-cases/src/report.rs::a_page_gets_every_word_and_every_way_of_a_review",
    "tests/desk-suite.mjs",
    "crates/weapon-cases/src/outcome.rs::a_part_never_becomes_the_whole",
    "crates/weapon-cases/tests/proof_cases.rs::a_review_leads_where_its_model_says",
    "crates/weapon/tests/who.rs::whoever_shows_their_own_token_is_named_on_every_surface",
    "crates/weapon/tests/evidence.rs::an_operation_becomes_an_export_that_its_recipient_verifies_without_weapon",
    "crates/weapon/tests/evidence.rs::a_failure_of_one_part_is_told_and_is_no_failure_of_another",
    "crates/weapon-verify/tests/verify.rs::an_export_that_agrees_with_itself_proves_nothing_without_a_reference",
    "crates/weapon-verify/tests/verify.rs::whatever_was_changed_is_found",
    "crates/weapon/tests/images.rs::an_image_is_taken_over_verified_and_copied_through_every_door",
    "crates/weapon/tests/images.rs::what_is_wrong_with_an_image_is_told_apart_and_no_copy_is_made_of_it",
    "crates/weapon/tests/images.rs::a_segment_that_is_not_there_is_named",
    "crates/weapon/tests/images.rs::no_part_of_a_copy_is_ever_told_as_the_whole",
    "crates/weapon/tests/images.rs::a_recording_is_read_on_a_copy_and_says_what_it_lost",
    "crates/weapon/tests/images.rs::nothing_is_taken_that_was_not_put_there_for_it",
    "crates/weapon-cases/src/acquisition.rs::each_kind_has_to_say_what_it_cannot_show",
    "crates/weapon-cases/tests/proof_cases.rs::an_image_is_judged_as_its_model_says",
    "crates/weapon-cases/tests/measures.rs::the_orders_of_a_case_are_those_of_its_model",
    "crates/weapon-cases/tests/measures.rs::a_measure_is_started_by_a_person_after_another_one_permitted_it",
    "crates/weapon-cases/tests/measures.rs::what_was_sent_is_neither_forgotten_nor_replaced",
    "crates/weapon-cases/tests/measures.rs::a_permission_is_given_by_hand_and_ends",
    "crates/weapon-cases/tests/measures.rs::two_orders_never_share_a_mark_and_cases_know_of_each_other",
    "crates/weapon-cases/tests/measures.rs::an_order_is_closed_by_a_person_who_shows_how_the_device_stands",
    "crates/weapon/tests/measures.rs::a_measure_knows_of_the_other_cases_and_of_who_may_permit",
    "crates/weapon/tests/measures.rs::a_lost_answer_is_not_known_and_is_looked_for",
    "crates/weapon/tests/measures.rs::only_a_person_at_the_command_or_the_browser_starts_one",
    "crates/weapon/tests/measures.rs::one_process_is_ended_and_no_other",
    "crates/weapon/tests/measures.rs::nothing_is_sent_when_anything_is_not_as_permitted",
    "crates/weapon/tests/cases.rs::one_case_goes_through_every_surface",
    "crates/weapon-core/src/cases.rs::a_service_needs_only_operations_that_exist"
  ]
}
```
