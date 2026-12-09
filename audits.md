# Audits index

Capability audits of incumbent products. They are discovery evidence, not parity claims, approved scope, or implementation tasks. Each product folder under `audits/` holds a capability ledger (`README.md`) and a feature inventory (`features/README.md`). Status values: `belum` (no matching code with tests), `sebagian` (partial code with tests), `ada` (full; verified for AOR-153, OPN-012, and HRM-172).

Counts below are raw feature rows in each inventory and raw rows marked `sebagian`. The `ada` rows (AOR-153, OPN-012, and HRM-172) are verified against tests; see the gap analysis for the checked counts.

## Products

| Product | Ledger | Feature inventory | Features | `sebagian` | Note |
|---|---|---|---|---|---|
| 9Router | [README](audits/9router/README.md) | [features](audits/9router/features/README.md) | 57 | 20 | Gateway core read from source at `5ae63d2`; gap analysis in `audits/plaesy/gaps/9router.md` |
| Agent Orchestrator | — | [features](audits/agent-orchestrator/features/README.md) | 191 | 55 | No ledger yet; harness rows (41) only partly supported, see gaps |
| Craft Anything | [README](audits/craft-anything/README.md) | [features](audits/craft-anything/features/README.md) | 442 | 9 | |
| DeckCraft | [README](audits/deckcraft/README.md) | [features](audits/deckcraft/features/README.md) | 366 | 1 | |
| DeepSeek Harness | [README](audits/deepseek-harness/README.md) | [features](audits/deepseek-harness/features/README.md) | 153 | 6 | |
| FigCraft | [README](audits/figcraft/README.md) | [features](audits/figcraft/features/README.md) | 239 | 6 | |
| Headroom | [README](audits/headroom/README.md) | [features](audits/headroom/features/README.md) | 48 | 5 | |
| Herald OS | [README](audits/herald-os/README.md) | [features](audits/herald-os/features/README.md) | 402 | 8 | |
| Hermes Agent | [README](audits/hermes-agent/README.md) | [features](audits/hermes-agent/features/README.md) | 608 | 35 | |
| Nimbalyst | [README](audits/nimbalyst/README.md) | [features](audits/nimbalyst/features/README.md) | 661 | 27 | |
| OpenBot | — | [features](audits/openbot/features/README.md) | 270 | 10 | No ledger yet |
| OpenProject | [README](audits/openproject/README.md) | [features](audits/openproject/features/README.md) | 366 | 28 | |
| Orca | [README](audits/orca/README.md) | [features](audits/orca/features/README.md) | 451 | 14 | |
| Paperclip | [README](audits/paperclip/README.md) | [features](audits/paperclip/features/README.md) | 250 | 15 | 265 rows in the file; 15 evidence rows duplicate IDs |
| Plaesy | [README](audits/plaesy/README.md) | — | — | — | Gap analysis against the 15 products above; see the README |
| WordCraft | [README](audits/wordcraft/README.md) | [features](audits/wordcraft/features/README.md) | 488 | 1 | |

## Cross-product analysis

- [Subset chat: ukuran celah `plaesy chat`](audits/cross-product/chat-subset.md)
- [Prioritas kemampuan lintas produk](audits/cross-product/cross-product-priorities.md)
- [Kandidat produk "orcharstrator.inc"](audits/cross-product/orchestrator-candidates.md)
- [Audit work management dan OS automation](audits/cross-product/work-management-and-os-products.md)
- [Recovery index: agent runtime and workspace products](audits/cross-product/agent-runtime-workspace-recovery-index.md)
- [11-incumbent coverage reconciliation](audits/cross-product/11-incumbent-coverage.md)
- [Incumbent research comparison index: 11 requested products](audits/cross-product/incumbent-research-comparison-index.md)
