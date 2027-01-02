---
schema: feature/v1
id: cases
kind: feature
title: A case from the material to the report
short_title: Cases
weight: 47
headline: What a client handed over, what is said about it, who reviewed that, and what is still open.
summary: Keeps original documents with their hashes, statements that cite a place in them, reviews and measures, and writes a report that says what is not known.
status: stable
docs: [README.md, docs/cases.md]
rules: [project.a-case-says-what-it-rests-on, project.refusals-are-logged-and-doors-closed]
---

# A case from the material to the report

## What it does

A case follows the steps of one of the cell's services and says at any time what it still lacks. A service
can name the registers it asks, and the case then says which were not asked about everyone. A mail, a table and
the audit exports of common services are read into events for its timeline. A PDF, a Word document, a saved web page and
the text in a picture are read by programs of this machine that get no path, and the run keeps their version. An image of a disk or a packet recording is taken
over from one folder, verified on a copy, and copied for work only when it was found whole. The answer of a
call or a lookup is kept whole, with the run and the person who asked, and the case is exported to a folder that its recipient
verifies without weapon. The view Cases of `/console` leads from a statement to its line in the material and back, and shows the
way of the material, who confirmed it and what an export holds. An authorized measure is sent to the system that manages the
devices: cut one off, connect it again, or end one process. Another person starts it than the one who authorized it, and after a lost answer nothing is sent again until the system says that it failed or does not list it.

## What it does not do

It makes no image and opens no encrypted medium. It sends no measure for a script or an assistant, and was tried against a simulated management system only. It does not judge whether a document or a reviewer tells the truth, and who has the local token or one of their own reads every case. A witness confirms how far a case stood and not what is in it.

## Made of

- Commands: case
- Routes: /cases, /open_case, /case, /add_evidence, /evidence, /read_evidence, /take_over, /working_copy, /source, /state, /review, /report, /gather, /handle, /witness, /export_case, /measure, /measure_state, /forget_case
- Tools: weapon_cases, weapon_open_case, weapon_case, weapon_add_evidence, weapon_evidence, weapon_read_evidence, weapon_take_over, weapon_working_copy, weapon_source, weapon_state, weapon_review, weapon_report, weapon_gather, weapon_handle, weapon_witness, weapon_export_case, weapon_measure, weapon_measure_state, weapon_forget_case
- Functions: operate
- Topic: cases
