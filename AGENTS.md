# AGENTS.md

This file gives coding agents guidance for working in this repository.

> Do not ask follow-up questions. Make the best decision yourself (read decisions, knowledge from memory, or research on the internet, in journals, or with context7 for valid information) and report the underlying assumptions once you are done. If you have a question or decision for me, always use "AskUserQuestion" or similar.
> Never wait; always do what you can do.

See also "~/_/AGENTS.md", ".agents/skills/using-plaesy", ".agents/skills/learning", and ".agents/skills/rust".

## Feature status (read before planning)

- Before planning work, read `docs/platform/feature-registry.tsv`. Each row is a capability with a status (`done`, `partial`, `missing`, `deferred`) and repo evidence paths.
- Do not re-plan a capability whose row is `done`. Continue a `partial` row from its notes.
- Validate the registry with `python3 scripts/check_feature_registry.py`. It fails when an evidence path does not exist.
- When you implement a capability, update its row (status and evidence) in the same change.
- The web page `/projects` (and `GET /v1/projects/current/artifacts`) shows ADRs, specs, plans, and this registry.

## Agent skills

### Issue tracker

Issues and specs live in this repository's GitHub Issues. Use `gh`; PRs are not a triage request surface. See `docs/agents/issue-tracker.md`.

### Triage labels

Use the canonical labels `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, and `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Use one glossary: `docs/glossary.md` is the index, and the detailed definitions are in `docs/glossary/*.md`. See `docs/agents/domain.md`.

## Repository state

- The default branch is `main`. Check the active branch with `git branch --show-current` before committing.
- Agent worktrees live under `~/.plaesy/worktrees/`. A worktree can hold uncommitted changes that exist nowhere else. Before removing one, run `git -C <worktree> status --porcelain`; remove it only when that prints nothing, or after the owner decides to discard or commit its changes. Read `main` or the active branch for source of truth.
- Disk: a full workspace build needs many GB under `target/`. `cargo clean` can fail while MCP servers hold `plaesy.exe`; stop those processes first.
- Session state: at the start of a session, read `.plaesy/context.md` and search Plaesy memory with the `memory_search` MCP tool for this project's notes. Verify consequential claims against the repo files before relying on them. At closeout, update the context file when status, decisions, or open items change, following the `learning` skill. The file is tracked, so commit the update with the change it records.
- Commit policy: `AGENTS.md` is tracked. After a change passes the scoped checks for the crates it touches and the Markdown lint, commit it without asking. Use the commit proposal flow and report the commit hash.

## Product audits and gap analysis

- Audit location for this project: the Plaesy vault at `projects/plaesy-cli/audits/` (not in this git tree). Index: `projects/plaesy-cli/audits.md`. This is the `<audits-root>` of the `audits` skill.
- Gap analysis of Plaesy against the 14 audited products: `projects/plaesy-cli/audits/plaesy/gaps/` (start with `README.md`, one file per product).
- Per-product audits (ledger `README.md` and inventory `features/README.md`): `projects/plaesy-cli/audits/<produk>/`.
- Existing Indonesian inventories in this project use the column `Status di plaesy` (the `<subject>` name filled in).
- Markdown lint for audit files: `plaesy validate markdown <files> --no-baseline`.

## Commands

The Rust toolchain is pinned in `rust-toolchain.toml` (1.99.1, with rustfmt and clippy). `Cargo.lock` is committed; always build with `--locked`.

The root is a virtual manifest. `default-members` is the `plaesy` package, so plain `cargo build` builds only the CLI. Use `--workspace` only for the owner's full gate.

Scoped commands for normal work:

```sh
cargo build -p <crate> --locked                          # build one crate
cargo test -p <crate> --locked <name-substring>          # tests in one crate
cargo test -p <crate> --locked -- --exact <full::path>   # one test by full path
cargo test -p plaesy --locked --test <file_stem>         # one integration test file, e.g. run_crash_recovery
cargo clippy -p <crate> --all-targets --locked -- -D warnings
cargo fmt --all -- --check                               # verify formatting
cargo run --locked -- <args>                             # run the CLI from source
```

Owner-only commands (never run them during work; they are too slow):

