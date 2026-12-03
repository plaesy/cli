# Worktree sessions

`plaesy worktree` runs parallel coding sessions. Each session is a git worktree on its own branch, `plaesy/ws/<id>`, created from the commit `HEAD` had when the session started. Changes reach the main checkout only through `integrate`, which never overwrites a file the main checkout changed after the session started.

The rules are in `plaesy-domain-workflow::workspace`. The git and file work is in `plaesy-adapter-worktree`. The session file is `.plaesy/workspace/sessions.json` and the worktrees are under `.plaesy/workspace/worktrees/<id>`. All of it is machine-local and not committed.

## Commands

- `plaesy worktree create <id>`: create the branch and worktree. An id is 1 to 40 characters from `a-z`, `0-9`, and `-`, and does not start or end with `-`. Refused when an active session has the same id, or the repository has no commit.
- `plaesy worktree list`: list sessions with their state (`active`, `integrated`, `removed`). An active session whose folder was deleted by hand is shown as `missing`.
- `plaesy worktree changes <id> [--max-paths <n>]`: list the files the session changed compared with its starting commit. This includes changes it committed and files it created or deleted. `--max-paths` fails when the session changed more paths than `n`.
- `plaesy worktree integrate <id>`: apply the session's changes to the main checkout. Changes are not committed.
- `plaesy worktree remove <id> [--force]`: remove the worktree and its branch, and mark the session `removed`. Refused for an active session (its changes are not integrated) and for a worktree with uncommitted changes, unless `--force` is given.
- `plaesy worktree prune`: clear git's record of deleted worktrees and list the active sessions now `missing`. Their state is kept; recreate or remove them with `--force`.

## Integration rule

For each changed file, `integrate` compares three git blob ids: the file at the session's starting commit (`base`), the file in the main checkout now (`main`), and the file in the session now (`session`).

| Case | Result |
| --- | --- |
| `main` equals `session` | unchanged (nothing written) |
| `main` equals `base` | applied: the session version is written, or the file is deleted |
| otherwise | conflict: the main file is kept, the session version is copied to `.plaesy/workspace/recovery/<id>/<path>` (a deleted file gets a `.deleted` marker) |

A conflicting session stays `active`. Files without a conflict are still applied. Running `integrate` again is safe: files already applied are reported as unchanged. Resolve a conflict by editing the main file (or restoring it to the starting content), then run `integrate` again.

## What is not guaranteed

- Writes are not serialized across processes. Run one writer at a time, as with the identity store.
- A worktree is not an OS sandbox. A process started inside a session can still write outside its worktree. `--max-paths` checks only the session's own changes; it does not confine the process.
- Edits made in a session after `integrate` are not applied. `remove` refuses a worktree with uncommitted changes; `--force` discards them.
- Concurrent edits are detected per file, using the starting commit. Two sessions that edit the same file are detected when the second one integrates.
- Platform-specific process behaviour and OS confinement are UNKNOWN and not claimed.
