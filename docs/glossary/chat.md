# Chat

This area defines the agent chat: checkpoints, undo, subagents, and the reply parts the web and CLI show. CLI and web share the same behavior and the same code paths for these terms.

## Checkpoints and undo

**Checkpoint**:
A snapshot of the working-tree files an agent is about to change, taken once per chat turn before the first change in that turn. A checkpoint can be restored later. It is kept across sessions.
_Avoid_: backup; Recovery (Recovery means reconciling a workflow run after interruption)

**Undo**:
Restoring the working tree and the chat turn to the state before the most recent checkpoint. Repeated undo steps back through earlier checkpoints, and an undone checkpoint is removed from that stack.
_Avoid_: rollback; Recovery

**Agent-write ledger**:
The record of the content hash of each file as the agent last wrote it. Undo uses it to tell whether a file has been edited since the agent wrote it.
_Avoid_: change log

**User edit**:
A change to a file made by a person after the agent last wrote that file. An undo leaves user edits in place, unless it is forced.
_Avoid_: conflict

**Checkpoint retention**:
How long a checkpoint is kept, set in days by `retention_days`. Checkpoints older than this are removed. `0` keeps them without a time limit.
_Avoid_: expiry

**Checkpoint limit**:
The maximum number of checkpoints kept for one workspace, set by `max_snapshots`. When the limit is exceeded, the oldest checkpoint is removed.
_Avoid_: quota

**Shadow store**:
A bare git repository under the Plaesy data folder that holds checkpoint content. It is separate from the project's own `.git`, which is never changed.
_Avoid_: repository; backup

## Subagents

**Subagent**:
A separate model run that works in its own git worktree, with the chat's tools and its own approvals for writes. Its result is not merged into the main checkout automatically.
_Avoid_: delegate; Run (Run means a workflow execution)

**Subagent worktree**:
The git worktree a subagent works in. It is created on a branch named `plaesy-subagent/<id>`, under `.plaesy/subagents/`.
_Avoid_: workspace; checkout

## Reply parts

**Reasoning**:
The model's thinking for one reply, shown while it streams.
_Avoid_: thought; chain of thought

**Source**:
A link or file the agent read while answering. Sources are listed with the reply.
_Avoid_: citation (Citation means a search result's location in a memory note)

**Plan**:
The steps the agent intends to take, and how many are done.

**Queue**:
The agent's todo list, split into remaining and done items.
_Avoid_: task queue

**Test result**:
The pass and fail counts and the names of failed tests, read from the output of a test command the agent ran.
