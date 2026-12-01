# Build and replace the installed binary

Use this procedure when the installed `plaesy` may lag the repository or a fresh local build is requested. This is a source build, not a release/CI workflow.

## Build a candidate

1. Inspect the repository's current branch, working tree, and upstream state (`git status`, `git rev-parse`). Preserve user changes. If local changes make an in-place build unsafe, use a detached worktree at the exact intended commit.
2. Read repository build instructions and inspect help/docs for the exact package, binary, lockfile, and profile. One observed command was `cargo build -p plaesy --bin plaesy --locked --release`; verify it against the checkout before use.
3. If Cargo reports success but the expected binary is absent, inspect Cargo target configuration (`CARGO_TARGET_DIR`, workspace config, and build output). Retry with an explicit target directory; do not assume the default output path. Use an appropriate scratch path for temporary build output.
4. Verify the candidate exists, is executable, and responds to `--version` and `--help`; record its source commit and SHA-256. Do not install a candidate that fails these checks.

## Replace the installed binary

1. Prefer the binary's supported `upgrade`/`install` workflow after checking its help.
2. If manually replacing it, stage beside the destination and perform an atomic rename. Retain a rollback copy until installed path, version, help, and hash match the candidate.
3. Report source commit, destination, version, hash, and checks. State whether tests ran: `--version` and `--help` are smoke checks, not project tests.

A successful Cargo exit alone is insufficient: a prior build returned success while the expected output file was missing. A plausible version string alone does not prove freshness; compare source revision and artifact hash.

`plaesy --help` and repository build instructions are authoritative for current commands and targets.
