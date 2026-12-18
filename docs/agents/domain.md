# Domain Docs

How engineering skills should read domain documentation in this repository.

## Layout

This repository uses a **multi-context** domain-doc layout:

- Root `GLOSSARY.md` is the context index and contains only terms with stable, identical meanings across contexts.
- Put context-specific vocabulary in `GLOSSARY.md` near its vocabulary owner. A crate is not automatically a bounded context; base ownership on implemented responsibility and language.
- Qualify overloaded terms such as task, project, role, run, and status by context. Do not merge meanings because spellings match.
- `docs/adr/` holds architecture decision records.

Read the root glossary first. Follow its links to the glossary for the active context. Do not create empty context glossaries as scaffolding.

## Before exploring

- Read the root `GLOSSARY.md` if it exists.
- Read relevant records in `docs/adr/` before changing the area they cover.
- Treat specifications and plans as proposed designs, not shipped behavior. Verify claims against implementation and tests.

## Use domain terms consistently

Use terms as defined in the glossary. If a needed concept has no definition, avoid inventing a competing synonym; record the terminology gap for domain modeling.

## ADR conflicts

If proposed work conflicts with an existing ADR, identify the ADR and explain the conflict. Do not silently override its decision.
