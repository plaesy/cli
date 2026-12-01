# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

> I wants do not ask follow-up questions; make the best decision yourself (read decission, knowledge from memory, or research into internet, jurnal, context7 for valid information) and report the underlying assumptions once you are done. But if you have question or decision from me, always use "AskUserQuestion" or similar.
> I wants never wait, always do what you can do.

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

## Architecture

**Layout.** Root `Cargo.toml` is a virtual manifest. Every package lives under `crates/plaesy/` and is named `plaesy-<name>`. Shared dependency versions are declared once in `[workspace.dependencies]`; members inherit them.

**Layers and dependency direction** (ADR 0003, `docs/adr/0003-crate-structure.md`):

- `kernel/`: shared primitives (e.g. JSON helpers).
- `domain/<context>/` (`api`, `app`, `data`, `design`, `flow`, `identity`, `workflow`): business rules. Must not depend on I/O; `domain/app` depends only on `kernel` and `domain/flow`.
- `dto/`: data transfer types, not tied to any transport.
- `service/`: application services that combine domain crates.
- `adapter/<name>/`: outbound I/O and integrations (sqlite, runstore, relay, pty, runtime, sync, http-client, memory, model-* LLM providers, import-*/codegen-* for SQL/code/IR).
- `interface/`: inbound surfaces: `cli`, `http`, `mcp`, `ws`, `acp`, and `client` (the flow editor client, ADR 0011).
- `support/`: tooling crates (analysis, designlint, mdlint, tasks, loop, plugins, common, collab).
- `plugin/sdk`: plugin SDK.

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

- `CONTRIBUTING.md` says "Rust 1.92 or newer" and "This project does not run CI", but `rust-toolchain.toml` pins 1.99.1 and `.github/workflows/ci.yml` exists (fmt, clippy, test, release build on Linux, macOS and Windows). Treat the pinned toolchain and the workflow as current unless the user says otherwise.
