# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

Toolchain: `rust-toolchain.toml` pins Rust 1.99.1 (rustfmt and clippy included). Always pass `--locked`; `Cargo.lock` is tracked.

- Build (scoped): `cargo build -p <crate> --locked`. Workspace or release builds are owner only. The root is a virtual manifest; `default-members` is the `plaesy` package, so bare `cargo test` covers only that package.
- Run from source: `cargo run --locked -- <args>`.
- All tests (owner only, not during work): `cargo test --workspace --locked`.
- One test or filter: `cargo test --workspace --locked <name-substring>`, or `make test-one TEST=<name>`. Use `-- --exact` with the full path for a single test. Example: `cargo test --locked identity_policy` runs every test whose path contains that string.
- Single integration test file: `cargo test --locked -p plaesy --test <file_stem>`, for example `--test run_crash_recovery`.
- Lint (scoped): `cargo clippy -p <crate> --all-targets --locked -- -D warnings`. Workspace-wide lint is owner only.
- Format: `cargo fmt --all` to write, `cargo fmt --all -- --check` to verify.
- Never run a full-workspace test or compile (`cargo test --workspace`, `cargo build --workspace`, `cargo clippy --workspace`, `make verify`, `make test`). They are too slow to use during work. During work, check only the crates you changed with `-p <crate>`, and run one test with `make test-one TEST=<name>` or `cargo test -p <crate> <name>`. The owner runs the full gate when they decide to.
- Markdown lint: `plaesy validate markdown <paths> --no-baseline`. The lint must pass for any Markdown you change.
- Benchmarks: `cargo bench --locked`. Relevance evaluation: `make eval`.

Windows notes:

- Git Bash does not put `~/.cargo/bin` on PATH. Run `export PATH="$HOME/.cargo/bin:$PATH"` first.
- `plaesy mcp` keeps the installed `plaesy.exe` locked. Stop it before replacing the binary.
- The installed `plaesy.exe` in `%LOCALAPPDATA%\Plaesy\bin` can lag behind the source. Use `target/debug/plaesy.exe` or `target/release/plaesy.exe` when a fix in this checkout matters.

## Conventions the code enforces

- Library code returns typed errors. No `unwrap()` or `expect()` outside tests, except static regex patterns and provable invariants, each with a message that names the invariant (see CONTRIBUTING.md).
- The runtime may use the network. Networked features are allowed, including mobile or remote access, chat integrations, collaboration, providers, optional telemetry, SCM and tracker integrations, and cloud or self-hosted deployment. Each new networked path is recorded in `docs/platform/decisions.md`; that record documents the path and does not grant permission. Secrets go through the `secrets` domain. Do not send personal data to outside services without a clear purpose. Basis: owner decision of 2026-11-27, which revokes the local-only rule (and the 2026-11-23 network rule that followed it).
- Stdout is a protocol in JSON and MCP modes. Send diagnostics to stderr.
- Schema changes migrate on open, with coverage for opening an older database.
- Tests live beside their module in `<name>_test.rs`, wired with `#[cfg(test)] #[path = "<name>_test.rs"] mod <name>_test;`. Integration tests live in `crates/plaesy/plaesy/tests/`, and architecture checks run from `architecture_test.rs` (ADR 0003). Tests that need the ONNX model must skip with a clear message when it is missing.
- Update `CHANGELOG.md` for user-visible changes.

## Architecture

The repository is a Cargo workspace (virtual root manifest). Every package lives under `crates/plaesy/` and is named `plaesy-*`, except the facade `plaesy` (`crates/plaesy/plaesy`), which holds the binary `src/main.rs`, the library re-exports in `src/lib.rs`, the integration tests, the benches, and the examples. Layout and dependency rules are in `docs/adr/0003-crate-structure.md` and `docs/adr/0011-client-structure.md`. The module-to-crate map is in ADR 0003 (section "Pemetaan modul"). `crates/plaesy/interface/client` (`plaesy-interface-client`) is the skeleton for the visual flow editor.

