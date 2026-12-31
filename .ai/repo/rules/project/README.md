---
schema: context/v1
id: ai.repo.rules.project
kind: context
title: Project rules
description: The rules this repository writes for itself, resolved together with the vendored baseline.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Project rules

The rules this repository writes for itself. The format, the loading and the composition
are the section's, in `../README.md`, and are not repeated here.

A file here is `<slug>.v<version>.md`, and the file name is a convenience: identity is the
`id` and `version` in the front matter. A project rule may add a constraint the vendored
baseline does not carry. It may not reuse a vendored identity, weaken a vendored rule, or
exist only to restate one — the effective set is additive and has no override mechanism,
so a rule that contradicts its baseline is two rules in force at once.

A rule with an `x-majordomus` block claims the tool enforces it, and that claim is checked
in both directions. A rule without one is normative for whoever reads it and enforced by a
reviewer; `class` still says what a violation means. Write the second kind when the tool
cannot decide the question — a validator that always passes is worse than admitting a
reviewer owns it.

## What holds each rule

A blocking rule ends its section *Verification* with one JSON block: `gates`, ids of
[`gates.yaml`](../../ci/gates.yaml), and `tests`, each a file or `file::name`. The tables are derived from
the blocks, and `node scripts/gates/rules.mjs --write` renews them. The gate refuses a name that is gone,
a test that none of the rule's gates runs and a gate that no rule names. The gates without a rule stand
with their reason in `scripts/gates/rules-baseline.json`, which only shrinks. So does a rule that no longer
binds, because it is not active or not blocking; a class or status that nobody knows is refused. Whether a test would fail
when its rule is broken is read by the reviewer. The site shows the same blocks on its page `rules/`.

