# Bounded audit: work management and OS automation products

**Assessment date:** 2026-12-10
**Products:** Paperclip, Herald OS, OpenProject
**Decision boundary:** discovery evidence for Plaesy workflow comparison; not parity, legal, edition, or replacement approval.

## Baselines and evidence policy

| Product | Immutable discovery snapshot | Owner-approved baseline | License / edition finding |
|---|---|---|---|
| Paperclip | `paperclipai/paperclip@7685b7a4fc00fb5469c4e1fb38b1d8ba534322af` | **UNKNOWN**; no approved target release recorded | Repository README/LICENSE evidence records MIT; dependency, plugin, cloud, paid, and enterprise terms remain **UNKNOWN** and require legal review |
| Herald OS | `iamlukethedev/Herald-OS@d8733e9393c7186e5e8c843ea4abc97d9173ee45` | **UNKNOWN**; pinned alpha discovery snapshot only | License and free/paid edition boundaries are **UNKNOWN** |
| OpenProject | `opf/openproject@729734e478b19b009b856c96d53eaad89d436254` | **UNKNOWN**; no approved target release recorded | Pinned repository LICENSE is recorded as GPL-3.0; Community/Enterprise applicability is **UNKNOWN** and requires legal review |

Evidence states used by the three ledgers are preserved: `DOC`, `DOCUMENTED`, `SOURCE`/`SRC`, `TEST-ASSERTIONS-READ`/`TEST-READ`, `TEST-EXECUTED`, and `UNKNOWN`. A read test assertion is not a run result. No upstream source was changed.

## Inspected boundary

- **Paperclip:** existing ledger and feature inventory; pinned README, product/core-concept, API, runtime, approvals, budget, routines, security, export, and external-task references; selected source/test references previously recorded by the inventory. The inventory records one narrow executed issue-create suite; all other cited test assertions are historical read evidence unless explicitly marked otherwise.
- **Herald OS:** existing ledger and feature inventory; pinned README/package identity, system bridge and architecture/security/privacy documentation, one file-batch planning/apply/permission handler slice, and selected assertion locations. No isolated upstream runtime was available for this audit.
- **OpenProject:** existing ledger and feature inventory; pinned README/user/admin/API indexes, selected project/work-package, membership/role, query/view, time-entry, and operational API slices. The existing inventory records no usable Ruby/Bundler runtime; no product tests were run.

Uninspected or incomplete across the products: full current upstream heads, complete API/UI/tool catalogues, complete endpoint-specific authorization matrices, runtime behavior, packaging/distribution, backup/restore/upgrade, migration round trips, retention/SLOs, complete dependency and asset licenses, and edition entitlements. These remain **UNKNOWN**, not negative findings.

## Capability ledger disposition

The detailed per-product ledgers remain the canonical leaf records:

- [Paperclip ledger](../paperclip/README.md) and [feature inventory](../paperclip/features/README.md)
- [Herald OS ledger](../herald-os/README.md) and [feature inventory](../herald-os/features/README.md)
- [OpenProject ledger](../openproject/README.md) and [feature inventory](../openproject/features/README.md)

The ledgers provide stable capability IDs, immutable upstream citations, evidence state, inspected boundary, candidate Plaesy mapping, migration impact, and a deduplicated disposition. Candidate acceptance statements are proposals only; they do not authorize implementation.

## Cross-product work-management findings

