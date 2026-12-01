# Audits

Discovery evidence for incumbent products. Each product has one folder.

> See rules at "rules/audits/README.md"

## Products

| Product | Ledger (`README.md`) | Feature inventory (`features.md`) |
|---|:---:|:---:|
| agent-orchestrator | | yes |
| craft-anything | yes | yes |
| deckcraft | yes | yes |
| deepseek-harness | yes | yes |
| figcraft | yes | yes |
| herald-os | yes | yes |
| hermes-agent | yes | yes |
| nimbalyst | yes | yes |
| openbot | | yes |
| openproject | yes | yes |
| orca | yes | yes |
| paperclip | yes | yes |
| wordcraft | yes | yes |

## Cross-product

- `cross-product/cross-product-priorities.md`: ranked capabilities shared by at least five products.
- `cross-product/orchestrator-candidates.md`: search for the "orchestrator.inc" product name.
- `cross-product/chat-subset.md`: size of the gap for `plaesy chat`, counted from the Kategori column.

## Known gaps

- Many ledger links point to `replacement-*.md` or `../source-audit-archive-*`. Those files are not in this folder, so the links do not resolve here.
- Task contracts in `.plaesy/tasks/backlog/` expect `docs/platform/audits/<product>.md`, which does not exist in the repo yet.
- `chat-subset.md` still names the old inventory files (`hermes-agent.md`, and so on) in its source list.
