# Agent runtime/workspace products — bounded recovery index

**Purpose:** recovery index for the four products in `high_chore-audit-agent-runtime-and-workspace-products`. The canonical source-inventory/framework/gap-register files named by prior audit links were not present in the editable vault checkout, so this file is separately named and is **not** a replacement for that register.

**Audit date:** 2026-12-10. **Plaesy revision inspected:** `a2f2a963888f7729de99f55cf67eaf20691fa429` (working checkout; no build or test was run for this audit). **Evidence rule:** `documented`, `source-reviewed`, and `test-read` are not execution. Runtime, build, and test-executed claims remain `UNKNOWN` unless explicitly recorded elsewhere.

## Missing canonical register

- Expected source/framework/gap-register links such as `replacement-source-inventory.md` and `docs/platform/audits/<product>.md` were not available in the editable checkout or vault inventory inspected for this task.
- Existing product inventories and ledgers were used as bounded recovery evidence. Their pinned upstream links are immutable SHA URLs; historical local archives are not treated as fresh source verification.
- No source checkout for any incumbent was modified. No credentials, hosted-service capability, realtime delivery, idle-session wake, or cross-host execution is inferred from documentation alone.

## Product identity and evidence boundary

| Product | Pinned discovery revision | License / identity evidence | Inspected boundary | Uninspected / UNKNOWN |
|---|---|---|---|---|
| Hermes Agent | `40d1e95f37e409f9f618f32c170661c66b86a4f4` | Nous Research Hermes Agent; MIT is recorded in the pinned README/LICENSE evidence in [ledger](../hermes-agent/README.md#identity-license-and-evidence-limitations). | Selected docs, API/runtime source slices, and selected test assertions recorded in [ledger](../hermes-agent/README.md). | Current checkout freshness, complete source/test corpus, runtime/build, hosted integrations, and release approval. |
| DeepSeek Harness | `39163dd30f703a79079e2d2446545cff3c453738` | `deepseek-ai/deepseek-harness`; MIT and package identity are recorded in the pinned inventory [header](../deepseek-harness/features/README.md#inventaris-fitur-deepseek-harness). | Pinned docs, package README summaries, selected persistence/profile/session source and test assertions in [ledger](../deepseek-harness/README.md). | Full package/plugin/provider/UI/platform matrix, runtime/build, credentials, migration against real data, and release approval. |
| Nimbalyst | `30482d5b719cd7609fb02645008c2f5088565ab9` | Nimbalyst repository; MIT and changelog version `0.84.1` are recorded in the pinned inventory [header](../nimbalyst/features/README.md#inventaris-fitur-nimbalyst). | `docs/FEATURE_INVENTORY.md`, README, custom tracker guide, tree listing, and Plaesy comparison notes in [ledger](../nimbalyst/README.md). | Upstream implementation/tests, installed app, runtime/build, mobile pairing/notifications, sync semantics, and release approval. |
| Orca | `65c84d41101e2e6255f64155985de873fc81c902` | `stablyai/orca`; identity and commit are recorded in the pinned inventory [header](../orca/features/README.md#inventaris-fitur-orca-stablyaiorca). License/edition remains UNKNOWN because no license text was captured in the bounded evidence. | README/docs plus bounded `src/` and CLI-help source matching recorded in [inventory](../orca/features/README.md). | License confirmation, mobile/cloud/relay services, external-provider behavior, install/update, runtime/build, and release approval. |

## Stable leaf crosswalk and candidate acceptance scenarios

These are bounded leaves, not exhaustive product parity. Every scenario is observable and names the evidence state; no test is claimed executed.

| Leaf ID | Product / observable behavior | Immutable evidence | Evidence state | Plaesy mapping / next action |
|---|---|---|---|---|
| `HERMES-RUNTIME-001` | Authenticated API admission resolves a named profile and rejects missing/invalid credentials before agent work. | [Hermes ledger API leaf](../hermes-agent/README.md#bounded-accepted-leaves-pinned-discovery-snapshot), pinned `gateway/platforms/api_server.py`. | source-reviewed; test execution UNKNOWN | Shared task `high_chore-specify-versioned-project-task-run-artifact-and-event-contracts`; acceptance: valid admission, invalid rejection, retry after configuration. No product-specific task. |
| `HERMES-RUN-002` | Live run transport expiry detaches SSE without ending run state or freeing capacity. | [Hermes SSE leaf](../hermes-agent/README.md#bounded-accepted-leaves-pinned-discovery-snapshot), pinned `api_server_runs.py` and cited test. | source-reviewed + test-read; not executed | `critical_feature-implement-durable-task-run-lifecycle-and-recovery`; execute isolated lifecycle scenario before any parity claim. |
| `DSH-SESSION-001` | Append-only session events reconstruct committed model-visible context; crash-loss boundary before settlement is documented. | [DeepSeek ledger leaf](../deepseek-harness/README.md#leaf-evidence-ledger), pinned session persistence docs/source. | documented + source-reviewed; runtime UNKNOWN | `high_feature-implement-durable-run-append-retry-torn-tail-recovery-and-shutdown-drain`; inspect migration/error assertions and run only under approved acceptance scope. |
| `DSH-PROFILE-002` | Ordered profile bundles/patches and CLI overlays are composed with precedence and reload/reconciliation assertions. | [DeepSeek profile leaf](../deepseek-harness/README.md#leaf-evidence-ledger), pinned architecture and profile tests. | documented + source-reviewed + test-read; not executed | Shared runtime/config adapter work; no unique task. Validate precedence, removal, and restart/hot-reload separately. |
| `NMB-WORKSPACE-001` | Parallel agent sessions are searchable/resumable and can be isolated in separate git worktrees. | [Nimbalyst ledger](../nimbalyst/README.md#evidence-boundary-and-disposition) and inventory row NMB-007 at pinned SHA. | documented only; source/runtime UNKNOWN | Candidate workflow `RP-043`; compare against Plaesy `chat_history` and `adapter/worktree` tests without inferring parallel runtime behavior. |
| `NMB-TRACKER-002` | Human and agent edit task/tracker files in the workspace; custom tracker definitions are YAML files under `.nimbalyst/trackers/`. | [Nimbalyst inventory](../nimbalyst/features/README.md#inventaris-fitur-nimbalyst), rows NMB-652–661. | documented only; source/runtime UNKNOWN | Candidate workflow `RP-043`; map to existing `support/tasks` evidence, preserving UI/sync/agent-tool unknowns. |
| `ORC-ORCH-001` | Worker task creation/update, exclusive claim, dispatch status, gate approval, and durable relay acknowledgement are documented/source-matched slices. | [Orca inventory](../orca/features/README.md#inventaris-fitur-orca), rows ORC-356, ORC-360, ORC-361, ORC-373, ORC-443–447. | source-reviewed for Orca; Plaesy comparison is test-read/partial where cited; not executed | Shared relay/run/policy/worktree work. Acceptance must separately observe claim conflict, gate denial, ack retry, and recovery; no Orca-specific clone task. |
| `ORC-REMOTE-002` | Remote relay/cloud/mobile continuation while the local laptop is unavailable. | Orca inventory's explicit UNKNOWN section, including relay/cloud/mobile limits. | UNKNOWN | Conditional remote-runtime row only; require executable authenticated transport and liveness evidence before mapping or implementation. |

## Deduplicated dispositions

1. Durable run/session append, torn-tail recovery, shutdown drain, and transport replay remain one shared lifecycle contract; do not create four product-specific tasks.
2. Runtime/provider/config composition remains one adapter/conformance area; documented provider names do not prove credentials, availability, or parity.
3. Worktree/session isolation and workspace/task tracking remain shared workflow evidence; Nimbalyst and Orca UI/mobile/remote claims remain bounded or UNKNOWN.
4. Remote, mobile, relay, realtime, and idle-wake behavior require direct executable evidence and owner-selected scope; no implementation recommendation is made from these rows.
5. The missing canonical register is an explicit blocker. This recovery index is provenance-limited and must be reconciled with the canonical register if it becomes available.

## Validation notes

- Product folders contain `README.md` and `features/README.md`; no stray `features.md` was created.
- Inventory rows use stable product prefixes and immutable SHA-based links. `sebagian` evidence is documented in each inventory's evidence section; no `ada` status is introduced here.
- Markdown links to the four product folders are relative to this file and resolve within the audit vault. Cross-repository source links remain the immutable URLs recorded in the inventories.