<!-- held-by -->
| Rule | Gates | Tests |
| --- | --- | --- |
| [A claim of the site leads to the test it rests on, with the result of this build](a-claim-shows-its-test.v1.md) | site, site-results, coverage, production | `evidence.rs::a_log_that_does_not_hold_is_refused`, `evidence.rs::a_text_leads_to_the_tests_it_names`, `evidence.rs::what_the_site_says_of_its_own_tests_has_to_come_true`, `rules.rs::only_what_passed_the_tests_is_published` |
| [A finding picks among what a person permitted and permits nothing](a-finding-permits-nothing.v1.md) | coverage, lean, proofs, neighbours | `steps.rs::a_history_ends_as_in_the_model`, `flow.rs::an_engagement_that_was_changed_ends_the_flow`, `flow.rs::a_flow_whose_scanner_goes_beyond_what_it_was_asked_for_has_failed`, `flow.rs::a_flow_whose_scanner_leaves_the_permitted_addresses_is_stopped`, `flow.rs::the_real_masscan_and_the_real_nmap_are_one_flow` |
| [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md) | lean, proofs, numbers, coverage, experiments, bench | `lean-refusals.sh`, `proof_cases.rs`, `claims.rs::a_text_states_the_numbers_the_repository_knows`, `claims.rs::a_theorem_that_a_text_names_exists_and_rests_on_what_it_says` |
| [A stand-in answers as the real program does, and a test compares them](a-stand-in-answers-to-the-real-one.v1.md) | neighbours, coverage | `rules.rs::every_ignored_test_runs_against_the_real_program`, `neighbours.rs::the_recorded_runs_are_what_happens`, `scanner-record.mjs`, `console-record.mjs` |
| [A program of the arsenal runs only through the gate, inside the one engagement](arsenal-is-engagement-gated.v1.md) | coverage | `catalog.rs::an_active_program_is_handed_every_limit`, `gate.rs::every_refusal_says_why_and_is_logged`, `surroundings.rs::little_passes`, `arsenal.rs::whatever_ends_weapon_ends_the_program`, `lookup.rs::a_program_ends_with_a_server_that_is_killed` |
| [Discovery runs nothing of the tree it reads](discovery-runs-nothing.v1.md) | coverage, experiments | `plugin.rs::only_a_folder_outside_the_examined_tree_is_trusted`, `discovery.rs::a_plugin_loads_only_from_the_operators_folder`, `run.mjs`, `run.mjs` |
| [A document stands in English and in Czech, and the two say the same](documents-are-bilingual.v1.md) | translations, documents, gates-tested | `gates.test.mjs`, `docs.rs::the_documents_follow_the_code`, `settings.rs::the_example_and_the_documents_name_every_setting` |
| [The documents follow the code](documents-follow-the-code.v1.md) | documents, coverage, existence, generated, renewed, gates-tested | `docs.rs::the_documents_follow_the_code`, `docs.rs::a_list_that_leaves_a_name_out_is_refused`, `docs.rs::a_changed_limit_and_a_list_without_its_marks_are_refused`, `rules.rs::a_text_names_no_other_port_of_this_machine`, `routes.rs::every_method_that_is_served_stands_in_the_table`, `routes.rs::no_address_is_served_beside_the_table`, `gates.test.mjs`, `settings.rs::the_example_and_the_documents_name_every_setting`, `examples.rs::every_example_says_what_it_is_for`, `examples.rs::the_page_about_rhai_names_every_function`, `rhai_functions.rs::a_script_gets_no_function_that_the_list_does_not_name` |
| [Every tile of the site leads to a topic with sources, references and, where one applies, a lab](every-tile-has-a-topic.v1.md) | site, site-browser, coverage | `topics.rs::a_tile_without_a_topic_and_a_topic_without_a_tile_are_refused`, `topics.rs::every_file_the_site_names_is_in_the_repository`, `labs.rs`, `site-suite.mjs` |
| [The home page speaks for the people who take the trouble on, not for the tools](home-page-speaks-for-the-cell.v1.md) | coverage, site-browser, production | `site.rs::the_top_of_the_home_page_names_no_tool`, `site.rs::the_top_of_the_home_page_names_the_trouble_and_the_mandate`, `site-suite.mjs` |
| [What weapon states about a neighbour stands in one file and is asked of the real one](neighbours-are-stated-once.v1.md) | neighbours, documents, coverage | `algoglyph.rs::the_limits_of_the_grouping_are_the_ones_algoglyph_keeps`, `docs.rs::the_documents_follow_the_code`, `docs.rs::a_changed_limit_and_a_list_without_its_marks_are_refused` |
| [Nothing on the site is called partial](nothing-is-partial.v1.md) | coverage | `cases.rs::the_state_is_derived_and_what_no_test_backs_is_refused` |
| [Nothing of a real network or person stands in this repository](nothing-private-is-published.v1.md) | coverage, lockfiles | `rules.rs::nothing_private_is_published`, `lockfile-public.sh` |
| [The site has one look, kept in styles/theme.css and checked on the built pages](one-look.v1.md) | site, site-browser, site-audit, coverage | `look.rs::a_colour_outside_the_theme_is_refused`, `look.rs::code_stands_only_in_its_component`, `typeset.rs::a_page_that_is_not_set_is_refused`, `typeset.rs::a_script_does_not_end_the_setting_of_a_page`, `typeset.rs::a_reader_that_stops_early_is_told`, `highlight.test.mjs`, `site-suite.mjs` |
| [Only a tested commit is published](only-a-tested-commit-is-published.v1.md) | ci-model, gates-tested, rules, newer-than-live, production, done, coverage | `gates.test.mjs`, `rules.rs::only_what_passed_the_tests_is_published`, `rules.rs::the_step_that_judges_the_others_runs` |
| [Refusals are logged and the doors stay closed](refusals-are-logged-and-doors-closed.v1.md) | coverage, experiments, demo | `http.rs::anything_but_a_read_needs_the_local_token_and_a_refusal_is_logged`, `app.rs::a_capability_marked_high_waits_for_elevated_mode`, `log_first.rs::what_cannot_be_logged_does_not_start`, `log_chain.rs::a_weapon_that_is_killed_leaves_a_beginning_that_is_listed`, `audit.rs::every_beginning_gets_an_end_that_names_it`, `remote.rs::a_neighbour_is_not_contacted_before_there_is_a_line`, `log_chain.rs::a_server_that_is_told_to_stop_leaves_no_beginning_open`, `flow.rs::a_server_that_is_told_to_stop_begins_no_flow`, `audit.rs::an_end_that_the_log_did_not_take_is_written_before_the_next_line`, `log_chain.rs::a_log_that_nobody_reads_is_given_up_on_every_surface`, `audit.rs::an_end_keeps_no_text_of_others`, `app.rs::a_log_that_another_process_holds_stops_no_thread_that_answers`, `requests.mjs`, `e2e.test.sh` |
| [The site is built by Zola and every page is whole in Czech and in English](site-is-zola-and-bilingual.v1.md) | site, site-browser, site-audit, production, coverage | `site.rs::each_fault_is_refused`, `site.rs::every_capability_and_kind_gets_a_page_in_both_languages`, `site.rs::a_name_and_a_mark_stand_in_one_place`, `words.rs::a_page_promises_only_the_scans_weapon_is_asked_for`, `words.rs::a_family_of_pages_has_one_name`, `site-suite.mjs` |
| [The texts are read before a release](texts-are-read-before-a-release.v1.md) | read, gates-tested | `gates.test.mjs` |
| [Every use case is a paper a reviewer could judge](use-case-is-a-paper.v1.md) | site, site-browser, experiments, gates-tested, coverage | `site.rs`, `site-suite.mjs`, `gates.test.mjs`, `experiments.sh` |
| [A coincidence of radio and network stays weak evidence](weak-evidence-stays-weak.v1.md) | coverage, lean, proofs, site-browser | `correlation.rs::the_score_is_the_one_of_its_model`, `correlation.rs::refusals_are_by_rule_not_a_low_score`, `operations.rs::a_radio_and_a_network_sighting_are_joined_weakly_or_refused`, `surfaces.rs::a_pair_of_sightings_is_judged_alike_on_every_surface` |

