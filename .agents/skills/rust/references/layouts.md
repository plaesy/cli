# Rust Project Layouts

Use this reference when creating a crate, splitting a crate, adding a workspace member, or deciding where code and tests belong. Cargo's own rules come first; the rest are conventions that have held up in large workspaces.

Sources: [Cargo Book, Package Layout](https://doc.rust-lang.org/cargo/guide/project-layout.html), [Cargo Book, Workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html), [matklad, Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html), [Microsoft Rust Guidelines, Project](https://microsoft.github.io/rust-guidelines/guidelines/project/).

## Single package

Cargo discovers targets from fixed paths. Use them instead of custom `[[bin]]` or `[[test]]` entries unless there is a reason.

```text
my-crate/
├── Cargo.toml
├── Cargo.lock          # commit for binaries and applications
├── build.rs            # optional build script
├── src/
│   ├── lib.rs          # library root (default library target)
│   ├── main.rs         # binary root (default binary target)
│   └── bin/
│       └── tool.rs     # extra binary: target "tool"
├── tests/
│   ├── api.rs          # integration test: one file, one test crate
│   └── flow/
│       └── main.rs     # integration test with helper modules next to it
├── benches/
│   └── throughput.rs   # needs a bench harness setting
└── examples/
    └── basic.rs        # run with `cargo run --example basic`
```

- A package can have both `src/lib.rs` and `src/main.rs`. The binary then uses the library as an external crate, which tests the public API the same way users will use it.
- `src/bin/*.rs` and `src/bin/*/main.rs` are discovered automatically. Keep binaries thin; the logic belongs in the library.
- Integration tests in `tests/` see only the public API. Private logic is tested by unit tests inside the module.
- Put shared test helpers in `tests/common/mod.rs` (or `tests/common/`), not in `tests/common.rs`. Otherwise Cargo treats the file as its own test crate.

## Module files

- Prefer `foo.rs` with `foo/child.rs` over `foo/mod.rs` (2018 edition and later). Both work, but mixing the two styles in one tree hurts navigation.
- Keep `lib.rs` short: module declarations, the public re-exports, and crate-level docs (`//!`).
- Use `pub(crate)` for internal items. Re-export the stable surface from `lib.rs` so internal moves do not break callers.

## Unit tests

Unit tests live next to the code they test, inside the same file:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_name() {
        assert!(Name::new("").is_err());
    }
}
```

Move a test module to its own file (`#[cfg(test)] #[path = "parser_test.rs"] mod tests;`) only when the file is hard to read. Keep it next to the module it tests.

## Workspace

Use a workspace when several packages share versions, release together, or depend on each other. A workspace is not needed for one crate.

```text
repo/
├── Cargo.toml          # virtual manifest: [workspace] only, no [package]
├── Cargo.lock          # one lock file for the whole workspace
├── rust-toolchain.toml
└── crates/
    ├── core/           # package "app-core"
    ├── store/          # package "app-store"
    └── cli/            # package "app-cli" (binary)
```

Root manifest rules:

- Set `resolver = "2"` (or `"3"` on edition 2024, after checking MSRV). Cargo does not infer it from the edition in a virtual manifest.
- Declare shared versions once in `[workspace.dependencies]` and inherit them with `dep.workspace = true` in each member.
- Share metadata (`version`, `edition`, `rust-version`, `license`) through `[workspace.package]` and `field.workspace = true`.
- Share lints through `[workspace.lints]`. Each member opts in with `[lints] workspace = true`.
- Use `default-members` for the crate that plain `cargo build` should build. Keep it small when the workspace is large.
- Use `[patch.crates-io]` only for temporary fixes or vendored code, and document the reason next to it.

### Flat or nested

Prefer one flat `crates/` directory with sibling crates. Matklad's large-workspace notes argue that nested trees drift over time, and a flat layout needs no maintenance. Microsoft's guidelines take the same position: all crates are siblings under one folder, and the root manifest is the only workspace file.

