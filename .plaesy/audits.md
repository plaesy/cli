# Audits index

Capability audits of incumbent products. They are discovery evidence, not parity claims, approved scope, or implementation tasks. Each product folder under `audits/` holds a capability ledger (`README.md`) and a feature inventory (`features/README.md`). Status values: `belum` (no matching code with tests), `sebagian` (partial code with tests), `ada` (full; none recorded yet).

Counts below are raw feature rows in each inventory and raw rows marked `sebagian`. The `ada` rows (AOR-153 and OPN-012) are verified against tests; see the gap analysis for the checked counts.

## Products

| Product | Ledger | Feature inventory | Features | `sebagian` | Note |
|---|---|---|---|---|---|
| Agent Orchestrator | — | [features](audits/agent-orchestrator/features/README.md) | 191 | 51 | No ledger yet; harness rows (41) only partly supported, see gaps |
| Craft Anything | [README](audits/craft-anything/README.md) | [features](audits/craft-anything/features/README.md) | 442 | 9 | |
| DeckCraft | [README](audits/deckcraft/README.md) | [features](audits/deckcraft/features/README.md) | 366 | 1 | |
| DeepSeek Harness | [README](audits/deepseek-harness/README.md) | [features](audits/deepseek-harness/features/README.md) | 153 | 5 | |
| FigCraft | [README](audits/figcraft/README.md) | [features](audits/figcraft/features/README.md) | 239 | 6 | |
| Headroom | [README](audits/headroom/README.md) | [features](audits/headroom/features/README.md) | 48 | 5 | |
| Herald OS | [README](audits/herald-os/README.md) | [features](audits/herald-os/features/README.md) | 402 | 8 | |
| Hermes Agent | [README](audits/hermes-agent/README.md) | [features](audits/hermes-agent/features/README.md) | 608 | 30 | |
| Nimbalyst | [README](audits/nimbalyst/README.md) | [features](audits/nimbalyst/features/README.md) | 661 | 26 | |
| OpenBot | — | [features](audits/openbot/features/README.md) | 270 | 10 | No ledger yet |
| OpenProject | [README](audits/openproject/README.md) | [features](audits/openproject/features/README.md) | 366 | 18 | |
| Orca | [README](audits/orca/README.md) | [features](audits/orca/features/README.md) | 451 | 14 | |
| Paperclip | [README](audits/paperclip/README.md) | [features](audits/paperclip/features/README.md) | 250 | 15 | 265 rows in the file; 15 evidence rows duplicate IDs |
| WordCraft | [README](audits/wordcraft/README.md) | [features](audits/wordcraft/features/README.md) | 488 | 1 | |

## Gap analysis Plaesy

- [Gap analysis Plaesy terhadap 14 produk](audits/plaesy/gaps/README.md): status yang sudah diverifikasi ke `crates/`, kategori `belum`, dan keputusan untuk pemilik. Revisi Plaesy `aa54a183`.

## Cross-product analysis

- [Subset chat: ukuran celah `plaesy chat`](audits/cross-product/chat-subset.md)
- [Prioritas kemampuan lintas produk](audits/cross-product/cross-product-priorities.md)
- [Kandidat produk "orcharstrator.inc"](audits/cross-product/orchestrator-candidates.md)
