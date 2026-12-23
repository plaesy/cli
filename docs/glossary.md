# Glossary

This is the index of the project vocabulary. Each area's definitions live in [`docs/glossary/`](./glossary/).

## Rules

- **One concept, one name.** If two names mean the same thing, use one name and list the other under `_Avoid_`.
- **Same spelling, different meaning:** the names are qualified, for example "Text run" and "Run" (workflow). Do not merge meanings because spellings match.
- Each area file uses the same format: a bold term, its definition, and an `_Avoid_` line for confusable names.
- Do not create empty area files.

## Areas

- Work management, Markdown tasks: [work-management-tasks.md](./glossary/work-management-tasks.md)
- Work management, portfolio planning: [portfolio.md](./glossary/portfolio.md)
- Workflow (runs, run logs, recovery): [workflow.md](./glossary/workflow.md)
- Identity and access: [identity.md](./glossary/identity.md)
- Project knowledge (memory vault and retrieval): [memory.md](./glossary/memory.md)
- Relay messaging: [relay.md](./glossary/relay.md)
- Documents: [document.md](./glossary/document.md)
- Presentations: [presentation.md](./glossary/presentation.md)
- Flow: [flow.md](./glossary/flow.md)
- Design: [design.md](./glossary/design.md)
- Chat (checkpoints, undo, subagents, reply parts): [chat.md](./glossary/chat.md)
- API and data: no glossary yet. The semantic validators are in `crates/plaesy/domain/api` and `crates/plaesy/domain/data`, and current evidence does not establish distinct user-facing vocabulary.

## Qualified names

Status and role words appear in several areas. Each is qualified by its area, so the same word never points to two concepts.

| Qualified name | Area | Meaning |
|---|---|---|
| Task status | Work management, Markdown tasks | The folder status of a Markdown task |
| Portfolio status | Work management, portfolio | Lifecycle value of a work package |
| Run state | Workflow | Lifecycle position of a run |
| Message status | Relay | Delivery condition of a message |
| Relay task state | Relay | Protocol lifecycle position of a Relay task |
| Flow evaluation status | Flow | State reported by Flow evaluation |
| Trust state | Identity | Provenance state of a knowledge item |
| Principal role | Identity | Project-bound role of an agent principal |
| User role | Identity | Access level of a local user |
| Tenant role | Identity | Default and per-feature access of a tenant |
| Portfolio role | Work management, portfolio | CLI-supplied role for portfolio rules |
| Access level | Identity | None, View, Edit, or Full for a feature |
| Text run | Documents | Formatted text segment in a paragraph |
| Run | Workflow | One execution attempt for a task or operation |

Other shared-looking names are also qualified: "Work package" versus "Markdown task", "Tenant project" versus "Project" (portfolio), and "Workspace session" versus "Workspace" (tenancy).
