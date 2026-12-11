# Spec: plaesy-agent-platform

This local spec index records executable task coverage for the Plaesy agent
platform program. Platform design evidence lives under `docs/platform/`; task
lifecycle records live under `.plaesy/tasks/`.

## Task index

- `high_chore-establish-local-hardware-capacity-baseline` — measured local development/test capacity is recorded in `docs/hardware-capacity-baseline-2026-12-10.md`.
- `high_chore-audit-agent-runtime-and-workspace-products` — bounded recovery audit is recorded in the vault at `projects/plaesy-cli/audits/cross-product/agent-runtime-workspace-recovery-index.md`; canonical source-register reconciliation remains blocked.
- `high_chore-audit-creative-authoring-products` — bounded capability audit is recorded in `docs/platform/audits/creative-authoring-products.md`; upstream runtime verification remains UNKNOWN.
- `high_chore-audit-nimbalyst-capability-ledger` — pinned capability ledger is recorded in `audits/nimbalyst/README.md`; source/runtime verification remains UNKNOWN.
- `high_chore-audit-work-management-and-os-products` — bounded product audit is recorded in `audits/cross-product/work-management-and-os-products.md`; owner-approved release baselines remain UNKNOWN.

- `high_chore-audit-deckcraft-capability-ledger` — bounded capability ledger is recorded in `docs/platform/audits/deckcraft.md`; upstream runtime verification remains UNKNOWN.
- `high_chore-audit-wordcraft-capability-ledger` — bounded capability ledger is recorded in `docs/platform/audits/wordcraft.md`; upstream runtime verification remains UNKNOWN.
- `high_chore-decide-design-code-ir-schema-and-target-adr` — proposed R15 IR schema and lowering contract are recorded in `docs/platform/decisions.md`; owner approval, targets, and fidelity threshold remain UNKNOWN.
- `high_chore-define-rust-domain-architecture-and-approved-deployment-boundaries` — architecture and deployment boundary ADRs are recorded with executable architecture evidence; owner approval and target deployment choices remain UNKNOWN, so the task stays blocked.
- `high_chore-establish-rust-security-and-release-quality-gates` — Rust toolchain, lockfile, deny policy, formatting, Clippy, and local test gates are present; production CI, target matrix, provenance, and owner-approved exceptions remain open.
- `high_chore-verify-install-backup-restore-and-rollback-lifecycle` — reproducible install and bounded restore checks are recorded in `docs/commands/install-lifecycle.md`; deployment backup/rollback acceptance remains UNKNOWN without target artifacts.
- `high_chore-implement-source-specific-migration-and-reconciliation-for-selected-workflow` — the conditional portability fixture is exercised by the report-only `plaesy_domain_workflow::migration` analyzer; source/version/workflow selection, apply, rollback, and owner approval remain UNKNOWN.

Deployment capacity remains `UNKNOWN` until a target profile is measured.