```sh
make build       # cargo build --workspace --locked
make test        # cargo test --workspace --locked
make test-one TEST=name   # Makefile runs this with --workspace, so it compiles the whole workspace
make lint        # clippy --workspace --all-targets -D warnings
make fmt-check
make verify      # build + test + lint + fmt-check
```

Other targets:

```sh
make reload      # build the debug binary and install it to the user's Plaesy location
make eval        # memory relevance eval (Recall@3 / MRR); run when touching retrieval, ranking, chunking, tokenization
make bench       # criterion benchmarks (or cargo bench --locked)
make package     # release binary + SHA256SUMS in dist/
make model       # fetch the ONNX model via scripts/install-model.sh, once
```

Rules that go with these commands:

- Tests that need a downloaded ONNX model must skip with a message when the model is missing.
- Markdown lint: `plaesy validate markdown <paths> --no-baseline`. The lint must pass for any Markdown you change.
- Workspace-wide lint, workspace builds, and the full test run are owner-only.

Windows notes:

- Git Bash does not put `~/.cargo/bin` on PATH. Run `export PATH="$HOME/.cargo/bin:$PATH"` first.
- `plaesy mcp` keeps the installed `plaesy.exe` locked. Stop it before replacing the binary.
- The installed `plaesy.exe` in `%LOCALAPPDATA%\Plaesy\bin` can lag behind the source. Use `target/debug/plaesy.exe` or `target/release/plaesy.exe` when a fix in this checkout matters.

## Architecture

```text
crates/plaesy/
├── kernel/          shared primitives (JSON helpers)
├── dto/             transport-neutral data types
├── service/         application services that combine domain crates
├── domain/          business rules, no I/O
│   └── api, app, data, design, flow, identity, workflow
├── adapter/         outbound I/O and integrations
│   ├── memory, relay, runtime, runstore, sqlite, pty, sync, http-client,
│   │   tenancy-postgres, design-ir
│   ├── model-ollama, model-openai-tools, model-anthropic-tools
│   ├── import-sql, import-tasks, import-code-{rust,python,go,javascript}
│   └── codegen-{rust,go,js,sql}
├── interface/       inbound surfaces
│   └── cli, http, mcp, ws, acp, client (flow editor skeleton, ADR 0011)
├── support/         tooling: analysis, collab, common, designlint, loop,
│                    mdlint, plugins, tasks
├── plugin/sdk       plugin SDK
└── plaesy/          facade package: binary src/main.rs, src/lib.rs re-exports,
                     tests/, benches/, examples/
```

Layout rules:

- Every package lives under `crates/plaesy/` and is named `plaesy-<name>`. The facade `plaesy` (`crates/plaesy/plaesy`) is the only exception.
- Shared dependency versions are declared once in `[workspace.dependencies]`; members inherit them.
- The facade re-exports modules under their old `plaesy::<module>` paths (`plaesy::cli`, `plaesy::memory`, `plaesy::tasks`), so tests and the binary keep their paths. `main.rs` only parses `clap` arguments and calls `plaesy::cli::run`. New subcommand logic belongs in `interface/cli`, not in the binary.
- Layout and dependency rules are in `.plaesy/decisions/0003-crate-structure.md` (the module-to-crate map is under "Keputusan: struktur di dalam crate") and `.plaesy/decisions/0011-client-structure.md`.

Dependency rules:

- `domain/*` holds IR rules without I/O. `plaesy-domain-*` must not reach tokio, axum, rusqlite, ureq, notify, ort, usearch, keyring, reqwest, or hyper. `tests/architecture_test.rs` checks this.
- `domain/app` depends only on `kernel` and `domain/flow`.
- `adapter/*` holds I/O and integrations. `support/*` holds tooling modules that ADR 0003 does not yet place in a context.
- `interface/*` holds inbound surfaces. `interface/cli` holds the command tree.

Subsystems:

