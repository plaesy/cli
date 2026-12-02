# `plaesy files`

Local project-scoped advisory declarations of which agent label claims to be working on a file. This is **not** an OS process lookup, authenticated session identity, filesystem lock, write fence, or TOCTOU mitigation. Other processes can edit claimed files.

Claims are stored under `.plaesy/presence/claims.json` and synchronized among cooperating Plaesy CLI invocations using a local advisory lock. Do not rely on coordination semantics on unsupported/network filesystems. The `--agent` value is self-declared; use distinct labels per session if needed. Claims expire automatically; the default TTL is 1800 seconds and the maximum is 86400 seconds.

```sh
plaesy files claim src/foo.rs --agent hermes-session-1 --task TASK-123 --ttl 1800
plaesy files who src/foo.rs
plaesy files list
plaesy files release src/foo.rs --agent hermes-session-1 --lease <LEASE_ID>
```

## Guarded writes: `files base` and `files write`

Claims do not stop a write. `files base` and `files write` add a compare-and-swap check for writers that use `plaesy`:

```sh
plaesy files base src/foo.rs                         # prints the digest now on disk, or "absent"
plaesy files write src/foo.rs --base <DIGEST> --from /tmp/new-foo.rs
```

`files write` replaces the file only if its digest still equals `--base`. Otherwise it leaves the file unchanged, keeps your content under `.plaesy/presence/proposals/`, prints the path on stderr, and exits non-zero. Read the file again, merge your change, and retry with the new digest. A file that was absent when you read it uses `--base absent`.

- The write lock is `.plaesy/presence/.write.lock`. It waits at most `--lock-timeout-ms` (default 5000). If the lock is not acquired in time, nothing is written and the command fails with `coordination unavailable`.
- Writes go to a temporary file in the target's directory and are renamed into place.
- Limits: a writer that does not call `files write` is not fenced. Its edit is detected on the next guarded write, not prevented. A non-cooperating write that lands between the digest check and the rename is not caught. Worktrees, not locks, are the main isolation for parallel agents; see the `isolation` module.

A conflicting live claim is rejected. An expired claim is omitted from `who` and `list`; a new claim may replace stale records. `plaesy files watch` polls active claim snapshots (500 ms default) and prints observed `claimed`/`released` changes as JSON Lines. It may miss changes between polls and does not replay events after a watcher disconnects. It does not provide agent messaging. Claims do not stop non-cooperating writers.
