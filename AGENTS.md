# AGENTS.md

This file gives coding agents guidance for working in this repository.

> Do not ask follow-up questions. Make the best decision yourself (read decisions, knowledge from memory, or research on the internet, in journals, or with context7 for valid information) and report the underlying assumptions once you are done. If you have a question or decision for me, always use "AskUserQuestion" or similar.
> Never wait; always do what you can do.

See also "~/_/AGENTS.md", "skills/using-plaesy", "skills/learning", and "skills/rust".

## Commands

Rust toolchain is pinned in `rust-toolchain.toml` (1.99.1, with rustfmt and clippy). `Cargo.lock` is committed; always build with `--locked`.

```sh
make build                      # cargo build --workspace --locked
make test                       # cargo test --workspace --locked
make test-one TEST=name         # run tests whose name matches (equivalent: cargo test --workspace --locked name)
cargo test -p plaesy-adapter-memory --locked <name>   # single crate
make lint                       # clippy --workspace --all-targets -D warnings
make fmt-check                  # cargo fmt -- --check
make verify                     # build + test + lint + fmt-check (run before submitting a change)
make reload                     # build debug binary and install it to the user's Plaesy location
make eval                       # memory relevance eval (Recall@3 / MRR); run when touching retrieval, ranking, chunking, tokenization
make bench                      # criterion benchmarks
make package                    # release binary + SHA256SUMS in dist/
```

Default workspace member is `crates/plaesy/plaesy` (the `plaesy` binary), so plain `cargo build` builds only the CLI. Use `--workspace` for everything.

Tests that need downloaded ONNX models must skip with a message when the model is missing; run `make model` (`scripts/install-model.sh`) once to fetch it.

- Build (scoped): `cargo build -p <crate> --locked`. Workspace or release builds are owner only. The root is a virtual manifest; `default-members` is the `plaesy` package, so bare `cargo test` covers only that package.
- Run from source: `cargo run --locked -- <args>`.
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

## Architecture

**Layout.** Root `Cargo.toml` is a virtual manifest. Every package lives under `crates/plaesy/` and is named `plaesy-<name>`. Shared dependency versions are declared once in `[workspace.dependencies]`; members inherit them.

- `kernel/`: shared primitives (e.g. JSON helpers).
- `domain/<context>/` (`api`, `app`, `data`, `design`, `flow`, `identity`, `workflow`): business rules. Must not depend on I/O; `domain/app` depends only on `kernel` and `domain/flow`.
- `dto/`: data transfer types, not tied to any transport.
- `service/`: application services that combine domain crates.
- `adapter/<name>/`: outbound I/O and integrations (sqlite, runstore, relay, pty, runtime, sync, http-client, memory, model-* LLM providers, import-*/codegen-* for SQL/code/IR).
- `interface/`: inbound surfaces: `cli`, `http`, `mcp`, `ws`, `acp`, and `client` (the flow editor client, ADR 0011).
- `support/`: tooling crates (analysis, designlint, mdlint, tasks, loop, plugins, common, collab).
- `plugin/sdk`: plugin SDK.

The facade package `plaesy` (`crates/plaesy/plaesy`) is the only exception to the `plaesy-*` naming. It holds the binary `src/main.rs`, the library re-exports in `src/lib.rs`, the integration tests, the benches, and the examples. Layout and dependency rules are in `docs/adr/0003-crate-structure.md` and `docs/adr/0011-client-structure.md`. The module-to-crate map is in ADR 0003 (section "Pemetaan modul"). `crates/plaesy/interface/client` (`plaesy-interface-client`) is the skeleton for the visual flow editor.

- **Domain (`crates/plaesy/domain/*`).** IR rules without I/O: `flow`, `data`, `api`, `app`, `design`, `identity` (identity, authz, secrets), `workflow` (runstore, task_run, policy). `plaesy-domain-*` must not reach tokio, axum, rusqlite, ureq, notify, ort, usearch, keyring, reqwest, or hyper; `tests/architecture_test.rs` checks this.
- **Adapters (`crates/plaesy/adapter/*`).** I/O: `memory`, `relay`, `runtime` (the execution adapter contract and the runtime), and `design-ir` (design-ir/1 validator and codegen; feature `designir-dioxus`).
- **Support (`crates/plaesy/support/*`).** Modules that ADR 0003 does not yet place in a context: `common`, `mdlint`, `tasks`, `analysis`, `designlint`, `loop`.
- **Interface (`crates/plaesy/interface/*`).** `cli` (the command tree) and `client` (the editor skeleton).
- The facade re-exports each module under its old `plaesy::<module>` path, so tests and the binary keep their paths.

