# Plaesy CLI

Plaesy CLI is a local-first command-line tool for managing agent work, project knowledge, and integrations. This file indexes domain glossaries and defines only terms whose meanings are stable across contexts.

## Context index

Context glossaries live near their vocabulary owner.

These groupings organize vocabulary; they do not assert that every crate is a bounded context. Context ownership follows implemented behavior.

- **Work management** — [Markdown task lifecycle](./crates/plaesy/support/tasks/GLOSSARY.md) and [portfolio planning](./crates/plaesy/domain/portfolio/GLOSSARY.md).
- **Workflow** — task executions, runs, run logs, recovery: [glossary](./crates/plaesy/domain/workflow/GLOSSARY.md).
- **Identity and access** — principals, users, tenancy, authorization, provenance, secrets: [glossary](./crates/plaesy/domain/identity/GLOSSARY.md).
- **Project knowledge** — memory vault and retrieval: [glossary](./docs/features/memory/GLOSSARY.md).
- **Relay messaging** — direct and shared agent messaging: [glossary](./crates/plaesy/adapter/relay/GLOSSARY.md).
- **Documents and presentations** — [document model](./crates/plaesy/domain/document/GLOSSARY.md) and [presentation model](./crates/plaesy/domain/presentation/GLOSSARY.md).
- **Flow and design** — [Flow IR and evaluation](./crates/plaesy/domain/flow/GLOSSARY.md) and [Design IR and tokens](./crates/plaesy/domain/design/GLOSSARY.md).
- **API and data** — semantic validators: [API](./crates/plaesy/domain/api/) and [data](./crates/plaesy/domain/data/). No separate glossary yet; current evidence does not establish distinct user-facing vocabularies.

## Shared language

No context-specific term currently meets the bar for a single stable definition shared across these contexts. See the owning glossary for terms such as task, project, role, run, and status; meanings differ by context.
