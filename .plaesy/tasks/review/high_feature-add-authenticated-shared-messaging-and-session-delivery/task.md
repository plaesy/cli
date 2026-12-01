---
spec: plaesy-agent-platform
topic: plaesy-agent-platform
title: Add authenticated shared messaging and session delivery
phase: implement
status: review
---

# Add authenticated shared messaging and session delivery

## Goal

If the selected workflow needs inter-agent communication, implement project-authorized durable delivery with truthful acknowledgements across isolated processes/hosts.

## Scope

- Only implement if child spec requires multiple agents or hosts. Reuse existing Relay concepts; define authenticated transport, principal/project ACL, idempotency, queue/lease/ack/retry and receiver adapter semantics. Do not label polling as push/realtime or claim idle-session wake without receiver evidence.

## Non-goals

- Do not silently broaden beyond the selected first workflow.

- Do not change upstream source code.
- Do not claim completion without linked evidence and focused test results.

## Deliverables

- Authenticated service/client contract, delivery implementation and multi-process/host acceptance evidence, or documented deferral if not required.

## Dependencies

- Child spec; approved identity model and runtime adapter.

## Acceptance criteria

[ ] Unauthorized project/recipient cannot read or send messages.

- [ ] Restart, duplicate send, lost ack, offline receiver and retry produce documented states.

- [ ] Queued, runtime-accepted and acknowledged are distinct and evidence-backed.
- [ ] No credentials or lease tokens leak in ordinary output/logs.

- [ ] If not in first workflow, record explicit deferment and do not expand scope.

## Parallel execution

- Lane: C (shared messaging and delivery)
- Owned paths (exclusive write): `src/relay.rs`, `src/relay_test.rs`, `src/relay/` (new service module), `tests/relay_cli.rs`. Local Relay semantics stay unchanged unless the acceptance criteria require otherwise.
- Integrator-only shared files, never edited inside a task: `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/cli/mod.rs`, `.github/workflows/ci.yml`, `rust-toolchain.toml`
- Focused tests: `cargo test --locked shared_messaging` passes with a non-zero test count.
- Claim rule: claim only when every dependency in `issue.json` is `done` and no unassigned-owner marker remains. Work in its own `git worktree` and branch.

## Progress (2026-11-19)

At the time of this progress entry (2026-11-19), implementation included a shared inbox with idempotent delivery, lost-ack state, offline queueing, project isolation (VS-11 to VS-14), HMAC-SHA256 envelopes with nonce, send time, and replay guard (300 s proposed window), an OS credential-store-backed key source, and JSON persistence. The HTTP route was loopback-only (`src/relay/transport.rs`). TLS termination configuration and key rotation procedure remained open then; current evidence/status is recorded in the dated entry below.

## Progress (2026-12-01; evidence workspace SHA `e204658e4a4091d2207e9998d414d87fb588ae13`)

The focused `cargo test --locked -p plaesy-adapter-relay shared_messaging` run passed 19/19 tests in the evidence workspace. A separate authenticated two-client loopback HTTP E2E completed a provider round-trip; invalid credentials received HTTP 401 and both task states completed. `cargo build --locked -p plaesy` succeeded. These results are from the stated SHA and were not rerun on this documentation branch.

Remaining acceptance gaps: deployment TLS termination/configuration; authenticated project/recipient ACL across isolated hosts; durable HTTP-service behavior after process restart; offline receiver retry end-to-end; and distinct, evidence-backed queue acceptance, runtime acceptance, and receiver acknowledgement at the deployed adapter boundary. `agent serve` remains loopback-only in the inspected implementation; the local E2E does not establish multi-host delivery. Task remains in `review`; acceptance is not complete.

## Evidence provenance

The 19/19 test result and E2E/build outcomes above were recorded on the evidence workspace at commit `e204658e4a4091d2207e9998d414d87fb588ae13` on 2026-12-01. They are historical evidence, not a rerun on this documentation branch or on its current base.
