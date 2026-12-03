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
- Identify the target (application, library, proc macro, FFI, `no_std`, or workspace), and preserve its edition, MSRV, features, dependency policy, and conventions. Read `rust-version`, workspace/package feature declarations, and CI's toolchain/feature matrix; do not make incidental toolchain or dependency upgrades.
- Treat MSRV as a compatibility contract: avoid APIs, syntax, and dependency versions newer than the declared `rust-version`. Verify with that toolchain where available, and separate MSRV failures from current-stable checks.
- Keep Cargo features additive and composable unless the project explicitly defines mutually exclusive modes. Check `default-features`, optional dependencies, `cfg(feature = ...)`, and feature forwarding across workspace crates; test relevant minimal/default and supported combinations rather than assuming `--all-features` is valid.
- Trace existing ownership and call paths before architectural changes. Keep reusable domain/application behavior in shared layers; interface adapters should translate protocol/arguments and wire dependencies.
- Respect branch, worktree, and coordination constraints precisely; never infer unverified remote or other-machine state. Before implementing a broad feature request in a coordinated repo, inspect the task board and each relevant task's owner, dependencies, and review status; keep gated or owned slices untouched, and avoid creating parallel work for capabilities already implemented or tracked.

## Rustdoc and API documentation

Use the [Rustdoc Book](https://doc.rust-lang.org/rustdoc/) as the reference for generated API docs, Markdown, intra-doc links, doctests, rustdoc lints, and rustdoc flags. Prefer stable rustdoc behavior; explicitly label nightly-only features and verify them against the project's pinned toolchain before using them.

- Write `///` docs for public items and `//!` crate/module overview docs. Explain purpose, important invariants, inputs/outputs, errors, panics, safety requirements, and behavioral guarantees; avoid merely restating the signature.
- Add `# Examples` with runnable, representative examples for public APIs when useful. Treat doctests as executable tests: use assertions, keep examples compiling on the supported MSRV/features, and mark intentional non-compiling or ignored examples with the appropriate rustdoc code-block annotation rather than misleading readers.
- Use intra-doc links such as [`Type`], [`Self::method`], and [`crate::module`]. Resolve ambiguity with rustdoc disambiguators (for example, [`struct@Name`] or [`Name()`]); do not silence broken-link warnings as a shortcut.
- Keep code examples scoped to the public API. Remember doctests link against the crate as an external user would; use unit tests for private implementation details. Avoid relying on undocumented doctest preprocessing or hidden lines without making the rendered example understandable.
- For conditional APIs, document the actual feature/platform requirement and keep `#[cfg(...)]` truthful. `#[doc(cfg(...))]` and `#[doc(auto_cfg)]` may be unstable depending on toolchain; do not copy nightly examples into stable crates without checking.
- Consider `#![warn(missing_docs)]` for public libraries and keep rustdoc link warnings enabled. Relevant rustdoc lints include `broken_intra_doc_links` and `private_intra_doc_links`; check the exact availability/defaults for the pinned compiler.
- Verify documentation with the project's scoped command, commonly `cargo doc -p <crate> --no-deps` and `cargo test -p <crate> --doc`. For workspace changes, choose appropriate package/features/targets; `cargo doc` alone does not execute examples. Use `RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links"` only when compatible with the project and toolchain.
- Treat rustdoc command-line flags as separate from Cargo flags: pass rustdoc options through Cargo's documented rustdoc-args mechanism, and inspect `cargo doc --help`/`rustdoc --help` for the installed toolchain rather than assuming options are stable.

## Core practices

- Prefer simple, idiomatic code and compile-time guarantees. Keep functions focused; use types/enums to represent valid states.
- Borrow when ownership is unnecessary; use newtypes for domain identifiers, `Option` instead of sentinels, and exhaustive matches for important state.
- Keep visibility minimal (`private`, then `pub(crate)`, then public). Document public APIs and their errors, panics, and examples where relevant.
- Use `Result` for recoverable failures, propagate with `?`, and add context at boundaries. Libraries should expose matchable error types; applications may use `anyhow` where callers do not match variants. Avoid logging and returning the same failure at multiple layers.
- Follow the project's async runtime and synchronization patterns. Do not block executor threads; keep lock scopes short; prefer message passing where it simplifies shared state.
- Treat these as defaults, not absolutes. Explain material trade-offs when project constraints differ.

## Workflow and verification

1. Inspect relevant code, callers, tests, and project CI; reproduce failures before editing. For a read-only feature/CLI audit, pin and re-check branch/SHA/worktree first, avoid source edits and unrelated worktrees, and record the exact SHA in the audit artifact. Trace parser registration and dispatch to handlers, then independently inspect assertions and user docs; label each evidence type separately and preserve gaps rather than inferring behavior.
2. For CLI inventories, compare executable `--help`, parser declarations, and dispatch. An enum variant alone does not prove exposure; trace trailing arguments, flags, aliases, hidden commands, and delegated parsers. For APIs, enumerate route registrations and protocol dispatch; distinguish inbound methods from outbound peer calls and pure route functions from socket/server paths. Map each leaf/route/tool to named assertions, not test file names or counts. Keep docs/specs/ADRs separate from implementation proof; record source/docs mismatches as unresolved discrepancies until exposure is verified.
3. When mapping test evidence, extract named test functions and inspect their bodies before assigning coverage. Separate helper behavior from parser/CLI dispatch and transport end-to-end coverage; grouped round-trip tests may support multiple leaves but do not prove every schema, error branch, or option. Mark “no direct assertion located” as an audit gap, not proof that no indirect coverage exists. Record test execution results separately from discovered test names, and never upgrade status without a fresh run.
4. For docs inventories, keep the feature catalog distinct from tutorials, how-to guides, reference pages, and design explanations. Include source paths and test names with each evidence claim; state test results and unresolved failures explicitly. Avoid duplicate or contradictory gap lists: maintain one concise numbered list, update it when mapping progress is made, and validate the final Markdown plus whitespace/diff checks.
5. For CLI additions, trace command registration, dispatch, telemetry naming, root discovery, and nearby parser/test conventions together; verify built command `--help`, not just parser unit tests. When a command writes a format consumed by another crate/module, pass the generated artifact through that real consumer in a focused test; a locally duplicated parser can validate the wrong contract. For scanners and policy commands, exercise the real CLI on temporary synthetic inputs and assert findings, redaction of both values and paths, false-positive behavior, and exit status in each output format; helper/string-predicate tests do not prove emitted output or policy enforcement. Also call the scanner’s actual scan API with targeted fixtures to verify every rule family, and distinguish valid permissive formats (such as JSONC comments/trailing commas) from malformed input. Fail visibly on discovered-file read errors rather than silently reporting a clean scan. Keep structural document validation separate from task lifecycle or executable contracts. Before adding a subcommand beside a trailing catch-all, inspect parser derive and invocation forms, add parser regressions for new command and legacy forwarding, and check actual token results.
- For APIs and protocols, map each declared route or method to named tests and docs; test names are not runtime execution evidence. Include transport/server coverage separately from router/helper coverage. Distinguish ACP inbound dispatch from outbound peer requests, and WebSocket hub assertions from live server/lag behavior. For a frontend endpoint integration, first trace the server's exact success and error response schemas, then add a narrow adapter function and pure response-decoding tests before wiring UI state; test both successful and domain-error HTTP bodies, since non-2xx responses may still carry useful JSON.
7. For CI, inspect the named job’s completed step and retrieve full logs when the supplied tail lacks diagnostics; do not infer causes from a summary line. If a PR workflow tests a merge commit, inspect both PR head and current base. For enum/list mismatches, compare actual and expected values and trace output to the canonical list/type before changing assertions.
8. Make narrow changes addressing the behavior, update affected call sites and regression tests, then run focused tests and relevant scoped checks. Respect repository restrictions on broader tests/builds. If formatting fails on unrelated files, do not rewrite the workspace; verify only touched files and report pre-existing drift.
9. When a crate check fails, distinguish changed-code failures from unrelated API drift by tracing diagnostics, dependencies, and targets. Do not assume stale artifacts. Do not broaden the task to repair unrelated call sites; report blockers and verified remaining checks.
10. For a rebase with dependent commits, inspect replay order and finish the series before treating compile errors as final. Check disk/memory before isolated builds that rebuild large dependency graphs.
11. Review the diff and report briefly: lead with the result, then exact checks and outcomes, material gaps, and the next step; do not narrate the work. A timeout is not a pass. Identify skipped platforms/features and unavailable tools. For coordinated AO work, obtain the active session ID from `ao session ls --json` (the session record's `id`), export it as `AO_SESSION_ID`, and submit a durable checkpoint with exact fresh command results, limitations, and next step; verify zero exit status. Keep checkpoint notes concise enough for the reporting command's text limit; if rejected, shorten and retry rather than assuming it was saved. Do not assume the environment injects session binding, and do not invent an ID. Before starting Cargo, inspect process state and shared target-dir use; serialize builds that share a Cargo target because lock contention wastes time and a timed-out caller may leave its build running. If a command times out, inspect its PID/process group before retrying, and distinguish your own job from other worktrees' jobs. For a new adapter-test module, match its visibility to Rust's sibling-module rules (`pub(super)` or a parent test module) and compile the focused test immediately; test code in a sibling cannot import a private helper. When checks are piped through `tail`, `grep`, or another command, do not trust the pipeline exit code as Cargo's result; rerun without the pipe or enable `pipefail` before recording success. Before opening a PR, check for duplicates by head branch and feature; after creating or updating it, verify PR state/head SHA and remote branch SHA, and state explicitly that it remains unmerged. Publish only when the user's latest instruction authorizes it. For a slice added after a PR is opened, first re-check active task/worker ownership and the PR's current head; explain the non-overlap boundary, then run focused regression tests. Keep new work uncommitted/unpublished unless the user authorizes publication; report the PR/branch URL separately from whether the new work is actually on it. Never leave the durable report stale: report the exact local/reported/remote SHA distinction, whether CI has been rerun, and whether the new work is committed or published.
2. Make the narrowest change that addresses the behavior, updating all affected call sites and regression tests. For CLI additions, trace command registration, dispatch, telemetry naming, root discovery, and nearby parser/test conventions together; verify the built command's `--help` output rather than relying only on parser unit tests. Match document templates and filenames to real project examples, and keep structural document validation separate from task lifecycle or executable contracts. For file creation that must not overwrite or follow an existing target, use exclusive creation (`OpenOptions::create_new`) rather than a check-then-write sequence. For platform-specific implementations, cfg-gate private helpers/constants/imports to the platforms that use them; keep cross-platform public stubs if callers need a stable API, and scope platform-specific unit tests to the target they exercise.
3. Run focused tests first, then the relevant workspace/target/feature checks, formatting, Clippy, and docs as applicable. Mirror the failing CI command and target when practical; distinguish a target-toolchain/setup limitation from a code diagnostic. Respect restricted Cargo ownership and do not run prohibited commands. If workspace formatting fails on unrelated files, do not run a formatter that rewrites the workspace; format/check only touched Rust files and report the pre-existing drift separately.
4. Before adding a CLI subcommand beside a trailing catch-all argument, inspect the parser derive and existing invocation forms. Add parser regression tests for the new command and legacy forwarding, and search for struct literals affected by new fields. Clap trailing arguments can consume a would-be subcommand before it is parsed; verify actual token results rather than assuming derive attributes establish precedence.
5. When a crate check fails, trace each diagnostic and distinguish changed-code failures from unrelated compile/API drift. Do not attribute mismatches to stale artifacts merely because source signatures appear correct; inspect the full compiler output, dependency source, and build target before choosing that diagnosis. For enum/list output mismatches, compare actual and expected values, then trace the output back to its canonical list/type before changing assertions; never invent a variant based on an output label without inspecting the merged source. Do not broaden the task to repair unrelated call sites; report blockers and what verification could still complete.
6. For a rebase with several dependent commits, inspect the remaining replay order and finish the full series before treating compile errors as final; run the affected crate tests at the completed head. If isolated Cargo builds are needed, check disk and memory first because a fresh target recompiles the entire dependency graph.
6. Review the diff and report exactly what ran and passed. A timeout is not a pass; identify skipped platforms/features and unavailable tools.

Read references on demand:

- [Coding style and API design](references/coding-style.md) for naming, ownership, module/API design, errors, concurrency, performance, and idioms.
- [Testing and verification](references/testing.md) for test placement, feature/target selection, tool commands, and evidence reporting.
- [Security](references/security.md) for dependencies, unsafe, filesystem boundaries, concurrency/atomicity, and security-audit workflow.
- [Project layouts](references/layouts.md) for crate and folder structure, workspace manifests, layered boundaries, facade crates, and test placement.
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
