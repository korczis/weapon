---
schema: context/v1
id: ai.repo.features
kind: context
title: Product features
description: What this repository's product does for a person, one feature per file, each made of things the other registries already own; every surface that presents a feature is derived from these files.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Product features

A **feature** is one thing this repository's product does for a person, stated once, in one
Markdown file here (`schema: feature/v1`). The front matter names what the feature is made
of — capability modules, commands, object kinds, rules, documents, decisions, claims, use
cases — each a typed reference the tool validates, and the presentation decisions nothing
can infer: the headline, the order, whether it is featured. Everything else a page or an
API says about a feature is derived from those references and never written here.

The contract is `share/schemas/majordomus/feature/feature.v1.schema.json` of the tool
distribution; a key it does not declare is an error, and a `schema:` version the tool does
not know is refused rather than guessed. The file name is the `id` is the route.

## Discovery

Nothing registers a feature. Declare the source class in `../knowledge/sources.yaml` and
every file here is discovered through the version-control index:

```yaml
  - id: feature
    kind: feature
    discovery: vcs
    pathspec: ':(glob).ai/repo/features/*.md'
    required: false
```

From then on, adding a file is the whole act: `majordomus product list` shows it,
`/api/v1/product/features` returns it, `majordomus://feature/<id>` serves it.

## Checking it

```bash
majordomus product validate     # schema, references with the nearest candidate, floors
```

## The matrix

`scripts/gates/existence.mjs` asks the program for its commands, routes, tools and Rhai functions,
and which of the tools the console offers to the agent of a browser (`webmcp`),
and the built site for its pages. It refuses an entry point that no file here names and a new gap in
this table. Under *Made of* a file names what belongs to the feature, its topic on the site, and why
a surface does not apply: `- mcp: not applicable, <reason>`. The gaps that are tolerated stand, with
their issue, in `scripts/gates/existence-baseline.json`, which only shrinks. Each pair that does not
apply also stands in `scripts/gates/not-applicable.json`. A new pair is a line there, and the run names
it; a pair that main has as a surface or as a gap is refused.

A `yes` is only as good as what its column looks at:

| Column | A `yes` proves | It does not prove |
| --- | --- | --- |
| command, http, mcp, rhai | the program itself lists the entry point | that it does what the feature says |
| tested | a test calls each entry point, in the form of a call; a named source has unit tests; an entry point that several features share counts only with a source | that the test asserts the right thing, or that it passes: the coverage gate and CI do |
| documented | a document of the repository says how to call it, outside the derived lists | that the text is right |
| enforced | a blocking project rule and the feature name each other | that the rule is kept: its own section *Failure behaviour* says what refuses a breach |
| explained, landing, lab | the page of its topic, the link to it and an element to try are in the built site, in both languages | that a reader understands them |
| production | the page is in the sitemap, every page of which the site audit opens after a deploy | that today's live site has it |

No check sees a reason that is untrue, or a feature that comes back under another name with fewer
surfaces: the reviewer reads the line in the list and the new file. After a change run `node scripts/gates/existence.mjs --write`.

