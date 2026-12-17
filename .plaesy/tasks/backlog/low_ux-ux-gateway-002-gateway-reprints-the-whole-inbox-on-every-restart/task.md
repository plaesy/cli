---
spec: plaesy-gaps
topic: ux-ux-gateway-002-gateway-reprints-the-whole-inbox-on-every-restart
title: UX-GATEWAY-002: gateway reprints the whole inbox on every restart
phase: implement
status: backlog
---

# UX-GATEWAY-002: gateway reprints the whole inbox on every restart

## Goal

Fix UX-GATEWAY-002 as described in the Recommendation, and add a regression test that fails before the fix.

Proses: lihat operations/sop/gap-closure.md

## Scope

- Change only the behaviour named in Location and Recommendation.
- Add the regression test `gap_ux_gateway_002` in `plaesy-interface-cli` (see Acceptance criteria).

## Non-goals

- Do not edit the gap audit file or change its IDs.
- Do not change unrelated modules.

## Dependencies

- None recorded in the gap row.

## Location

`crates/plaesy/interface/cli/src/cli/chat_agents.rs:200-201` (`seen` starts empty, so the first `show_new` prints the whole inbox), `crates/plaesy/interface/cli/src/cli/gateway.rs:23` (help: "print each new one").

## Trigger condition

Restart `plaesy gateway serve` while the inbox holds messages. Every message prints again, with no mark between old and new.

## Principle violated

Principle: the help text is authoritative (AGENTS.md), and "new" must mean new to the user.

## Severity

1 (priority `low`). Scale 0 to 4 as defined in the gap file header.

## Evidence

runtime-verified: the relay held two messages for `alice`. `plaesy gateway serve --agent alice` printed both, and after a restart it printed both again.

## Status in gap file

open

## Recommendation

Persist the last seen message id in local state, or print a marker before the first live message.

## Source

- Gap file: `projects/plaesy-cli/audits/plaesy/gaps/ux.md` row `UX-GATEWAY-002` (line 42).
- Gap status stays `open` until this task is done and the reproduction is re-run (SOP steps 5 and 6).
- Code revision reviewed in the gap file: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`.

## Acceptance criteria

- Reproduction check `gap_ux_gateway_002` exists in `plaesy-interface-cli` and passes (contracts.json, item `reproduce-gap`).
- The behaviour in the Trigger condition no longer occurs, as shown by that test.
- The file and line range cited in Location are the only code changed for this gap, unless the Recommendation says otherwise.
