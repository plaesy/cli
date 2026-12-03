# Rust Security and Safe Systems Programming

## Dependencies and supply chain

- Review why each dependency is needed, its maintenance, license, default features, and transitive footprint. Use `cargo audit`/`cargo deny` when available and appropriate; a clean advisory scan is not proof of overall security.
- Preserve lockfiles for applications and binaries; use `--locked` in reproducible CI/install flows where appropriate. A library lockfile does not constrain downstream users. Never commit credentials.
- Update dependencies deliberately, not as incidental cleanup.
- If CI says a locked Cargo command wants to update `Cargo.lock`, compare the affected manifest and lockfile package record. Missing direct-dependency metadata can fail before compilation on every platform. Regenerate only through the project-approved Cargo workflow; never hand-edit generated dependency records or remove `--locked` merely to silence CI. Respect repository/session restrictions and report the exact required change if unauthorized.

## Unsafe code

- Minimize unsafe blocks; prefer safe standard-library APIs and vetted crates.
- Keep unsafe code small and isolated. Add a `// SAFETY:` comment explaining the invariant and why it holds at that exact operation; document contracts for unsafe public APIs.
- Never add `unsafe impl Send/Sync` without proving soundness, including aliasing, synchronization, lifetime, and destruction behavior. Prefer auto traits and safe wrappers over manual implementations.
- For every unsafe block, identify the exact safety preconditions, the invariant establishing them, and how the invariant remains true across mutation, concurrency, panic/unwind, and destruction. Keep the block as narrow as possible; put `// SAFETY:` immediately beside it.
- For each public `unsafe fn`, document caller obligations in a `# Safety` section. State requirements precisely enough that a caller can determine whether a call is valid; do not rely on an implementation comment as the public contract.
- Test unsafe abstractions with focused regression tests, boundary cases, and appropriate tools (Miri where supported); tests do not replace a soundness argument. Check Miri/toolchain compatibility before claiming coverage, and report unsupported targets or operations.

## Untrusted input

- Validate external input at system boundaries, then convert to typed representations (newtypes/enums) so unchecked strings and primitives do not spread.
- Treat deserialized input as untrusted; validate invariants after parsing.
- Preserve authentication/authorization boundaries and avoid leaking secrets in errors, logs, or diagnostics.

## Filesystem paths: threat model and TOCTOU

For paths influenced by untrusted input, consult [filesystem-security.md](filesystem-security.md) before proposing a fix. Canonicalization and `symlink_metadata` checks are not race-safe; a check-then-open/write/rename sequence can be attacked by replacing path components.

- Inspect the existing filesystem abstraction and every affected call site. State the attacker model and exact guarantee; do not claim TOCTOU protection from static checks alone.
- Prefer capability-relative traversal from a trusted root, with no-follow/beneath semantics (for example Linux `openat2` with suitable `RESOLVE_BENEATH`/`RESOLVE_NO_SYMLINKS`, or a vetted cross-platform abstraction such as `cap-std`). Retain directory handles through final open/write/rename/unlink rather than validating and reopening a pathname.
- A pinned leaf directory can prevent redirection after open but does not prove that the leaf was beneath the trusted root when acquired. Document platform/kernel fallbacks.
- Build a deterministic adversarial regression test that swaps a symlink/path component at the seam and asserts external targets remain unchanged. Never use real user data or unrelated external paths as test payloads.

## Atomicity and concurrent updates

Atomic replacement prevents partial-file contents; it does not provide compare-and-swap or prevent lost updates. Enumerate every writer and rollback path before claiming concurrent updates are safe. Test simultaneous updates to distinct fields and verify both survive. State whether advisory locks, network filesystems, or mixed-version processes are outside the guarantee.

Prefer deterministic barriers/channels and explicit assertions over timing-based sleeps. Exercise contention, failure, cleanup, and rollback; avoid global test hooks when isolated synchronization is possible.

## Evidence-driven security audit

1. Choose one concrete surface; search reads/writes, resolvers, and callers. Read relevant definitions and usages before editing. For requested feature additions in a coordinated repository, check current task ownership/status and compare each proposed capability with source before claiming a gap.
2. Trace production reachability. A low-level helper unsafe in isolation is not automatically exploitable if callers always use a safe resolver; distinguish helper contract from reachable paths.
3. Reproduce the unsafe behavior with synthetic fixtures and regression tests; where practical, observe failure before fix and success after. For static configuration scanners, include positive, benign-placeholder/false-positive, malformed-input, and secret-redaction cases; assert serialized findings never contain a synthetic secret value.
4. Fix the narrow shared boundary using existing validated helpers; search all call sites after changing it. For scanner heuristics, bind rules to the correct configuration context (for example, inspect shell commands as hooks only under hook definitions) rather than matching a generic field name anywhere in the document.
5. Verify focused regression, relevant module tests, formatting and diff. For a CLI addition, test the parser/help/dispatch path and exit behavior as well as the library scanner; a unit test of the scan function alone does not establish a usable command.
6. If another compile error appears, identify the exact diagnostic and source revision rather than assuming your change caused it. If diagnostics refer to stale source, inspect process state and current diff, then rerun one focused command; fresh output is authoritative.
7. Report the concrete paths tested and guarantee established. Do not claim exhaustive audit or race safety without evidence; document scanner coverage and heuristic limits explicitly.
