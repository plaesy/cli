# Domain Docs

How engineering skills should read domain documentation in this repository.

## Layout

This repository keeps its domain vocabulary in one index and per-area detail files:

- `docs/glossary.md` is the single index. It holds the naming rules and links to each area.
- `docs/glossary/*.md` holds the detailed definitions, one file per area.
- One concept has one name. A word with different meanings gets qualified names; do not merge meanings because spellings match.
- Do not create empty glossary files.
- Architecture decision records live in the vault, `projects/plaesy-cli/decisions/` (outside this repository).

Read `docs/glossary.md` first. Follow its links to the area file you need.

## Before exploring

- Read `docs/glossary.md` if it exists.
- Read relevant records in the vault `projects/plaesy-cli/decisions/` before changing the area they cover.
- Treat specifications and plans as proposed designs, not shipped behavior. Verify claims against implementation and tests.

## Use domain terms consistently

Use terms as defined in `docs/glossary.md` and its area files. If a needed concept has no definition, avoid inventing a competing synonym; record the terminology gap for domain modeling.

## ADR conflicts

If proposed work conflicts with an existing ADR, identify the ADR and explain the conflict. Do not silently override its decision.
