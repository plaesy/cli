# CLI and external-adapter validation

Use this checklist when a Rust CLI adds a repeated option or an external provider adapter.

1. Read the argument struct and trace parsing through command dispatch. Search existing parser tests and call sites before changing the argument shape.
2. Add parser tests for the actual user-facing repetition syntax. Clap's `required` and `Append` behavior can still require multiple values within one occurrence; when each occurrence should accept one value, set `num_args = 1` and enforce a minimum collection length at the command boundary.
3. Test both valid and invalid paths: repeated choices parse, insufficient choices return a clear command error, and provider output selecting an unsupplied value is rejected.
4. Establish the provider's wire contract from authoritative documentation or a live compatible endpoint before implementing request/response parsing. Unit tests against the assumed JSON shape alone do not validate protocol compatibility.
5. Keep verification serial and rooted at the crate: run `cargo fmt --check`, focused library tests, `cargo build --locked --bin <name>`, and `git diff --check`; wait for each final exit status. Run CLI `--help` after a successful build to verify the exposed interface.
6. Report code-level checks separately from live endpoint validation. Do not describe the adapter as end-to-end verified until a real request succeeds.
7. If a patch reports that the source changed externally, reload and reconcile the current file before another edit. In nested test modules, explicitly import or fully qualify parent-module types.