- **Memory engine (`crates/plaesy/adapter/memory/src/memory/`, `docs/memory/architecture.md`).** Markdown notes go through an extractor and chunker, then into SQLite (FTS5 keyword leg) and an HNSW index built from ONNX embeddings. Results come from a 70/30 semantic and keyword fusion, each with a citation as path, line range, and revision. The index is rebuildable, and the notes are the source of truth.
- **Task system (`crates/plaesy/support/tasks/src/tasks/`, `crates/plaesy/interface/cli/src/cli/tasks*.rs`).** A task is a folder under `.plaesy/tasks/<status>/` with `task.md`, `issue.json` (dependencies, labels), and `contracts.json` (checklist). `tasks validate` runs each `contracts.json` command through Bash, so treat that file as code. A task moves to `done/` only after its checks pass. Claims use advisory locks under `.claims/`.
- **Relay (`crates/plaesy/adapter/relay/src/relay.rs`).** A local SQLite queue with polling and self-declared identity. This is the existing, local-only inter-agent channel.
- **Program in progress: replacement platform.** The spec and plan are in `.plaesy/spec/plaesy-agent-platform/` and `.plaesy/plan/plaesy-agent-platform/`. Its library modules are `identity`, `authz`, `adapter`, `runstore`, `task_run`, `policy`, `secrets`, `runtime`, `evidence`, and `relay::{shared, auth, keys, transport}`. They are not wired into the `plaesy` binary. Decisions are in `docs/platform/decisions.md`. Owner-approved items are recorded there; delegated items are marked revocable. Deployment gates are in `docs/platform/runbooks/release-checklist.md`.
- **Vendored code.** `vendor/laya-decision` is a path dependency. `vendor/esaxx-rs` is patched in through `[patch.crates-io]` to avoid an MSVC CRT conflict. Change vendored code only when you must, and say so in the commit.

**Facade.** `crates/plaesy/plaesy/src/lib.rs` re-exports modules from the owning crates (`plaesy::cli`, `plaesy::memory`, `plaesy::tasks`, ...) so the binary, integration tests and examples keep stable paths. `main.rs` only parses `clap` args and calls `plaesy::cli::run`. New subcommand logic belongs in `interface/cli`, not in the binary.

**Memory subsystem** (`adapter/memory`, documented in `docs/memory/`): a local, single-user engine that indexes a folder of Markdown notes into SQLite (WAL, FTS5 keyword leg) plus a usearch HNSW vector index (ONNX embeddings, default `multilingual-e5-small`). Search fuses keyword and semantic scores, then applies tier/trust/staleness filters and returns verbatim passages with citations (`path:line:revision`). The vault is the source of truth; the index and HNSW snapshot are rebuildable caches. Exposed via `plaesy memory ...`, a line-delimited JSON service (`memory serve`), and MCP (`memory serve --mcp`).

**Per-vault local state.** `.plaesy/` in a repository holds task, relay and session state (`tasks/`, `relay.sqlite`, `receipts/`, `presence/`, `analysis/`). Machine-local parts must stay untracked; `make check-artifacts` lists tracked ones.

## Conventions that are easy to miss

- Library code returns typed errors (`thiserror`). No `unwrap()`/`expect()` outside tests, except static regex literals and provable invariants, each with an `expect` message stating the invariant.
- Network access at runtime is allowed only when a feature needs it, is enabled explicitly through configuration, and is recorded in `docs/platform/decisions.md` (owner decision 2026-11-23). Local features (memory, tasks, board, export) stay local by default. Model downloads are approved.
- stdout is a protocol in JSON and MCP service modes. Send diagnostics to stderr.
- Retrieval results must keep source citations and exact line ranges.
- Persisted schema changes migrate on open; add a test that opens an older database.
- User-visible changes update the relevant doc under `docs/commands/` or `docs/memory/` and `CHANGELOG.md`.
- `docs/platform/` describes a proposed target design, not shipped behavior. When a doc and `plaesy --help` disagree, the executable's help is authoritative.

## Known discrepancies

- `CONTRIBUTING.md` says "Rust 1.92 or newer" and "This project does not run CI", but `rust-toolchain.toml` pins 1.99.1 and `.github/workflows/ci.yml` exists. The workflow runs fmt, clippy, tests, a release build, and an installer end-to-end test on Linux, macOS and Windows. Treat the pinned toolchain and the workflow as current unless the user says otherwise, and check the workflow before assuming it is inactive.

## Repository state

- The default branch is `main`. Check the active branch with `git branch --show-current` before committing; integration work for agent features lives on `integrate/agent-features`.
- Agent worktrees live under `~/.plaesy/worktrees/agent-*`, outside the repo; older sessions may still have them in `.claude/worktrees/agent-*`. Committed work there is merged or lives on its branch, but a worktree can also hold uncommitted changes that exist nowhere else. Before removing one, run `git -C <worktree> status --porcelain`; remove it only when that prints nothing, or after the owner decides to discard or commit its changes. Read `main` or the active branch for source of truth.
- Disk: a full workspace build needs many GB under `target/`. `cargo clean` can fail while MCP servers hold `plaesy.exe`; stop those processes first.
- Session state: at the start of a session, read `.plaesy/context.md` and search Plaesy memory with the `memory_search` MCP tool for this project's notes. Verify consequential claims against the repo files before relying on them. At closeout, update it when status, decisions, or open items change, following the `learning` skill. The file is tracked, so commit the update with the change it records.
- Commit policy: `AGENTS.md` is tracked. After a change passes the scoped checks for the crates it touches and the Markdown lint, commit it without asking. Use the commit proposal flow and report the commit hash.
- `docs/platform/` describes target designs. Do not present a planned capability as implemented; check the code and tests first.
