# Creative authoring products capability audit — bounded family slice

**Status:** Completed bounded evidence audit; not an exhaustive parity claim, approved scope, release baseline, or cutover decision. The family contains Craft Anything, DeckCraft, FigCraft, and WordCraft. Evidence is carried forward from the product ledgers and the canonical audit vault; no upstream checkout was modified and no upstream build, test, or runtime session was run for this family pass.

## Scope and evidence boundary

- **Canonical inventory:** `C:/Users/User/_/projects/plaesy-cli/audits.md` and the four product inventories under `C:/Users/User/_/projects/plaesy-cli/audits/`. The inventory index records raw row counts and `sebagian` counts; it is discovery evidence, not a release baseline.
- **Products and pinned discovery revisions:** Craft Anything `ba46f341abf0c31e83d050bbc0f0d7ebba295367`; DeckCraft `5c698493bc1f7ec36f90deb29df247b93330e654`; FigCraft `e1883565479f3c763488fe0d7a149fafee33ebb9`; WordCraft `29d862fabca05ba1e273a60041905c5ee8a7fb52`. None is recorded as an owner-approved target release in the inspected evidence.
- **Inspected local ledgers:** `C:/Users/User/_/projects/plaesy-cli/audits/craft-anything/README.md`, `C:/Users/User/_/projects/plaesy-cli/audits/deckcraft/README.md`, `C:/Users/User/_/projects/plaesy-cli/audits/figcraft/README.md`, and `C:/Users/User/_/projects/plaesy-cli/audits/wordcraft/README.md`. The absolute vault paths are authoritative because the canonical audits are outside this checkout.
- **Plaesy gap evidence:** `C:/Users/User/_/projects/plaesy-cli/audits/plaesy/gaps/{craft-anything,deckcraft,figcraft,wordcraft}.md`.
- **Evidence states:** `documented`, `source-reviewed`, `test-read`, `test-executed`, `runtime-verified`, `inferred`, and `UNKNOWN` are independent. A read assertion is not an executed test. Plaesy status remains `UNKNOWN` unless the cited baseline evidence proves the same behavior.
- **Uninspected or unresolved:** complete upstream source and tests for all four products, runtime/UI/platform behavior, format fidelity, performance/NFRs, operational/security controls, and the full Plaesy workflow baseline. Unsupported behavior stays `UNKNOWN`.

## Family inventory and disposition

| Product | Pinned revision | Inventory rows | `sebagian` / `ada` | Bounded finding | Plaesy disposition |
|---|---|---:|---:|---|---|
| Craft Anything | `ba46f341abf0c31e83d050bbc0f0d7ebba295367` | 442 | 9 / 0 | Toolkit for reverse engineering and program analysis. The ledger reviewed documentation/archive evidence only; exact source/test behavior is not established. | Mostly out of current authoring domain. Shared security, agents, providers, files, installation, plugins, and checks overlap conditionally; no unique implementation gap established. |
| DeckCraft | `5c698493bc1f7ec36f90deb29df247b93330e654` | 366 | 1 / 0 | Presentation editor. Bounded leaves cover damaged-file repair, animation-path rejection, PPTX chart/workbook round trips, GIF export, dirty-close prompting, automation, and presenter view. Evidence is documented/source-reviewed/test-read only; no execution. | Out of current domain. `DCK-005` is partial structural PPTX validation in `support/analysis`; no editing parity or new task follows. |
| FigCraft | `e1883565479f3c763488fe0d7a149fafee33ebb9` | 239 | 6 / 0 | Interface design/prototyping editor. Bounded leaves cover command registry, auto layout, vector booleans, components/variants, variables/styles, prototyping/inspect, collaboration, and MCP/control. Mostly documented; no leaf is test-executed or runtime-verified in the ledger. | Out of current domain. Partial overlaps are conditional: `design-ir`, `codegen-*`, import adapters, and sync. No unique implementation gap established. |
| WordCraft | `29d862fabca05ba1e273a60041905c5ee8a7fb52` | 488 | 1 / 0 | Word processor. Bounded MCP leaves cover formatted document mutation/readback, ordered batches, paragraph typing, invalid UTF-8 parse handling, and uncertain delivery. Assertions were read only; delivery behavior remains partly documented-only. | Out of current domain. `WRD-377` is partial DOCX structure inspection in `support/analysis`; no editing parity or new task follows. |

