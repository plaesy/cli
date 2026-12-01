---
name: using-plaesy
description: Runs the Plaesy CLI (`plaesy`) correctly for Markdown memory, the `.plaesy/` task lifecycle, inter-agent relay, MCP servers, delegate providers, validation, and install health. Use when running any `plaesy` command, searching or writing Plaesy memory notes through the CLI or the memory MCP tools (memory_search, memory_remember, memory_update), creating, starting, validating, or completing `.plaesy/tasks`, messaging other agents through the relay, claiming files or reporting sessions, serving Plaesy over MCP, ACP, or HTTP, delegating a prompt to a model provider, linting Markdown with `plaesy validate`, or diagnosing an installed `plaesy.exe` that lags behind the source.
license: MIT
compatibility: Requires the plaesy executable on PATH or a build from this repository. Some commands need git, Bash, network access, or configured providers.
metadata:
  cli-version: "0.0.1"
  command-tree: "plaesy --help at 6560894"
---

# Using Plaesy

Use the connected Plaesy MCP tools first when they support the requested operation; consult the relevant MCP reference before falling back to the CLI. Use the CLI when no suitable MCP tool is available or when the operation is CLI-only. The executable is authoritative for CLI syntax: run `plaesy <command> --help` (and `plaesy <command> <sub> --help`) before using a flag you have not seen in its help. The files in `references/` describe purpose, syntax, side effects, and checks for each command.

## Before any command

1. Pick the binary. `plaesy version` prints the running and installed paths. The installed copy (`%LOCALAPPDATA%/Plaesy/bin/plaesy.exe` on Windows, `~/.local/bin/plaesy` on Unix) can lag behind a source checkout. In the Plaesy repository, build with `cargo build -p plaesy --locked` and run `target/debug/plaesy.exe` when a recent change matters.
2. Put global options before the subcommand: `plaesy --plain tasks list`, `plaesy memory --vault <PATH> search "q"`.
3. Select the memory vault explicitly for every write: `plaesy memory --vault <PATH> ...` or `plaesy memory --project ...`. Run `plaesy memory config` to see which vault is configured.
4. Task commands act on one spec. `--spec` defaults to the current git branch name, so on an unexpected branch pass `--spec <name>`.

## Command map

Read the linked reference before the first use of a command in a session, and always before a command marked **write**, **network**, or **destructive**.

Consult the command reference for details, side effects, and checks:

- [Memory and knowledge](references/memory.md), [manual learning candidates](references/learn.md), [onboard](references/onboard.md), [trim](references/trim.md), [analyze](references/analyze.md)
- [Tasks and project state](references/tasks.md), [init](references/init.md), [export](references/export.md), [dashboard](references/dashboard.md), [voice](references/voice.md), [loop](references/loop.md)
- [Agent coordination](references/relay.md), [gateway](references/gateway.md), [agent](references/agent.md), [files](references/files.md), [sessions](references/sessions.md), [projects](references/projects.md), [workspace](references/workspace.md), [skills](references/skills.md)
- [Providers](references/delegate.md), [advisor](references/advisor.md), [decisions](references/decisions.md), [chat](references/chat.md), [chat-schedule](references/chat-schedule.md), [acp](references/acp.md), [images](references/images.md), [reach](references/reach.md), [doctor](references/doctor.md)
- [Servers and integrations](references/mcp.md), [remote](references/remote.md), [approvals](references/approvals.md), [audit](references/audit.md), [telemetry](references/telemetry.md)
- [IR and code generation](references/import.md), [codegen](references/codegen.md), [openapi](references/openapi.md)
- [Validation](references/validate.md)
- [Build and install health](references/build.md), [status](references/status.md), [version](references/version.md), [install](references/install.md), [upgrade](references/upgrade.md), [repair](references/repair.md), [update](references/update.md), [uninstall](references/uninstall.md)

Read the relevant reference before first use in a session, especially for writes, network actions, or destructive operations.

## Core workflows

- Recall and write memory: [references/memory.md](references/memory.md). Always select the intended vault for CLI writes; use the connected memory MCP tools when available. Treat inferred or stale search hits as leads and verify consequential claims in their source. CLI success does not verify a separately registered Hermes memory integration.
- Task lifecycle and validation: [references/tasks.md](references/tasks.md). In particular, validation runs task-defined Bash commands; inspect contracts before running unfamiliar tasks, and completion is a reviewer's transition. Before validating, compare every acceptance criterion with actual evidence and read each command in the target contract. If a gate is unresolved, do not move the task or edit status/checklists to imply approval. If gates pass, validate only the target task, then verify the resulting folder/status; validation moves a passing task to `review`, never `done`.
- Agent coordination: [references/relay.md](references/relay.md) and the relevant `files`/`sessions` references. Names are self-declared, not authenticated.

For any command, its linked reference gives details; the CLI's `--help` remains authoritative.

## Source-backed feature and CLI audits

For auditing a Plaesy CLI/interface feature matrix, use the class workflow in [references/feature-audit.md](references/feature-audit.md): establish the exact checkout, inspect parser and dispatch before tests, map test names to assertions, run only focused unexecuted tests, compare docs to registered MCP/source behavior, and record limits of transport evidence. Keep this as evidence mapping, not a coverage claim.

## Verify

| After | Check |
|---|---|
| Memory write | `plaesy memory --vault <VAULT> search "<title>"` returns the note |
| Task move | `plaesy tasks show <task>` or `plaesy tasks board` shows the new status |
| Relay send | `plaesy relay inbox --agent <recipient>` lists the message |
| Install, upgrade, repair | `plaesy version` shows the expected installed path and version |
| Markdown edit | `plaesy validate markdown <paths> --no-baseline` reports zero violations |

See [references/build.md](references/build.md) before building or replacing the installed binary.

## Rules

- Do not guess flags. Check `--help`; reference files can trail the binary.
- In JSON and MCP modes stdout is a protocol. Diagnostics go to stderr; do not mix log text into piped stdout.
- Billable providers (`delegate`, `advisor`, `chat`, `acp`, `tasks run`) require user acceptance of the cost; pass `--confirm` only after that acceptance.
- Confirm before destructive actions, including `memory forget`, `uninstall`, `decisions model remove`, `workspace delete`, `tasks comments --delete`, and `trim compress` without `--dry-run`.
- Network use is explicit: `reach`, `delegate`, `images`, `decisions model pull`, `advisor --laya-endpoint`, and servers bound beyond loopback. Never send private notes or credentials to a provider without approval.
- On Windows, stop a running `plaesy mcp` or `plaesy memory serve` before `install`, `upgrade`, or `repair` because it can keep `plaesy.exe` locked.
- Report failures exactly. Do not claim a write, validation, or install succeeded until read-back or status verifies it.
- For Hermes integration failures, CLI success is not proof the Hermes provider is initialized. Do not edit Hermes source code for this user without explicit permission; diagnose the boundary and request approval before crossing it.

## Removed detail

The former per-command map and specialized procedures are available through the linked files in `references/`. Read the command-specific reference before first use in a session, especially before writes, network actions, or destructive operations.
