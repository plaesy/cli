---
spec: plaesy-gaps
topic: ux-ux-gateway-003-interval-help-text-misdescribes-what-the-flag-does
title: UX-GATEWAY-003: --interval help text misdescribes what the flag does
phase: implement
status: backlog
---

# UX-GATEWAY-003: --interval help text misdescribes what the flag does

## Goal

Fix UX-GATEWAY-003 as described in the Recommendation, and add a regression test that fails before the fix.

Proses: lihat operations/sop/gap-closure.md

## Scope

- Change only the behaviour named in Location and Recommendation.
- Add the regression test `gap_ux_gateway_003` in `plaesy-interface-cli` (see Acceptance criteria).

## Non-goals

- Do not edit the gap audit file or change its IDs.
- Do not change unrelated modules.

## Dependencies

- None recorded in the gap row.

## Location

`crates/plaesy/interface/cli/src/cli/gateway.rs:35-37` (`--interval` help: "Seconds between polls"), `crates/plaesy/interface/cli/src/cli/chat_agents.rs:191-199` (the listener wakes on writes to `.plaesy`; `interval` is only the fallback).

## Trigger condition

A user tunes `--interval` expecting the poll rate to change.

## Principle violated

Principle: `--help` is authoritative, so its text must describe what the flag does.

## Severity

1 (priority `low`). Scale 0 to 4 as defined in the gap file header.

## Evidence

source-reviewed

## Status in gap file

open

## Recommendation

Reword the help: "fallback check interval, used when file watching is unavailable".

## Source

- Gap file: `projects/plaesy-cli/audits/plaesy/gaps/ux.md` row `UX-GATEWAY-003` (line 43).
- Gap status stays `open` until this task is done and the reproduction is re-run (SOP steps 5 and 6).
- Code revision reviewed in the gap file: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`.

## Acceptance criteria

- Reproduction check `gap_ux_gateway_003` exists in `plaesy-interface-cli` and passes (contracts.json, item `reproduce-gap`).
- The behaviour in the Trigger condition no longer occurs, as shown by that test.
- The file and line range cited in Location are the only code changed for this gap, unless the Recommendation says otherwise.