- **Domain (`crates/plaesy/domain/*`).** IR rules without I/O: `flow`, `data`, `api`, `app`, `design`, `identity` (identity, authz, secrets), `workflow` (runstore, task_run, policy). `plaesy-domain-*` must not reach tokio, axum, rusqlite, ureq, notify, ort, usearch, keyring, reqwest, or hyper; `tests/architecture_test.rs` checks this.
- **Adapters (`crates/plaesy/adapter/*`).** I/O: `memory`, `relay`, `runtime` (the execution adapter contract and the runtime), and `design-ir` (design-ir/1 validator and codegen; feature `designir-dioxus`).
- **Support (`crates/plaesy/support/*`).** Modules that ADR 0003 does not yet place in a context: `common`, `mdlint`, `tasks`, `analysis`, `designlint`, `loop`.
- **Interface (`crates/plaesy/interface/*`).** `cli` (the command tree) and `client` (the editor skeleton).
- The facade re-exports each module under its old `plaesy::<module>` path, so tests and the binary keep their paths.

- **Memory engine (`crates/plaesy/adapter/memory/src/memory/`, `docs/memory/architecture.md`).** Markdown notes go through an extractor and chunker, then into SQLite (FTS5 keyword leg) and an HNSW index built from ONNX embeddings. Results come from a 70/30 semantic and keyword fusion, each with a citation as path, line range, and revision. The index is rebuildable, and the notes are the source of truth.
- **Task system (`crates/plaesy/support/tasks/src/tasks/`, `crates/plaesy/interface/cli/src/cli/tasks*.rs`).** A task is a folder under `.plaesy/tasks/<status>/` with `task.md`, `issue.json` (dependencies, labels), and `contracts.json` (checklist). `tasks validate` runs each `contracts.json` command through Bash, so treat that file as code. A task moves to `done/` only after its checks pass. Claims use advisory locks under `.claims/`.
- **Relay (`crates/plaesy/adapter/relay/src/relay.rs`).** A local SQLite queue with polling and self-declared identity. It is the existing inter-agent channel.
- **Program in progress: replacement platform.** The spec and plan are in `.plaesy/spec/plaesy-agent-platform/` and `.plaesy/plan/plaesy-agent-platform/`. Its library modules are `identity`, `authz`, `adapter`, `runstore`, `task_run`, `policy`, `secrets`, `runtime`, `evidence`, and `relay::{shared, auth, keys, transport}`. They are not wired into the `plaesy` binary. Decisions are in `docs/platform/decisions.md`. Owner-approved items are recorded there; delegated items are marked revocable. Deployment gates are in `docs/platform/runbooks/release-checklist.md`.
- **Vendored code.** `vendor/laya-decision` is a path dependency. `vendor/esaxx-rs` is patched in through `[patch.crates-io]` to avoid an MSVC CRT conflict. Change vendored code only when you must, and say so in the commit.

## Repository state

- The default branch is `main`. Check the active branch with `git branch --show-current` before committing; integration work for agent features lives on `integrate/agent-features`.
- Agent worktrees live under `~/.plaesy/worktrees/agent-*`, outside the repo; older sessions may still have them in `.claude/worktrees/agent-*`. Committed work there is merged or lives on its branch, but a worktree can also hold uncommitted changes that exist nowhere else. Before removing one, run `git -C <worktree> status --porcelain`; remove it only when that prints nothing, or after the owner decides to discard or commit its changes. Read `main` or the active branch for source of truth.
- Disk: a full workspace build needs many GB under `target/`. `cargo clean` can fail while MCP servers hold `plaesy.exe`; stop those processes first.
- Commit policy: `CLAUDE.md` is tracked. After a change passes the scoped checks for the crates it touches and the Markdown lint, commit it without asking. Use the commit proposal flow and report the commit hash.
- CONTRIBUTING.md says the project runs no CI, but `.github/workflows/ci.yml` exists. It runs fmt, clippy, tests, and an installer end-to-end test on three OSes. Check the workflow before assuming it is inactive.
- `docs/platform/` describes target designs. Do not present a planned capability as implemented; check the code and tests first.
