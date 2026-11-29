# Rust Testing and Verification

## Choose meaningful coverage

- Test observable behavior and edge cases, not implementation details. Add regression tests for fixes; use property-based or fuzz testing when input spaces or invariants warrant it.
- Unit tests usually live in `#[cfg(test)] mod tests` near the code; integration tests in `tests/`; public examples belong in doc tests.
- Use one `#[test]` per distinct behavior or table-driven cases for similar inputs. Assert useful expected values; use `#[should_panic]` only for intentionally panicking APIs.
- Check the repository CI matrix before selecting targets/features. `--all-features` is not always valid: features can be mutually exclusive, expensive, or platform-specific.
- For libraries, verify supported feature combinations and claimed MSRV where feasible. Respect locked dependencies when reproducibility is required.

## Discover project tools first

Inspect `rust-toolchain.toml`/`rust-toolchain`, `Cargo.toml`, CI and scripts. Check `rustc --version`, `cargo --version`, installed components, and whether optional tools exist; do not assume `cargo-nextest`, `cargo-audit`, `cargo-deny`, coverage, or Miri is installed.

Common checks, adapted to the project:

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --no-deps
```

Select the relevant package, binary, target, feature set, and target platform when workspace-wide checks are excessive or invalid. `cargo nextest run` may replace tests when configured. Coverage tools include `cargo llvm-cov` and `cargo tarpaulin`; use benchmarks/profilers only when relevant.

Respect the pinned toolchain, crate/workspace edition, CI command and session restrictions. When Cargo is restricted, use permitted standalone `rustfmt` without overriding the edition; an explicit mismatched edition can cause false failures and rewrites.

## Diagnose failures before editing

- Obtain the actual failing-step diagnostic before changing code; cleanup tails alone may omit the cause.
- Check the exact source revision/SHA and cfg/platform-gated definitions. A host check does not compile every platform branch.
- If a diagnostic refers to code that differs from current source, inspect process state and the current diff, then rerun one focused command; fresh output supersedes stale failures.
- For CI where logs are unavailable while another matrix job is running, retrieve the individual job log through the repository's approved tooling and isolate the first source diagnostic.
- Search all callers/tests after changing a helper/API; avoid modifying unrelated dirty files.

## Report evidence accurately

Run focused regression checks first, then relevant broader tests, formatting, Clippy, docs, and diff review as applicable. Report exact commands, target/feature scope and outcomes. Distinguish failures, timeouts, skipped platforms/features, and unavailable tools. A timeout is not a pass; one platform does not verify platform fallbacks. Do not imply generic commands fully verify the project.

## Formatting and CI specifics

Use the project-pinned `rustfmt` and its crate/workspace edition. For formatting CI failures inspect the formatter diff and verify the exact changed files and edition before editing. A one-file formatting check is not proof of workspace formatting. If FFI is involved, verify supported targets: platform-specific ABI types can differ (for example, `mode_t` width on Linux vs macOS).
