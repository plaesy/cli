# Canonical cross-incumbent capability inventory

**Status:** bounded canonical recovery inventory; checked in for crosswalk and review, not an exhaustive parity claim.

**As-of date:** 2026-12-10. **Plaesy checkout:** `07784e2f9c2b11f116a309d67d7c882953495720` (working tree). **Task:** `high_chore-produce-canonical-cross-incumbent-capability-inventory`.

## Evidence boundary

This inventory reconciles only evidence already present in the repository history and the editable vault audit artifacts. The task-named registers `docs/platform/replacement-source-inventory.md`, `feature-measurement-framework.md`, `feature-gap-register.md`, and `replacement-backlog.md` are absent from the current checkout and from the editable vault project. Historical copies and sibling-worktree copies were inspected read-only; they are not restored or edited here. The absent-register condition is therefore preserved as a blocker, not silently repaired.

The detailed machine-readable rows are in [`canonical-cross-incumbent-capability-inventory.tsv`](canonical-cross-incumbent-capability-inventory.tsv). Every row keeps a pinned source SHA, source location, observable behavior, limits/failure semantics, evidence state, Plaesy baseline, requirement/task trace, disposition provenance, next action, and open questions. `UNKNOWN` means the bounded evidence did not establish the claim. `documented`, `source-reviewed`, and `test-read` are not execution. No incumbent build or test was run for this documentation task.

## Product coverage ledger

| Product | Pinned discovery SHA | Existing evidence artifact | Bounded state | Explicit unknown boundary |
|---|---|---|---|---|
| Hermes Agent | `40d1e95f37e409f9f618f32c170661c66b86a4f4` | vault `audits/hermes-agent/README.md` and `features/README.md`; historical source inventory | Partial | Current release, complete source/tests, runtime/build, hosted integrations, queue/retry, approval and deployment matrix |
| Paperclip | `7685b7a4fc00fb5469c4e1fb38b1d8ba534322af` | vault `audits/paperclip/README.md` and `features/README.md` | Partial | Full endpoint/auth matrix, runtime beyond cited tests, migration, operations, edition and release baseline |
| DeepSeek Harness | `39163dd30f703a79079e2d2446545cff3c453738` | vault `audits/deepseek-harness/README.md` and `features/README.md` | Partial | Full package/plugin/provider/UI matrix, runtime/build, credentials, migration and shutdown behavior |
| Nimbalyst | `30482d5b719cd7609fb02645008c2f5088565ab9` | vault `audits/nimbalyst/README.md` and `features/README.md` | Partial | Upstream runtime/tests, mobile pairing/notifications, sync semantics, migration and release approval |
| Orca | `65c84d41101e2e6255f64155985de873fc81c902` | vault `audits/orca/README.md` and `features/README.md` | Partial | License, live remote/cloud/mobile transport, external-provider behavior, install/update and runtime/build |
| Craft Anything | `ba46f341abf0c31e83d050bbc0f0d7ebba295367` | vault `audits/craft-anything/README.md` and `features/README.md` | Partial | Tool-by-tool runtime, scoring, consent, project lifecycle, migrations and parity acceptance |
| FigCraft | `e1883565479f3c763488fe0d7a149fafee33ebb9` | vault `audits/figcraft/README.md` and `features/README.md` | Partial | Leaf command inventory, format fidelity, collaboration/auth, platform matrix, migrations and runtime |
| DeckCraft | `5c698493bc1f7ec36f90deb29df247b93330e654` | vault `audits/deckcraft/README.md` and `features/README.md` | Partial | Leaf command and PPTX fidelity, playback/platform behavior, migration and runtime |
| WordCraft | `29d862fabca05ba1e273a60041905c5ee8a7fb52` | vault `audits/wordcraft/README.md` and `features/README.md` | Partial | Leaf command/format coverage, DOCX fidelity, platform behavior, migration and runtime |
| Herald OS | `d8733e9393c7186e5e8c843ea4abc97d9173ee45` | vault `audits/herald-os/README.md` and `features/README.md` | Partial | License/edition, OS matrix, runtime enforcement, packaging and complete tool behavior |
| OpenProject | `729734e478b19b009b856c96d53eaad89d436254` | vault `audits/openproject/README.md` and `features/README.md` | Partial | Complete modules/API/auth matrix, runtime/build, edition applicability, migration and operations |

The product inventories remain the detailed incumbent evidence. Their raw row counts are not treated as proof of exhaustive coverage. The current vault's comparative gap analysis also covers products outside this task's 11-product scope; those extra products are not promoted into this canonical 11-incumbent inventory.

## Deduplication and dispositions

- Durable run/session append, torn-tail recovery, shutdown drain, and transport replay are one shared lifecycle family (`CCI-SHARED-RUN-001`) with product-specific rows retained.
- Authentication, authorization, approvals, tool policy, budgets, secrets, and audit attribution are one shared control family (`CCI-SHARED-AUTH-001`), but endpoint/tool evidence is not generalized into universal RBAC.
- Worktree/session isolation and workspace tracking are one shared workflow family (`CCI-SHARED-WORKSPACE-001`); UI, mobile, remote, and conflict semantics remain distinct or `UNKNOWN`.
- Remote, mobile, relay, realtime, and idle-wake behavior remain `UNKNOWN` without executable authenticated transport and receiver/liveness evidence (`CCI-SHARED-REMOTE-001`).
- No product-specific duplicate implementation task is created by this inventory. Existing canonical tasks are referenced in the TSV; mappings are provisional unless the task itself is already canonical in `.plaesy/spec/plaesy-agent-platform/README.md`.

## Requirement coverage

R1–R16 are canonical in `.plaesy/spec/plaesy-agent-platform/README.md`. The TSV maps evidence-backed capability families to R1–R15 where the bounded evidence supports a relationship. R2, R13, R14, R15, and R16 remain program requirements with owner, architecture, or implementation evidence not supplied by incumbent audits; they are not promoted to product capability claims. Unmapped or unresolved requirement work remains in the canonical spec traceability table and named backlog tasks.

## Reproducible validation

Run from the repository root:

```sh
python3 scripts/validate_canonical_inventory.py
```

The validator checks TSV schema, stable ID uniqueness, product target coverage, pinned SHA format, allowed evidence/disposition values, required `UNKNOWN` preservation, requirement/task reference syntax, and reports counts. It is a structural audit only; it does not prove product behavior, parity, or owner approval. The attached output is [`canonical-cross-incumbent-capability-inventory-validation.md`](canonical-cross-incumbent-capability-inventory-validation.md).

Focused Markdown validation is required for this file and the validation report. `git diff --check` is also required. The exact outputs are recorded in the validation report.

## Blockers and next actions

1. Restore or provide the editable canonical source/framework/gap registers before claiming that this recovery-limited inventory supersedes them.
2. Provide the intended Studio/deployment source paths for Plaesy baseline verification; absent paths remain `UNKNOWN`.
3. Obtain owner-approved target releases, selected comparison workflow, and unresolved R2/R13/R16 decisions before promoting any provisional mapping.
4. Run only mapped incumbent/Plaesy acceptance scenarios; documentation and read assertions must not be reported as executed behavior.
