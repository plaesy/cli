# 11-incumbent audit coverage report

**Assessment date:** 2026-12-10 (UTC+07:00)
**Scope:** the 11 incumbents named by `high_chore-complete-evidence-backed-feature-audit-for-11-incumbents`: Hermes Agent, DeepSeek Harness, Nimbalyst, Orca, Craft Anything, FigCraft, DeckCraft, WordCraft, Paperclip, Herald OS, and OpenProject.
**Purpose:** close objectively verifiable coverage/index gaps without promoting discovery evidence to parity, release approval, or implementation scope.

## Method and evidence boundary

This report checks the canonical audit vault paths, ledger/inventory presence, stable inventory row counts, duplicate-ID conditions, immutable revision references, and whether each ledger records a license/edition boundary. It reads existing audit artifacts; it does not re-run upstream builds/tests, modify upstream checkouts, or infer behavior from a missing row. `documented`, `source-reviewed`, `test-read`, `test-executed`, `runtime-verified`, and `UNKNOWN` remain distinct in the product ledgers.

The report is an index and coverage reconciliation, not a replacement for the missing owner-approved release/source register or feature-measurement framework. Existing candidate RP/task mappings remain conditional unless the product ledger says otherwise.

## Coverage reconciliation

| Product | Ledger | Feature inventory | Pinned revision in ledger | Inventory rows | `sebagian` | `ada` | Duplicate inventory IDs | License/edition boundary recorded |
|---|---:|---:|---|---:|---:|---:|---:|---|
| Hermes Agent | yes | yes | `40d1e95f37e409f9f618f32c170661c66b86a4f4` | 608 | 35 | 0 | 0 | yes; scope/edition limitations remain documented UNKNOWN |
| DeepSeek Harness | yes | yes | `39163dd30f703a79079e2d2446545cff3c453738` | 153 | 6 | 0 | 0 | yes; package/license boundary is bounded |
| Nimbalyst | yes | yes | `30482d5b719cd7609fb02645008c2f5088565ab9` | 661 | 27 | 0 | 0 | yes; edition/support details remain UNKNOWN |
| Orca | yes | yes | `65c84d41101e2e6255f64155985de873fc81c902` | 451 | 14 | 0 | 0 | yes; license/edition remains UNKNOWN in the bounded slice |
| Craft Anything | yes | yes | `ba46f341abf0c31e83d050bbc0f0d7ebba295367` | 442 | 9 | 0 | 0 | yes; material license/edition uncertainty remains explicit |
| FigCraft | yes | yes | `e1883565479f3c763488fe0d7a149fafee33ebb9` | 239 | 6 | 0 | 0 | yes; license/edition boundary is bounded |
| DeckCraft | yes | yes | `5c698493bc1f7ec36f90deb29df247b93330e654` | 366 | 1 | 0 | 0 | yes; repository/license and edition limits remain bounded |
| WordCraft | yes | yes | `29d862fabca05ba1e273a60041905c5ee8a7fb52` | 488 | 1 | 0 | 0 | yes; repository/license and edition limits remain bounded |
| Paperclip | yes | yes | `7685b7a4fc00fb5469c4e1fb38b1d8ba534322af` | 265 physical rows / 250 unique IDs | 15 | 0 | 15 known duplicate IDs in the combined incumbent/Plaesy crosswalk | yes; repository license is recorded, dependency/plugin/cloud/enterprise terms remain UNKNOWN |
| Herald OS | yes | yes | `d8733e9393c7186e5e8c843ea4abc97d9173ee45` | 402 | 8 | 0 | 0 | yes; license and paid/free edition boundaries remain UNKNOWN |
| OpenProject | yes | yes | `729734e478b19b009b856c96d53eaad89d436254` | 366 | 28 | 1 | 0 | yes; GPL-3.0 repository evidence is recorded, Community/Enterprise applicability remains UNKNOWN |

**Verified coverage result:** all 11 in-scope products have both expected files, each ledger contains an immutable 40-character revision reference, and each ledger records a license/edition boundary or an explicit UNKNOWN. The inventory counts above were derived from the current files on 2026-12-10; the Paperclip duplicate IDs are intentional crosswalk evidence rows already described in its ledger/index and are not silently deduplicated.

## Stable crosswalk and deduplicated disposition

The product ledgers remain the leaf-level source for requirement/scenario/task mapping. The existing cross-product records consolidate shared work rather than creating one task per incumbent:

- Runtime/session append, torn-tail recovery, shutdown drain, and transport replay use the existing durable lifecycle/recovery work; no product-specific clone is justified.
- Provider/config composition and adapter reliability use the existing runtime adapter/conformance and shared adapter work; documented provider names do not establish credentials, availability, or parity.
- Workspace/session isolation and task tracking use the existing selected visual-workspace and work-management workflows; Nimbalyst and Orca UI/mobile/remote behavior remains bounded or UNKNOWN.
- OS file-batch permissions and partial-failure behavior use the existing approved OS workflow and shared authorization/recovery work; Herald evidence is endpoint-specific.
- Project/work-package/reporting and membership/role evidence use the existing project/portfolio and work-management workflows; OpenProject's provisional acceptance IDs remain audit inputs, not approved requirements.
- Presentation and document-authoring leaves use the existing selected authoring workflow; DeckCraft and WordCraft test-read claims remain unexecuted unless their ledgers explicitly record execution.

## Remaining blockers and UNKNOWNs

- No owner-approved release baseline is established for these 11 products; pinned revisions are discovery snapshots.
- The canonical RP-001–RP-046 source inventory and feature-measurement framework named by the task are not present in the inspected checkout/vault path. This report therefore reconciles existing ledgers and inventories but does not claim canonical register closure.
- Runtime/build/test-executed evidence, migration round trips, backup/restore/upgrade behavior, complete endpoint/tool authorization matrices, and edition entitlements remain UNKNOWN where the product ledgers say so.
- DeepSeek Harness and Orca identity/version or license boundaries remain explicitly bounded; no ambiguity was converted into a positive claim.
- Paperclip's 15 duplicate IDs are retained because its file combines incumbent feature rows with Plaesy crosswalk evidence; any future normalization requires an owner decision about inventory schema, not silent deletion.

No new implementation task is created by this report. Existing product ledgers and shared task mappings remain the authoritative next-action records.
