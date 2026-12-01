---
spec: plaesy-agent-platform
topic: chore-specify-identity-tenancy-threat-model-and-authorization-contracts
title: Specify identity, tenancy, threat model, and authorization contracts
phase: implement
status: review
---

# Specify identity, tenancy, threat model, and authorization contracts

## Goal

Rancang model principal, scope, otorisasi, revocation, secrets, approval, audit, dan threat model untuk workflow yang dipilih.

## Scope

- Tidak mengimplementasikan autentikasi atau mengasumsikan hierarchy organisasi/tenant yang belum disetujui.

## Non-goals

- Tidak mengimplementasikan autentikasi atau mengasumsikan hierarchy organisasi/tenant yang belum disetujui.

- Do not infer parity or mark work complete without execution evidence.

## Deliverables

- Threat model, matriks aksi/izin, boundary trust, skenario abuse, kontrak revocation dan audit.

## Dependencies

- `high_chore-owner-decisions-for-first-replacement-slice` where decisions affect scope; document UNKNOWN blockers.

- Relevant audit/baseline tasks and approved spec/contract; do not begin dependent implementation before these are satisfied.

## Acceptance criteria

- [x] Mahbub explicitly approved the baseline in the project conversation: one organization, shared self-hosted profile, and project-scoped principals. This approval does not cover multi-host/public deployment, external provider credentials, side effects, or operational limits. Broader tenancy and deployment details remain UNKNOWN/deferred with accountable roles and review triggers.

- [x] Threat model mencakup allow/deny, privilege escalation, revocation, secret access, approval, cross-project isolation, audit evidence, transport boundary, mitigasi/residual risk, dan test IDs: `.plaesy/spec/first-replacement-vertical-slice/threat-model.md`.
- [x] Negative/security cases dijalankan: `cargo test --locked -p plaesy-domain-identity identity_policy`, `cargo test --locked -p plaesy-domain-identity approval_secret`, `cargo test --locked -p plaesy-interface-cli agent_auth`, `cargo test --locked -p plaesy-interface-cli agent_http`, dan `cargo test --locked -p plaesy-adapter-relay shared_messaging`.
- [x] Deployment gate is documented: assign named operational approvers before production deployment, public/network bind, multi-host support, or enabling external provider credentials/side effects. This task records role-level residual-risk owners and review triggers; named operational assignment is required only before those future deployment changes, not a claim that they are approved now.

## Progress (2026-12-01)

Re-ran the contract's five focused security commands on workspace HEAD `e204658e4a4091d2207e9998d414d87fb588ae13`. Results: identity policy 7/7; approval/secret redaction 4/4; CLI auth 6/6; CLI HTTP 28/28; shared messaging 19/19. All commands exited successfully. This verifies those focused tests at current HEAD; it does not approve broader deployment, multi-host, external credentials, or side effects.
