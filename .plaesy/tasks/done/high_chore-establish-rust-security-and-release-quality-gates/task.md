---
spec: plaesy-agent-platform
topic: plaesy-agent-platform
title: Establish Rust security and release quality gates
phase: verify
status: done
---

# Establish Rust security and release quality gates

## Goal

Define and enforce the Rust toolchain, CI, dependency, security, and release checks needed for the approved replacement slice.

## Scope

- Pin the Rust toolchain and lockfile/`--locked` policy.
- Define format, Clippy, focused-test, dependency, advisory, license, secret-scanning, and artifact-provenance gates.
- Keep deployment target, supported matrix, and NFR decisions explicit.

## Dependencies

- Owner decisions and approved first-slice spec.
- Rust workspace and CI environment selected by the project.

## Acceptance criteria

- [ ] Toolchain and required components are pinned and CI proves the versions used.
- [ ] CI uses the committed lockfile and `--locked`.
- [ ] CI runs formatting, Clippy with warnings denied, focused tests, and approved target checks.
- [ ] Dependency, license, advisory, and secret-scanning policies have evidence and dispositions.
- [ ] Unsafe code has reviewed exceptions; trust boundaries have focused adversarial/property tests.
- [ ] Release provenance and residual risks match the approved release profile.

## Current implementation evidence

- `rust-toolchain.toml`, `Cargo.lock`, `deny.toml`, formatting, Clippy, and package tests exist and pass locally.
- Production CI, approved target matrix, release provenance, and owner-approved exceptions remain open.