| Finding | Evidence state | Bounded conclusion | Disposition |
|---|---|---|---|
| Durable task hierarchy, assignment, dependencies, status, and work-package behavior | `DOCUMENTED`/`SRC`/`TEST-READ` across the ledgers; Plaesy partial mappings are listed in each product gap file | Comparable concepts exist, but schemas, lifecycle semantics, conflict behavior, and runtime enforcement are not equivalent | Keep under shared work-management/governance contracts; do not clone one implementation task per incumbent |
| Approvals, budgets, tool/action policy, and audit attribution | Paperclip documented/source-reviewed slices; Herald file-batch permission slice; OpenProject selected membership/role cases | Permission evidence is endpoint/tool-slice specific. Product-wide RBAC or universal authorization cannot be inferred | Map to shared RP-007/RP-008/RP-009-style identity, policy, and adapter work; retain product-specific unknowns |
| Project/portfolio/agile/scheduling/time/reporting | OpenProject ledger has selected project, work-package, query/view, and time-entry evidence; agile/Gantt/portfolio operations are incomplete | No owner-approved project/portfolio workflow baseline exists in this audit | Keep conditional on owner-selected workflow; no implementation task from discovery alone |
| OS automation and host diagnostics | Herald file-batch plan/apply/permission rows are bounded source/test-read evidence; broader host tools are documented only | Plan/apply behavior, transactionality, rollback, host matrix, and uniform permissions are not proven | Keep under the selected approved OS workflow only; do not generalize file-batch behavior to all tools |
| Migration, operations, and edition boundaries | Mostly `UNKNOWN` in all three ledgers | No evidence supports cutover, compatibility, restore, or commercial-edition claims | Requires owner-approved baseline plus isolated runtime/operations evidence before parity assertions |

## RP/task disposition

| Requirement/work item | Disposition |
|---|---|
| Work-management and governance workflow | Existing `high_feature-deliver-selected-work-management-and-governance-workflow`; this audit supplies evidence and does not create a duplicate |
| Approved OS automation workflow | Existing `high_feature-deliver-selected-approved-os-automation-workflow`; Herald evidence is conditional input, not proof of the Plaesy workflow |
| Project/portfolio workflow | Existing `high_feature-deliver-selected-project-portfolio-management-workflow`; remains conditional on owner scope and baseline |
| Shared identity, authorization, secrets, adapter, and recovery work | Use the existing shared tasks mapped in the product ledgers; do not create product-specific duplicates |
| Unresolved source recovery / approved baselines | Dependency `high_chore-recover-and-compare-incumbent-research` and the broader incumbent-audit tasks remain relevant; no claim of completion is made here |

Every relevant row in the three ledgers has either an existing shared task/disposition, an owner-decision dependency, explicit out-of-domain treatment, or **UNKNOWN**. No new implementation task is recommended from this bounded evidence.

## Reproducible checks and limitations

Checks run in the Plaesy repository checkout on 2026-12-10:

1. Repository state and branch inspection: `git -C C:/Users/User/repository/github.com/plaesy/cli status --short --branch`.
2. Vault task and audit inventory inspection with `find`.
3. No-mutation task validation: `env PLAESY_VAULT_ROOT='C:/Users/User/_' PLAESY_PROJECT_KEY='plaesy-cli' target/debug/plaesy.exe --plain tasks validate high_chore-audit-work-management-and-os-products` — passed; task remained `backlog`.
4. Markdown validation for changed audit files: `target/debug/plaesy.exe --plain validate markdown <changed-files> --no-baseline` — passed with zero violations.
5. Local-link/task-integrity check: `env PLAESY_VAULT_ROOT='C:/Users/User/_' PLAESY_PROJECT_KEY='plaesy-cli' target/debug/plaesy.exe --plain tasks check high_chore-audit-work-management-and-os-products` — blocked by 22 pre-existing missing references in the vault `plan.md` (listed by the command).

The mutating form `tasks validate --run <stable-task-id>` was not run against the real vault because this task explicitly forbids moving task status and a passing run may move `backlog` to `review`. No Paperclip, Herald OS, or OpenProject upstream test suite was run in this audit. Any unavailable upstream checkout, runtime, credential, or edition evidence is **UNKNOWN**; no secrets were collected or written.

## Recommendation

Treat this audit as complete only for the bounded discovery deliverable: three pinned ledgers, explicit unknowns, source/edition boundaries, and deduplicated dispositions. Keep the task status unchanged until a reviewer reconciles the exact validation output and decides whether the missing owner-approved baselines, source-recovery evidence, or runtime tests block the parent program.
