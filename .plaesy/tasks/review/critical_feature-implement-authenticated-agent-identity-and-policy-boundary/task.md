---
spec: plaesy-agent-platform
topic: plaesy-agent-platform
title: Implement authenticated agent identity and policy boundary
phase: implement
status: review
---

# Implement authenticated agent identity and policy boundary

## Goal

Enforce least-privilege agent/task/project/tool authorization for the selected workflow, including revocation.

## Scope

- Implement only after the identity hierarchy and threat boundary are approved. Authenticate agent principal; scope grants to project/task/runtime tools; protect secrets; audit allow/deny; implement revocation at execution boundary. Use synthetic principals and credentials in tests.

## Non-goals

- Do not silently broaden beyond the selected first workflow.

- Do not change upstream source code.
- Do not claim completion without linked evidence and focused test results.

## Deliverables

- Implemented identity/policy path with focused allow/deny/revocation/security tests and threat notes.

## Dependencies

- Owner decisions; child workflow spec.

## Acceptance criteria

[ ] Unauthenticated and cross-project requests are denied.

- [ ] Allowed scoped action succeeds; out-of-scope tool/action is denied before side effect.

- [ ] Revoked principal cannot perform subsequent action.
- [ ] Synthetic secret does not appear in unauthorized logs/errors/exports.

- [ ] Focused security tests pass.

## Parallel execution

- Lane: B (identity, policy and secrets)
- Owned paths (exclusive write): `src/identity/` (new: principals, grants, revocation), `src/authz/` (new: action checks). Assigned 2026-11-19 from the approved child spec, section 9.
- Integrator-only shared files, never edited inside a task: `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/cli/mod.rs`, `.github/workflows/ci.yml`, `rust-toolchain.toml`
- Focused tests: `cargo test --locked identity_policy` passes with a non-zero test count.
- Claim rule: claim only when every dependency in `issue.json` is `done` and no unassigned-owner marker remains. Work in its own `git worktree` and branch.

## Progress (2026-11-19)

Implemented: principals, grants, revocation, audited authz (VS-04, VS-05, VS-14), JSON persistence with restart test. Threat model draft: `.plaesy/spec/first-replacement-vertical-slice/threat-model.md` (owner review pending). Remaining: owner review of the threat model. Status stays backlog until every acceptance criterion passes.

## Progress (2026-12-01)

Focused tests on workspace HEAD `e204658e4a4091d2207e9998d414d87fb588ae13`: `cargo test --locked -p plaesy-domain-identity identity_policy` passed 7/7, covering unknown principal denial, cross-project denial, missing tool grant, revocation on next action, JSON persistence/restart, and grant/revoke record integrity. `cargo test --locked -p plaesy-domain-workflow identity_policy` matched 0 tests; it is not evidence for this task.

Remaining acceptance evidence: authenticate requests at the actual service boundary, prove out-of-scope actions are denied before every relevant side-effect path, verify synthetic-secret absence from unauthorized errors/logs/exports, and obtain owner review of `.plaesy/spec/first-replacement-vertical-slice/threat-model.md`. Keep in review.
