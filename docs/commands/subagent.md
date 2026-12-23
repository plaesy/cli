# `subagent`

Run durable subagents in detached git worktrees. The command supports background execution, independent batches, progress logs, resume after interruption, inherited tool capabilities, and bounded nested delegation.

## Usage

```text
plaesy subagent start --task "inspect the auth flow"
plaesy subagent batch --task "inspect auth" --task "inspect logging"
plaesy subagent list
plaesy subagent log --name <run> --follow
plaesy subagent resume
```

## Capabilities

A child receives the capabilities explicitly granted to the parent invocation:

- `--allow-writes` enables `write_file`, `run_command`, and nested `delegate` calls.
- `--supervised` requires persisted approval for mutating tool calls.
- `--web` enables bounded web tools.

Capabilities are serialized in the run request and applied inside the child worktree; they are not inferred from the child process's ambient environment.

## Lifecycle and recovery

Each run is stored under `.plaesy/subagents/<name>/`:

- `request.json` — immutable task and capability request;
- `events.jsonl` — queued, started, progress, and terminal events;
- `live.log` — child stdout and stderr;
- `result.json` — terminal response;
- `.plaesy/subagents/runs.jsonl` — append-only lifecycle records.

`start` returns immediately after queueing the child. `batch` queues every task independently. `log --follow` prints events and waits for a terminal status. `resume` re-launches queued or interrupted `running` records from their durable request. Completed and failed records are not resumed.

Nested delegation uses the `delegate` tool and inherits the current capability flags. A process environment depth counter bounds nested runs at four levels to prevent unbounded fan-out.

## Verification

```bash
plaesy subagent --help
plaesy subagent list --path .
```