Nested folders such as `crates/<product>/<layer>/<name>` are workable when the product count is large, but only if the rule is written down and checked by a test. Without a check, the tree slowly stops matching the rule.

### Start small

- One crate until a real boundary appears. A boundary is something that must be versioned, reused by another binary, or kept free of a heavy dependency.
- Split when a crate needs a dependency that other crates must not pull in (for example a database driver, an async runtime, or a GUI toolkit). The split is what keeps the dependency out.
- Watch for cycles. If crate A needs B and B needs A, the shared types belong in a third crate.

## Layered boundaries

When one workspace holds domain logic, adapters, and interfaces, make the direction of dependencies explicit:

| Layer | Holds | May depend on | Must not depend on |
|---|---|---|---|
| domain | rules, types, state machines | other domain crates, kernel | I/O crates (async runtimes, databases, HTTP, file watchers) |
| service | use cases that combine domain crates | domain | interface crates |
| adapter | I/O: storage, network, processes, external APIs | domain, kernel | interface crates |
| interface | CLI, HTTP, MCP, WebSocket, editor surfaces | service, domain, adapters (only for wiring) | other interface crates |
| kernel | shared primitives (JSON helpers, errors, IDs) | std | everything above |

Rules that keep this honest:

- Write the rule down in one place (an ADR or the root docs), then enforce it with a test. A test that reads each crate's `Cargo.toml` and fails on a forbidden dependency is cheap and catches drift.
- Interface crates translate arguments and protocol messages into service calls. They do not contain business rules.
- Wire concrete adapters in one composition point (a `main` or a `wiring` module), not inside domain code.
- Keep the public types of a domain crate free of transport types (no `serde_json::Value` in domain signatures unless the domain itself is JSON-shaped).

## Facade crate

A facade package re-exports modules from several crates under one name. It keeps old import paths working after code moves:

```rust
// crates/app/src/lib.rs
pub use app_core::model;
pub use app_store as store;
pub use app_cli::run;
```

The binary then does nothing except parse arguments and call the facade:

```rust
// crates/app/src/main.rs
fn main() -> std::process::ExitCode {
    app::run()
}
```

Use a facade when many paths are public and must stay stable. Do not use it to hide a bad dependency graph.

## Integration test placement

- Test one crate's public API in that crate's `tests/`.
- Test behavior that spans crates (CLI end to end, service plus adapter) in the crate that owns the composition, usually the binary crate's `tests/`.
- Heavy or environment-dependent tests (real database, downloaded model, network) skip with a clear message when the resource is missing. Do not let them fail the default test run silently.
- Name test files after the behavior (`crash_recovery.rs`), not the ticket number.

## Naming

- Crate names share a prefix with the project (`app-core`, `app-store`). The Rust import name uses underscores (`app_core`).
- Package directory names match the package name without the prefix when the tree is flat (`crates/core` for `app-core`), or keep the full name. Pick one rule and keep it.
- Module and file names are `snake_case`. Type names are `UpperCamelCase`. Binary target names are `kebab-case`.
- Do not name a crate `utils`, `common`, or `helpers` without a clear scope. Name the thing it holds, or put the code next to its only user.

## Adding a crate: checklist

1. Choose the layer (domain, service, adapter, interface, kernel, support) and write the dependency rule for it.
2. Create `crates/<area>/<name>/Cargo.toml` with `name`, `version.workspace = true`, `edition.workspace = true`, `rust-version.workspace = true`, and `[lints] workspace = true`.
3. Add the path to `[workspace] members`. Add it to `default-members` only if plain `cargo build` should build it.
4. Declare shared dependencies through `[workspace.dependencies]`; do not pin a new version in the member.
5. Put unit tests inline and integration tests in `tests/`.
6. Run the scoped commands for this crate only (`cargo build -p <name> --locked`, `cargo test -p <name> --locked`, `cargo clippy -p <name> --all-targets --locked -- -D warnings`).
7. Run the architecture or dependency test if the repository has one.

## This repository (Plaesy)

