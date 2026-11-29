---
name: rust
description: "Build, test, review, and secure Rust projects."
metadata:
  applies-to: "**/*.rs,**/Cargo.toml,**/Cargo.lock"
---

# Rust Development

Use this skill for Rust code, Cargo projects, and Rust reviews. Follow the [Rust Book](https://doc.rust-lang.org/book/), [API Guidelines](https://rust-lang.github.io/api-guidelines/), and [Rust Style Guide](https://doc.rust-lang.org/nightly/style-guide/) where they fit the project.

## Start with the repository

- Read applicable `AGENTS.md` and project guidance; inspect workspace manifests, toolchain files, CI, and existing scripts.
- Identify the target (application, library, proc macro, FFI, `no_std`, or workspace), and preserve its edition, MSRV, features, dependency policy, and conventions. Do not make incidental toolchain or dependency upgrades.
- Trace existing ownership and call paths before architectural changes. Keep reusable domain/application behavior in shared layers; interface adapters should translate protocol/arguments and wire dependencies.
- Respect branch, worktree, and coordination constraints precisely; never infer unverified remote or other-machine state.

## Core practices

- Prefer simple, idiomatic code and compile-time guarantees. Keep functions focused; use types/enums to represent valid states.
- Borrow when ownership is unnecessary; use newtypes for domain identifiers, `Option` instead of sentinels, and exhaustive matches for important state.
- Keep visibility minimal (`private`, then `pub(crate)`, then public). Document public APIs and their errors, panics, and examples where relevant.
- Use `Result` for recoverable failures, propagate with `?`, and add context at boundaries. Libraries should expose matchable error types; applications may use `anyhow` where callers do not match variants. Avoid logging and returning the same failure at multiple layers.
- Follow the project's async runtime and synchronization patterns. Do not block executor threads; keep lock scopes short; prefer message passing where it simplifies shared state.
- Treat these as defaults, not absolutes. Explain material trade-offs when project constraints differ.

## Workflow and verification

1. Inspect relevant code, callers, tests, and project CI; reproduce the reported failure before editing. For CI, inspect the named job’s completed step and retrieve its full log when the supplied tail lacks the compiler/linter diagnostics; don’t infer the cause from the final summary line.
2. Make the narrowest change that addresses the behavior, updating all affected call sites and regression tests. For platform-specific implementations, cfg-gate private helpers/constants/imports to the platforms that use them; keep cross-platform public stubs if callers need a stable API, and scope platform-specific unit tests to the target they exercise.
3. Run focused tests first, then the relevant workspace/target/feature checks, formatting, Clippy, and docs as applicable. Mirror the failing CI command and target when practical; distinguish a target-toolchain/setup limitation from a code diagnostic. Respect restricted Cargo ownership and do not run prohibited commands. If workspace formatting fails on unrelated files, do not run a formatter that rewrites the workspace; format/check only touched Rust files and report the pre-existing drift separately.
4. Before adding a CLI subcommand beside a trailing catch-all argument, inspect the parser derive and existing invocation forms. Add parser regression tests for the new command and legacy forwarding, and search for struct literals affected by new fields. Clap trailing arguments can consume a would-be subcommand before it is parsed; verify actual token results rather than assuming derive attributes establish precedence.
5. When a crate check fails, trace each diagnostic and distinguish changed-code failures from unrelated compile/API drift. Do not broaden the task to repair unrelated call sites; report blockers and what verification could still complete.
6. Review the diff and report exactly what ran and passed. A timeout is not a pass; identify skipped platforms/features and unavailable tools.

Read references on demand:

- [Coding style and API design](references/coding-style.md) for naming, ownership, module/API design, errors, concurrency, performance, and idioms.
- [Testing and verification](references/testing.md) for test placement, feature/target selection, tool commands, and evidence reporting.
- [Security](references/security.md) for dependencies, unsafe, filesystem boundaries, concurrency/atomicity, and security-audit workflow.
- [Development workflow](references/workflow.md) for CI diagnosis, stale diagnostics, cross-adapter architecture, and review practices.
- [Patterns](references/patterns.md) for illustrative design patterns.
- [Filesystem security](references/filesystem-security.md) for path-resolution details and TOCTOU guarantees.
- [CLI adapter validation](references/cli-adapter-validation.md) when validating shared behavior across CLI/MCP adapters.
- [Hooks](references/hooks.md) when the repository uses Rust-specific hooks.

## Avoid common mistakes

- Do not cargo-update blindly, assume all features are compatible, or treat one generic test command as complete verification.
- Do not use `unwrap()`/`expect()` in production code without a justified invariant; do not clone just to silence the borrow checker.
- Do not claim filesystem TOCTOU safety from canonicalization or check-then-open; consult [filesystem security](references/filesystem-security.md).
- Do not leave speculative partial fixes. If the cause is unconfirmed or the complete fix cannot be tested, revert only your own incomplete edits and report the verified blocker.

## Small example

```rust
async fn find_user(
    id: UserId,
    repo: &impl UserRepository,
) -> Result<User, UserError> {
    repo.find(id).await?.ok_or(UserError::NotFound(id))
}
```
