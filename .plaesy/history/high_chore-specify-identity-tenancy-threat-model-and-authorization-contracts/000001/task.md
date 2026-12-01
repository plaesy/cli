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

- [ ] Explicit owner approval of the proposed baseline (one organization, shared self-hosted profile, project-scoped principals) is still required. The broad goal does not approve subordinate tenancy/security choices. Tenancy beyond this, remote deployment, resource limits, and provider/side-effect policy remain UNKNOWN/deferred with accountable roles and review triggers.

- [x] Threat model mencakup allow/deny, privilege escalation, revocation, secret access, approval, cross-project isolation, audit evidence, transport boundary, mitigasi/residual risk, dan test IDs: `.plaesy/spec/first-replacement-vertical-slice/threat-model.md`.
- [x] Negative/security cases dijalankan: `cargo test --locked -p plaesy-domain-identity identity_policy`, `cargo test --locked -p plaesy-domain-identity approval_secret`, `cargo test --locked -p plaesy-interface-cli agent_auth`, `cargo test --locked -p plaesy-interface-cli agent_http`, dan `cargo test --locked -p plaesy-adapter-relay shared_messaging`.
- [ ] Named operational approvers/owners must be assigned before production deployment, public/network bind, multi-host support, or enabling external provider credentials/side effects; role-level owners and review triggers are documented, but no named operational assignment is asserted by this task.
