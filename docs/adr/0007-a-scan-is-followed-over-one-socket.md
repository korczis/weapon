---
schema: adr/v1
id: adr-0007
kind: adr
title: "A scan is followed over the socket weapon has, and stopped only with the operator's word"
status: accepted
date: 2026-12-30
tags:
  - federation
  - live
  - masscan
provenance:
  origin: authored
---

# ADR 0007: a scan is followed over the socket weapon has

weapon could start a scan and read its events page by page. A reader had to ask again and again, could
not see which jobs there are, and could not stop one. The owner asked for the whole integration on
2026-12-30, with streaming over a WebSocket and on every surface.

## Decision

- Four operations join `OPERATIONS`: `jobs`, `records`, `engagement` and `stop`. HTTP, MCP and Rhai
  are derived from them, and a command calls each.
- An operation answers once. What goes on while it is read is a frame of `/live`, the socket that the
  editor has. `follow` names a scanner and a job, and the events come as they happen.
- After every page comes `at` with a cursor. A new `follow` with that cursor goes on exactly behind
  what was told, so a lost connection costs no event and doubles none. `lean/Weapon/Follow.lean`
  proves it on a model, and a test cuts a follow after each of its frames.
- The end carries the job's state, asked from the job itself. A scanner that keeps events in memory
  says "finished" of a job that its restart cut short, and the list of events alone would look like a
  clean end.
- weapon tries nothing again by itself. A lost scanner is an `error` with the cursor; whoever follows
  decides when to go on.
- `stop` needs the scanner's cancelling tool in `allow`. A job may belong to another client of the same
  scanner, so the operator says once that weapon may end jobs there. The engagement does not decide it:
  it grants sending, and a stop sends nothing.
- `stop` answers the state that the scanner tells after it accepted the cancellation. weapon never
  says "cancelled" by itself, because the job ends later or not at all.

## Rejected

- **A second WebSocket for scans.** It would need the same door, the same token and the same limits
  again.
- **Server-sent events.** A browser's `EventSource` sends no header, so the token would stand in the
  address and in logs.
- **A stream straight from the scanner to the page.** The page would need the scanner's address and
  token, and the audit log would know nothing.

## Limits

- One socket follows at most 4 jobs and all sockets together 16. Each follow holds a thread while it
  waits for the scanner, 10 seconds at most for one answer. The pages of a scanner's tools count as one
  answer, so `silence_ms` holds however many there are.
- What waits for a reader is bounded in frames and in bytes: a page of a scanner may hold megabytes, and a
  number of frames alone let them pile up. A reader that does not read holds its follow back, and the
  follow keeps the one page it is telling. A socket that does not take a frame within 30 seconds is
  closed, whatever it showed, and its follows and its script end with it.
- A server keeps at most 64 sockets, and closes one that never showed the token after 10 silent minutes.
- A follow notices that it is to end after the page it is at, about a second when there is no news.
- What a scanner forgot is told as a number in `missed`. The records themselves are in `records`.
- Going on from a cursor assumes that the scanner's log keeps its numbers. masscan's does not over a
  restart: its new log is short, and it calls the job finished with nothing missed. So the end of a follow
  compares the records it was told with those the job counts, and asks whether the log still reaches the
  cursor. When either fails, `lost` is true, and `records` has what was found.
- The page of the scanner's events that is being told is told whole. Only a lost socket cuts one, and
  the reader then drops the events after the last cursor.
