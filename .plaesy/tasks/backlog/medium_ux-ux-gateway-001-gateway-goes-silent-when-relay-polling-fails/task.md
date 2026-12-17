---
spec: plaesy-gaps
topic: ux-ux-gateway-001-gateway-goes-silent-when-relay-polling-fails
title: UX-GATEWAY-001: gateway goes silent when relay polling fails
phase: implement
status: backlog
---

# UX-GATEWAY-001: gateway goes silent when relay polling fails

## Goal

Fix UX-GATEWAY-001 as described in the Recommendation, and add a regression test that fails before the fix.

Proses: lihat operations/sop/gap-closure.md

## Scope

- Change only the behaviour named in Location and Recommendation.
- Add the regression test `gap_ux_gateway_001` in `plaesy-interface-cli` (see Acceptance criteria).

## Non-goals

- Do not edit the gap audit file or change its IDs.
- Do not change unrelated modules.

## Dependencies

- None recorded in the gap row.

## Location

`crates/plaesy/interface/cli/src/cli/chat_agents.rs:222-225` (`run_relay(...).ok()` and `parse_inbox(&raw).ok()`), `:182-186` (doc comment: relay errors are ignored)

## Trigger condition

The relay database is missing or locked, or its output cannot be parsed. The gateway prints nothing and keeps running.

## Principle violated

Principle: a background listener that stops or fails must say so, so the user knows messages are no longer arriving.

## Severity

2 (priority `medium`). Scale 0 to 4 as defined in the gap file header.

## Evidence

source-reviewed

## Status in gap file

open

## Recommendation

Print one line to stderr when a poll fails, and another when polling recovers.

## Source

- Gap file: `projects/plaesy-cli/audits/plaesy/gaps/ux.md` row `UX-GATEWAY-001` (line 30).
- Gap status stays `open` until this task is done and the reproduction is re-run (SOP steps 5 and 6).
- Code revision reviewed in the gap file: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`.
- Related gap rows: BUG-GATEWAY-003 (cross-referenced in the gap file; not merged).

## Acceptance criteria

- Reproduction check `gap_ux_gateway_001` exists in `plaesy-interface-cli` and passes (contracts.json, item `reproduce-gap`).
- The behaviour in the Trigger condition no longer occurs, as shown by that test.
- The file and line range cited in Location are the only code changed for this gap, unless the Recommendation says otherwise.