Verified from the tree and `Cargo.toml` on 2026-12-01. The workspace has 49 members, and every one is under `crates/plaesy/`.

```text
crates/plaesy/
├── kernel/          shared primitives (JSON helpers)
├── dto/             transport-neutral data types
├── service/         application services that combine domain crates
├── domain/          business rules, no I/O
│   ├── api, app, data, design, flow, identity, workflow
├── adapter/         outbound I/O and integrations
│   ├── memory, relay, runtime, runstore, sqlite, pty, sync, http-client,
│   │   tenancy-postgres, design-ir
│   ├── model-ollama, model-openai-tools, model-anthropic-tools
│   ├── import-sql, import-tasks, import-code-{rust,python,go,javascript}
│   └── codegen-{rust,go,js,sql}
├── interface/       inbound surfaces
│   ├── cli, http, mcp, ws, acp
│   └── client       visual flow editor skeleton (ADR 0011)
├── support/         tooling: analysis, collab, common, designlint, loop,
│                    mdlint, plugins, tasks
├── plugin/sdk       plugin SDK
└── plaesy/          facade package: binary src/main.rs, src/lib.rs re-exports,
                     tests/, benches/, examples/
```

How this repository applies the rules above:

- **Flat sibling crates in a nested tree.** The category folders are a grouping, not a dependency rule. Each crate is still a sibling package in the workspace.
- **Facade.** `crates/plaesy/plaesy/src/lib.rs` re-exports modules under their old `plaesy::<module>` paths (`plaesy::cli`, `plaesy::memory`, `plaesy::tasks`). `main.rs` only parses `clap` arguments and calls `plaesy::cli::run`. New subcommand logic goes in `interface/cli`, not in the binary.
- **Domain purity.** `domain/*` must not depend on tokio, axum, rusqlite, ureq, notify, ort, usearch, keyring, reqwest, or hyper. `tests/architecture_test.rs` enforces this. Keep it passing when adding a domain crate.
- **Test placement.** Unit tests sit in the module file or in a sibling `*_test.rs` file (for example `interface/http/src/auth_test.rs`). Integration tests sit in the crate's `tests/`, and the binary's integration tests sit in `crates/plaesy/plaesy/tests/`. Tests that need a downloaded model skip when the model is missing.
- **Shared versions.** Versions are declared once in the root `[workspace.dependencies]`. Members inherit them. `[workspace.lints]` sets `unsafe_op_in_unsafe_fn = "warn"` for every member.
- **Vendored code.** `vendor/laya-decision` is a path dependency. `vendor/esaxx-rs` is patched through `[patch.crates-io]` to avoid an MSVC CRT conflict. Change vendored code only when necessary, and say so in the commit.
- **Toolchain.** `rust-toolchain.toml` pins `1.99.1` with `rustfmt` and `clippy`. There is no `.cargo/config.toml`, `clippy.toml`, `rustfmt.toml`, or `deny.toml` at the root.

Known gaps between `AGENTS.md` and the tree:

- `AGENTS.md` cites `docs/adr/0003-crate-structure.md` and `docs/adr/0011-client-structure.md`, but `docs/adr/` does not exist in this checkout. Treat the module-to-crate map as unverified until the ADRs are found.
- `AGENTS.md` cites `docs/memory/` and `docs/platform/`. Neither exists in this checkout. `docs/` contains `commands/`, `features/`, `README.md`, and `Plaesy.figcraft`.

## Anti-patterns

- A `[package]` section in the root of a workspace that is meant to be virtual. It makes the root a package and changes which crate `cargo build` builds.
- Deep nesting that forces relative paths such as `../../../shared`.
- Copies of the same dependency version in several member manifests.
- A `common` crate that every other crate depends on. It becomes the place where unrelated code accumulates.
- Interface crates depending on each other (CLI importing the HTTP crate to reuse a helper). Move the helper down a layer.
- Tests that need a real service but run by default with no skip.
- `mod.rs` and `foo.rs` for the same module.
