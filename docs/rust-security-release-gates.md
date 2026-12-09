# Rust security and release gates

This document records the gates that are evidenced by the repository today. It
separates checks already enforced by GitHub Actions from policy that is prepared
but still needs an owner-approved release profile and CI integration.

## Current enforced CI gates

`.github/workflows/ci.yml` currently runs the following on `ubuntu-24.04`,
`macos-15`, and `windows-latest`:

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`
- `cargo build --release --locked --bin plaesy`
- platform packaging, extraction, installer execution, and the ignored
  `install_e2e` lifecycle test

The workflow checks out with `persist-credentials: false`, uses read-only
repository permissions, fails on missing release artifacts, and uploads the
verified platform bundle plus its SHA-256 checksum file. The release workflow
extends this to Linux x86_64/arm64, macOS x86_64/arm64, and Windows x86_64;
it validates the tag against `Cargo.toml`, rebuilds with `--locked`, runs the
installer lifecycle test, and attests each platform bundle with GitHub
artifact attestations.

These statements describe workflow configuration. They are not a claim that a
particular GitHub run or release has passed. The workflow does not currently
include an explicit `rustc --version`/`cargo --version` step, so a completed CI
log proving the pinned versions is still an integration gap.

## Rust and dependency policy

- `rust-toolchain.toml` pins Rust `1.99.1` and requires `rustfmt` and `clippy`.
- `Cargo.lock` is committed and all current CI Cargo commands use `--locked`.
- The workspace root is a virtual manifest; the default member is the `plaesy`
  application. The full workspace is explicitly selected in CI.
- `deny.toml` is the checked-in starting policy for advisory, license, source,
  and duplicate-version review. It does not by itself execute a check.

The intended command, once the owner approves the dependency policy and the CI
integrator wires the tool into the workflow, is:

```sh
cargo deny check advisories bans licenses sources
```

No local `cargo-deny` executable was available when this policy was recorded,
so no advisory or license result is asserted here. Findings must be recorded
with a linked disposition; do not add blanket ignores to make the check green.

## Secure-default expectations

For new Rust code, the default is safe Rust and typed, contextual errors. An
`unsafe` exception requires a review note naming the soundness invariant,
supported platforms, and focused tests. Boundary code must validate input,
bound asynchronous work, and provide cancellation/timeouts and graceful
shutdown where applicable. Existing code and third-party dependencies are not
represented as reviewed merely because these expectations are documented.

Focused property, fuzz, or adversarial tests are required for the first
approved trust boundaries and persistence/protocol formats. The first slice,
its boundaries, and any exclusions remain owner decisions; this repository does
not invent them.

## Release evidence and unresolved owner decisions

The release workflow provides configured build, packaging, checksum, lifecycle,
and attestation steps. It does not establish reproducible-build equivalence,
signing requirements, or release approval by itself. The following decisions
remain open and must be resolved before calling a release profile complete:

1. the approved first slice and its supported target/feature matrix;
2. the required cargo-deny and secret-scanning tools and their CI integration;
3. the dependency-license/advisory exception disposition;
4. the trust boundaries and named property/fuzz/adversarial test owners;
5. whether signing is required in addition to GitHub artifact attestations; and
6. the reproducible-build comparison and release approval procedure.

Until those decisions are recorded, local command output is development evidence
only and must not be presented as release CI evidence.

## Local verification commands

Run these with the pinned toolchain and from the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin plaesy
```

The release-only lifecycle check is platform-specific and requires the installer
E2E environment used by CI:

```sh
PLAESY_INSTALL_E2E=1 cargo test --locked -p plaesy --test install_e2e -- --ignored --nocapture
```

Do not replace the matrix or feature/target selection with `--all-features`
unless the approved slice explicitly supports that combination.