- **Memory engine** (`crates/plaesy/adapter/memory/src/memory/`, docs in `docs/features/memory/architecture.md`). Markdown notes go through an extractor and chunker, then into SQLite (FTS5 keyword leg) and an HNSW index built from ONNX embeddings. Results come from a 70/30 semantic and keyword fusion, each with a citation as path, line range, and revision. The vault is the source of truth; the index and HNSW snapshot are rebuildable caches. Exposed via `plaesy memory ...`, a line-delimited JSON service (`plaesy memory serve`), and MCP (`plaesy memory serve --mcp`). Default embedding model: `multilingual-e5-small`.
- **Task system** (`crates/plaesy/support/tasks/src/tasks/`, `crates/plaesy/interface/cli/src/cli/tasks*.rs`). A task is a folder under `.plaesy/tasks/<status>/` with `task.md`, `issue.json` (dependencies, labels), and `contracts.json` (checklist). Status folders in use: `backlog/`, `doing/`, `review/`, `done/`. The folder name is `<priority>_<kind>-<slug>`, where priority is `critical` or `high` and kind is `feature`, `chore`, and so on. Move a task folder with `git mv` so status changes show up in history. Task folders are tracked in git (`.gitignore` re-includes `.plaesy/tasks/**`); the runtime lock `.plaesy/tasks/.issue-graph.lock` is never committed. `tasks validate` without flags only checks format and completeness and runs no command. `tasks validate --run` runs each `contracts.json` command through Bash, so treat that file as code, and moves a task to `review` only when every check passes and at least one item invokes `plaesy` or `cargo test`. A task moves to `done/` only after its checks pass. Claims use advisory locks under `.claims/`.
- **Relay** (`crates/plaesy/adapter/relay/src/relay.rs`). A local SQLite queue with polling and self-declared identity. This is the existing, local-only inter-agent channel.
- **Replacement platform (in progress).** The spec and plan are in `.plaesy/spec/plaesy-agent-platform/` and `.plaesy/plan/plaesy-agent-platform/`. Its library modules are `identity`, `authz`, `adapter`, `runstore`, `task_run`, `policy`, `secrets`, `runtime`, `evidence`, and `relay::{shared, auth, keys, transport}`. They are not wired into the `plaesy` binary. Decisions are in `.plaesy/decisions.md`; owner-approved items are recorded there, and delegated items are marked revocable. No deployment-gate runbook exists in this checkout.
- **Per-vault local state.** `.plaesy/` in a repository holds task, relay and session state (`tasks/`, `relay.sqlite`, `receipts/`, `presence/`, `analysis/`). Machine-local parts must stay untracked; `make check-artifacts` lists tracked ones.
- **Vendored code.** `vendor/laya-decision` is a path dependency. `vendor/esaxx-rs` is patched in through `[patch.crates-io]` to avoid an MSVC CRT conflict. Change vendored code only when you must, and say so in the commit.

## Conventions that are easy to miss

- Library code returns typed errors (`thiserror`). No `unwrap()`/`expect()` outside tests, except static regex literals and provable invariants, each with an `expect` message stating the invariant.
- Network access at runtime is allowed only when a feature needs it, is enabled explicitly through configuration, and is recorded in `.plaesy/decisions.md` (owner rule, 2026-11-23, section "Aturan runtime jaringan"). Local features (memory, tasks, board, export) stay local by default. Model downloads are approved.
- stdout is a protocol in JSON and MCP service modes. Send diagnostics to stderr.
- Retrieval results must keep source citations and exact line ranges.
- Persisted schema changes migrate on open; add a test that opens an older database.
- User-visible changes update the relevant doc under `docs/commands/` or `docs/features/memory/` and `CHANGELOG.md`.
- Documentation under `.plaesy/spec/` and `.plaesy/plan/` describes proposed target designs, not shipped behavior. When a doc and `plaesy --help` disagree, the executable's help is authoritative.

## Known discrepancies

- `CONTRIBUTING.md` says "Rust 1.92 or newer" and "This project does not run CI", but `rust-toolchain.toml` pins 1.99.1 and `.github/workflows/ci.yml` exists. The workflow runs fmt, clippy, tests, a release build, and an installer end-to-end test on Linux, macOS and Windows. Treat the pinned toolchain and the workflow as current unless the user says otherwise, and check the workflow before assuming it is inactive.

## Agent skills

### Issue tracker

Issues live in GitHub Issues for `plaesy/cli` (uses `gh`). See `docs/agents/issue-tracker.md`.

### Triage labels

Five canonical triage labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

- The Makefile's `test-one` runs `cargo test --workspace`, which conflicts with the rule to avoid workspace compiles during work. Use the scoped `cargo test -p <crate>` form instead, and leave the Makefile as it is until the owner decides.