| Gate | What it holds | Rules |
| --- | --- | --- |
| lockfiles | both lockfiles name public registries only | [Nothing of a real network or person stands in this repository](nothing-private-is-published.v1.md) |
| format | the Rust sources are formatted | none |
| clippy | clippy has no warning | none |
| coverage | every Rust test passes and runs every line outside the listed exemptions; the documents follow the code | [A claim of the site leads to the test it rests on, with the result of this build](a-claim-shows-its-test.v1.md), [A finding picks among what a person permitted and permits nothing](a-finding-permits-nothing.v1.md), [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md), [A stand-in answers as the real program does, and a test compares them](a-stand-in-answers-to-the-real-one.v1.md), [A program of the arsenal runs only through the gate, inside the one engagement](arsenal-is-engagement-gated.v1.md), [Discovery runs nothing of the tree it reads](discovery-runs-nothing.v1.md), [The documents follow the code](documents-follow-the-code.v1.md), [Every tile of the site leads to a topic with sources, references and, where one applies, a lab](every-tile-has-a-topic.v1.md), [The home page speaks for the people who take the trouble on, not for the tools](home-page-speaks-for-the-cell.v1.md), [What weapon states about a neighbour stands in one file and is asked of the real one](neighbours-are-stated-once.v1.md), [Nothing on the site is called partial](nothing-is-partial.v1.md), [Nothing of a real network or person stands in this repository](nothing-private-is-published.v1.md), [The site has one look, kept in styles/theme.css and checked on the built pages](one-look.v1.md), [Only a tested commit is published](only-a-tested-commit-is-published.v1.md), [Refusals are logged and the doors stay closed](refusals-are-logged-and-doors-closed.v1.md), [The site is built by Zola and every page is whole in Czech and in English](site-is-zola-and-bilingual.v1.md), [Every use case is a paper a reviewer could judge](use-case-is-a-paper.v1.md), [A coincidence of radio and network stays weak evidence](weak-evidence-stays-weak.v1.md) |
| demo | the demo finds the synthetic lab, runs both Rhai pipelines on it and leaves its audit trail | [Refusals are logged and the doors stay closed](refusals-are-logged-and-doors-closed.v1.md) |
| neighbours | weapon works with the real masscan, nmap, waveglass, majordomus and algoglyph; no packet of a scan leaves the machine | [A finding picks among what a person permitted and permits nothing](a-finding-permits-nothing.v1.md), [A stand-in answers as the real program does, and a test compares them](a-stand-in-answers-to-the-real-one.v1.md), [What weapon states about a neighbour stands in one file and is asked of the real one](neighbours-are-stated-once.v1.md) |
| bench | the benchmarks compile and run | [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md) |
| lean | the Lean proofs build and rest on Lean's own axioms, the shared cases are what the models answer, and a gap is refused | [A finding picks among what a person permitted and permits nothing](a-finding-permits-nothing.v1.md), [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md), [A coincidence of radio and network stays weak evidence](weak-evidence-stays-weak.v1.md) |
| experiments | every measurement a paper publishes gives the published result again | [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md), [Discovery runs nothing of the tree it reads](discovery-runs-nothing.v1.md), [Refusals are logged and the doors stay closed](refusals-are-logged-and-doors-closed.v1.md), [Every use case is a paper a reviewer could judge](use-case-is-a-paper.v1.md) |
| site | the site builds with the result of every test in this run, each test a text names exists and passed, every page is whole in both languages and in one look | [A claim of the site leads to the test it rests on, with the result of this build](a-claim-shows-its-test.v1.md), [Every tile of the site leads to a topic with sources, references and, where one applies, a lab](every-tile-has-a-topic.v1.md), [The site has one look, kept in styles/theme.css and checked on the built pages](one-look.v1.md), [The site is built by Zola and every page is whole in Czech and in English](site-is-zola-and-bilingual.v1.md), [Every use case is a paper a reviewer could judge](use-case-is-a-paper.v1.md) |
| gates-tested | each gate of scripts/gates refuses what it must, and the tests run every line of them | [A document stands in English and in Czech, and the two say the same](documents-are-bilingual.v1.md), [The documents follow the code](documents-follow-the-code.v1.md), [Only a tested commit is published](only-a-tested-commit-is-published.v1.md), [The texts are read before a release](texts-are-read-before-a-release.v1.md), [Every use case is a paper a reviewer could judge](use-case-is-a-paper.v1.md) |
| ci-model | this file names what CI and the hooks run, finish asks for the publication, and no gate can be skipped or ignored | [Only a tested commit is published](only-a-tested-commit-is-published.v1.md) |
| proofs | every model in Lean shares cases with the Rust code, but for a list that only shrinks | [A finding picks among what a person permitted and permits nothing](a-finding-permits-nothing.v1.md), [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md), [A coincidence of radio and network stays weak evidence](weak-evidence-stays-weak.v1.md) |
| rules | every project rule names gates and tests that hold it, they are there and run, and every gate has its rule | [Only a tested commit is published](only-a-tested-commit-is-published.v1.md) |
| generated | everything a program writes stands in one list with its source, its command and a check that a gate runs | [The documents follow the code](documents-follow-the-code.v1.md) |
| numbers | a number in a published text is claimed, derived or cited, but for a list that only shrinks | [A proof, a measurement and a number say what they cover, and a gate compares them with their source](a-proof-says-what-it-covers.v1.md) |
| read | a reader has read the texts for this version and in the last 30 days, and in a new version they are as they were read | [The texts are read before a release](texts-are-read-before-a-release.v1.md) |
| existence | every command, route, tool and Rhai function belongs to a feature, and no feature has a new gap on a surface | [The documents follow the code](documents-follow-the-code.v1.md) |
| site-browser | a reader can use both languages in a real browser, and the tests run every line of the site's scripts | [Every tile of the site leads to a topic with sources, references and, where one applies, a lab](every-tile-has-a-topic.v1.md), [The home page speaks for the people who take the trouble on, not for the tools](home-page-speaks-for-the-cell.v1.md), [The site has one look, kept in styles/theme.css and checked on the built pages](one-look.v1.md), [The site is built by Zola and every page is whole in Czech and in English](site-is-zola-and-bilingual.v1.md), [Every use case is a paper a reviewer could judge](use-case-is-a-paper.v1.md), [A coincidence of radio and network stays weak evidence](weak-evidence-stays-weak.v1.md) |
| site-results | every test the site shows as passed before publication is in the logs of this build, and no other | [A claim of the site leads to the test it rests on, with the result of this build](a-claim-shows-its-test.v1.md) |
| site-audit | the owner's site audit passes on the build, but for a baseline that only shrinks | [The site has one look, kept in styles/theme.css and checked on the built pages](one-look.v1.md), [The site is built by Zola and every page is whole in Czech and in English](site-is-zola-and-bilingual.v1.md) |
| newer-than-live | the commit descends from what is live and from what is being deployed, so an old run cannot replace a newer site | [Only a tested commit is published](only-a-tested-commit-is-published.v1.md) |
| production | production serves the commit, and its site passes the browser suite in both languages and the site audit | [A claim of the site leads to the test it rests on, with the result of this build](a-claim-shows-its-test.v1.md), [The home page speaks for the people who take the trouble on, not for the tools](home-page-speaks-for-the-cell.v1.md), [Only a tested commit is published](only-a-tested-commit-is-published.v1.md), [The site is built by Zola and every page is whole in Czech and in English](site-is-zola-and-bilingual.v1.md) |
| whitespace | no stray whitespace and no conflict marker is committed | none |
| renewed | what is made of a staged file is written again and staged, by path | [The documents follow the code](documents-follow-the-code.v1.md) |
| documents | the documents follow the code | [A document stands in English and in Czech, and the two say the same](documents-are-bilingual.v1.md), [The documents follow the code](documents-follow-the-code.v1.md), [What weapon states about a neighbour stands in one file and is asked of the real one](neighbours-are-stated-once.v1.md) |
| translations | a Czech document was made from the English of today and leaves out no name, number, heading or command; those without a twin are a list that only shrinks | [A document stands in English and in Czech, and the two say the same](documents-are-bilingual.v1.md) |
| doctor | the .ai layer, its rules and the hooks are consistent | none |
| finish-contract | the task's scope and records hold | none |
| done | the head is on main, production serves a build that contains it, and Verify production passed on that build | [Only a tested commit is published](only-a-tested-commit-is-published.v1.md) |
<!-- /held-by -->