**Family total:** 1,535 inventory rows; 17 rows marked `sebagian`; no `ada` rows in these four product inventories. The totals are raw inventory counts, not verified behavior counts.

## Accepted leaf evidence and crosswalk

The product ledgers are the leaf-level source of truth. This family pass does not promote every inventory row into a requirement. The following bounded leaves are accepted as discovery evidence with the stated limitations:

- **Craft Anything:** `F-CRAFT-ANYTHING-001..008` in the ledger. Evidence is documented archive material; no exact source/test contract was inspected. The only relevant existing Plaesy path is the conditional investigate/build/compare workflow and shared approval/adapter work. Keep all eight conditional; do not infer reverse-engineering-tool parity.
- **DeckCraft:** `DC-FILE-OPEN-001`, `DC-ANIM-PATH-VALIDATE-001`, `DC-PPTX-CHART-ROUNDTRIP-001`, `DC-PPTX-CHART-EMBED-001`, `DC-PPTX-REPAIR-002`, `DC-EXPORT-GIF-003`, `DC-UI-CLOSE-004`, `DC-AUTOMATION-005`, and `DC-PRESENTER-006`. Source/test-read rows remain unexecuted; documented-only rows do not establish implementation. Map to the existing presentation audit owner (`RP-043`) and conditionally to the shared adapter concern (`RP-009`).
- **FigCraft:** `FC-CMD-REGISTRY-001`, `FC-AUTOLAYOUT-001`, `FC-VECTOR-BOOLEAN-001`, `FC-COMPONENT-VARIANT-001`, `FC-STYLE-VARIABLE-001`, `FC-PROTOTYPE-INSPECT-001`, `FC-COLLAB-SERVER-001`, and `FC-MCP-CONTROL-001`. The command-registry row is documented/source-reviewed; the remaining rows are primarily documented in the bounded slice. Map conditionally to the selected authoring workflow (`RP-024`) and shared adapter reliability (`RP-009`).
- **WordCraft:** `WC-MCP-AGENT-DOC-001`, `WC-MCP-BATCH-001`, `WC-MCP-TYPE-PARAGRAPHS-001`, `WC-MCP-STDIO-PARSE-001`, and `WC-MCP-DELIVERY-UNKNOWN-001`. The first three are documented/source-reviewed/test-read; stdio parsing is documented/source-reviewed; uncertain delivery is documented-only. Map conditionally to the selected document-authoring workflow (`RP-024`) and shared adapter reliability (`RP-009`).

For all four products, the cited Plaesy gap registers are the current baseline crosswalk. Their statuses are not equivalent to full parity: each product has zero `ada` rows, and the partial rows either validate a different artifact (for example, package structure rather than editing) or require equivalence review.

## Task and dependency disposition

- The family audit is the parent scope named by the existing child tasks `high_chore-audit-deckcraft-capability-ledger` and `high_chore-audit-wordcraft-capability-ledger`; those task files remain in `backlog` and were not moved.
- Existing product-specific audit tasks are not duplicated here. Craft Anything and FigCraft already have canonical ledgers and gap registers; DeckCraft and WordCraft have bounded ledgers in this checkout.
- Shared dependencies remain the existing canonical-inventory and cross-repository-baseline work, plus the conditional selected authoring workflow (`RP-024`) and shared adapter reliability (`RP-009`). No new implementation task is justified by this evidence because no owner-approved workflow and no unique Plaesy gap were established.
- Any future implementation follow-up must be gated on: owner-selected workflow, owner-approved product revision/release and license/edition basis, a complete bounded source/test review for the selected leaf, and a matching Plaesy acceptance test. Until then, these are conditional discovery leads, not requirements.

## Unknowns and decisions required

- The parent task acceptance file `high_chore-audit-creative-authoring-products` was not present in the supplied task vault or this checkout. The two available child acceptance files and existing product ledgers were used as the bounded contract; parent-specific wording remains **UNKNOWN**.
- No owner-approved replacement workflow, product inclusion decision, target release, license/edition basis, or fidelity corpus was found.
- No exhaustive source/test review, upstream execution, Plaesy runtime verification, or format-fidelity comparison was performed.
- Product-domain boundaries are not implementation decisions: Craft Anything is primarily reverse engineering; DeckCraft is presentation authoring; FigCraft is interface design/prototyping; WordCraft is document authoring. Whether any of these belongs in the selected replacement slice requires owner decision.

No upstream files were changed. No builds, focused tests, or runtime sessions were run for this audit.