<!-- matrix -->
| Feature | command | http | mcp | rhai | webmcp | tested | documented | enforced | explained | landing | lab | production |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [Arsenal](arsenal.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Audit log](audit-log.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Cases](cases.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Correlation](correlation.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Discovery](discovery.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Exec gate](exec-gate.md) | n/a | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Federation](federation.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Flows](flows.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [HTTP API](http-api.md) | yes | yes | n/a | n/a | n/a | yes | yes | yes | yes | yes | n/a | yes |
| [Invocation](invocation.md) | yes | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Libraries](libraries.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [MCP server](mcp-server.md) | yes | n/a | yes | n/a | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Native plugins](native-plugins.md) | yes | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Reactions](reactions.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Rhai editor](rhai-editor.md) | yes | yes | n/a | n/a | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Rhai pipelines](rhai-pipelines.md) | yes | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Console](scan-console.md) | yes | yes | n/a | n/a | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Scoped scan](scoped-scan.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
<!-- /matrix -->

## The operations

`scripts/gates/operations.mjs` finds for each operation the tests that ask for it by command, HTTP, MCP and
Rhai, its benchmark and its theorems. The numbers say how many tests ask at that door; those that run only
with the real neighbours are counted apart when there is no other. An empty cell says why, and the reasons
stand in `scripts/gates/operations.json`. The rule is `project.every-operation-is-held`.

A theorem speaks of a model. The cases that the model and the code share show that the code answers as the
model on those cases, not on all.

<!-- operations -->
| Operation | command | http | mcp | rhai | benchmark | theorems |
| --- | --- | --- | --- | --- | --- | --- |
| `tools` | 10 | 5 | 7 | 3 | `operation_tools_200` | `Weapon.Catalogue.shown_fits`, `Weapon.Catalogue.page_moves_on`, `Weapon.Catalogue.changed_is_closed`, `Weapon.Catalogue.new_is_closed` |
| `find_tools` | 3 | 3 | 3 | 3 | `operation_find_tools_200` | `Weapon.Catalogue.shown_fits`, `Weapon.Catalogue.page_moves_on`, `Weapon.Catalogue.changed_is_closed`, `Weapon.Catalogue.new_is_closed` |
| `read_tools` | 3 | 3 | 3 | 3 | `operation_read_tools_200` | `Weapon.Catalogue.changed_is_closed`, `Weapon.Catalogue.new_is_closed` |
| `call` | 9 | 6 | 6 | 5 | `operation_call_10000_values` | `Weapon.Catalogue.changed_is_closed`, `Weapon.Catalogue.new_is_closed`, `Weapon.Tools.open_world_never_runs`, `Weapon.Tools.operator_never_lowers`, `Weapon.Tools.silence_emits` |
| `scan` | 11 | 3 | 5 | 3 | `operation_scan_without_1000_addresses` | `Weapon.contained_in_budget_permits`, `Weapon.out_of_scope_refused`, `Weapon.expired_refused`, `Weapon.rate_exceeded_refused` |
| `jobs` | 8 | 1 with the neighbours | 1 with the neighbours | 1 with the neighbours | `operation_jobs_1000` | none: It copies the pages of the scanner's list and stops after a fixed number of them. Only a test holds that bound. |
| `records` | 7 | 2 | 1 with the neighbours | 1 with the neighbours | `operation_records_page_of_1000` | none: It shows one page of records as the scanner gave it. The theorems on reading whole scans belong to `compare`. |
| `engagement` | 1 with the neighbours | 1 with the neighbours | 2 | 1 with the neighbours | `operation_engagement_1000_exclusions` | none: It shows the engagement and permits nothing. What an engagement permits is proven for `scan`. |
| `stop` | 16 | 1 with the neighbours | 1 with the neighbours | 1 with the neighbours | `operation_stop_one_job` | `Weapon.Tools.operator_never_lowers`, `Weapon.Tools.open_world_never_runs` |
| `events` | 5 | 1 with the neighbours | 1 with the neighbours | 1 with the neighbours | `operation_events_page_of_500` | `Weapon.Follow.kept_is_the_stretch`, `Weapon.Follow.resumed_is_whole` |
| `compare` | 2 | 1 with the neighbours | 1 with the neighbours | 1 with the neighbours | `operation_compare_1000_and_1000` | `Weapon.Findings.disjoint`, `Weapon.Findings.rebuilds`, `Weapon.Findings.told_all`, `Weapon.Findings.told_once`, `Weapon.Findings.read_whole` |
| `library` | 1 with the neighbours | 3 | 2 | 2 | `operation_library_100_questions` | none: What a module may reach is decided by the WebAssembly runtime, which is not ours. weapon compares one hash and refuses a module with imports, and tests hold both. |
| `lookup` | 4 | 2 | 2 | 3 | `operation_lookup_1000_lines` | `Weapon.Arsenal.a_lookup_sends_nothing`, `Weapon.Arsenal.nothing_more_opens_a_lookup`, `Weapon.Tools.unnamed_never_asks`, `Weapon.Tools.writer_never_asks`, `Weapon.Tools.raised_never_asks` |
| `correlate` | 1 | 1 | 1 | 1 | none: It compares two sightings of a fixed size and adds up a few numbers. Nothing in it grows. | `Weapon.Correlation.score_le_cap`, `Weapon.Correlation.score_antitone_in_gap` |
| `react` | 1 with the neighbours | 2 | 2 | 1 with the neighbours | `operation_react_500_events` | `Weapon.firings_bounded`, `Weapon.chain_bounded` |
| `audit` | 6 | 1 | 1 | 1 | `operation_audit_10000_lines` | `Weapon.Log.no_break_is_whole`, `Weapon.Log.a_held_hash_fixes_what_it_covers`, `Weapon.Log.a_changed_line_is_found` |
| `providers` | 1 | 1 | 1 | 1 | `operation_providers_10000_lines` | `Weapon.Seen.a_told_end_has_its_beginning`, `Weapon.Seen.the_newest_end_is_told`, `Weapon.Seen.an_end_counts_once` |
| `manifest` | 4 | 2 | 2 | 1 | `operation_manifest_50_crates` | `Weapon.Danger.nothing_is_low_by_itself`, `Weapon.Danger.raised_goes_on`, `Weapon.Danger.what_is_not_read_is_not_lowered` |
| `drift` | 2 | 2 | 2 | 1 | `operation_drift_50_crates` | `Weapon.Danger.nothing_is_left_out`, `Weapon.Danger.same_is_equal` |
| `cases` | 5 | 1 | 1 | 1 | `operation_cases_200_statements` | `Weapon.Cases.answered_is_complete`, `Weapon.Cases.undecided_says_why` |
| `open_case` | 3 | 2 | 1 | 1 | none: It writes one short line into a new folder. Nothing in it grows. | none: It writes the first line of a case. That a required field is there is a check of one value, and a test holds it. |
| `case` | 9 | 2 | 2 | 2 | `operation_case_200_statements` | `Weapon.Cases.answered_is_complete`, `Weapon.Cases.undecided_says_why` |
| `add_evidence` | 2 | 4 | 2 | 1 | `operation_add_evidence_1_mebibyte` | none: It stores bytes under their hash. That two contents do not share a hash is assumed of SHA-256 and not proven here. |
| `evidence` | 4 | 3 | 1 | 1 | `operation_evidence_200_lines` | none: It shows the lines of a stored text, page by page. It decides nothing. |
| `read_evidence` | 3 | 3 | 2 | 3 | `operation_read_evidence_1000_lines` | `Weapon.Images.whole_needs_everything`, `Weapon.Images.without_a_hash_nothing_is_compared`, `Weapon.Images.a_difference_shows` |
| `take_over` | 2 | 1 | 1 | 1 | `operation_take_over_8_mebibytes` | none: It copies bytes from one folder and hashes them on the way. That no link leads out of the folder and that nothing half written gets a name are facts about the disk, and tests look there. |
| `working_copy` | 1 | 2 | 1 | 1 | `operation_working_copy_8_mebibytes` | `Weapon.Images.no_part_is_copied`, `Weapon.Images.whole_needs_everything` |
| `source` | 2 | 1 | 2 | 1 | `operation_source_200_statements` | `Weapon.Cases.a_part_never_becomes_the_whole`, `Weapon.Cases.nothing_needs_all` |
| `state` | 1 | 2 | 2 | 3 | `operation_state_200_statements` | `Weapon.Cases.accepted_cites_what_is_there`, `Weapon.Cases.a_missing_line_refuses`, `Weapon.Cases.a_missing_artifact_refuses` |
| `review` | 2 | 1 | 2 | 2 | `operation_review_200_statements` | `Weapon.Cases.a_judgement_stays`, `Weapon.Cases.verified_was_authorized_and_performed`, `Weapon.Evidence.an_agent_is_no_second_person` |
| `report` | 2 | 3 | 1 | 1 | `operation_report_200_statements` | `Weapon.Cases.a_part_never_becomes_the_whole`, `Weapon.Cases.nothing_needs_all`, `Weapon.Evidence.two_were_verified` |
| `gather` | 4 | 1 | 1 | 1 | `operation_gather_1000_lines` | `Weapon.Arsenal.a_lookup_sends_nothing`, `Weapon.Tools.open_world_never_runs` |
| `handle` | 1 | 1 | 1 | 1 | `operation_handle_200_statements` | `Weapon.Handling.a_receipt_follows_its_handover`, `Weapon.Handling.every_entry_is_sound`, `Weapon.Handling.nothing_entered_is_lost` |
| `witness` | 3 | 1 | 1 | 2 | none: Nearly all of its time is the program of the witness and `ssh-keygen`, which checks the signature. weapon's own share is reading the case, which the benchmark of `case` measures. | `Weapon.Evidence.a_witness_never_signs_two_pasts`, `Weapon.Evidence.a_shorter_case_is_not_signed` |
| `export_case` | 3 | 1 | 1 | 1 | `operation_export_case_200_statements` | `Weapon.Evidence.holds_is_whole`, `Weapon.Evidence.nothing_holds_by_itself`, `Weapon.Evidence.a_contradiction_shows` |
| `measure` | 1 | 1 | 1 | 1 | none: Nearly all of its time is four questions to the management system. weapon's own share is reading and writing the case, which the benchmarks of `case` and `handle` measure. | `Weapon.Measures.two_persons_send`, `Weapon.Measures.no_blind_repeat`, `Weapon.Measures.at_most_one_may_have_happened` |
| `measure_state` | 1 | 1 | 1 | 1 | none: Nearly all of its time is the questions to the management system. weapon's own share is reading and writing the case, which the benchmarks of `case` and `handle` measure. | `Weapon.Measures.accepted_was_there`, `Weapon.Measures.an_end_stays` |
| `forget_case` | 3 | 2 | 1 | 1 | `operation_forget_case_200_statements` | none: It compares the title and deletes one folder. That the folder is gone is a fact about the disk, and a test looks there. |
<!-- /operations -->
