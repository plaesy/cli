# Rust Repository Hooks

Use the repository's existing hooks as part of its quality workflow; do not install or rewrite hooks unless requested.

## Inspect before running

- Check the repository's documented hook setup and configuration (for example `.pre-commit-config.yaml`, `lefthook.yml`, `.husky/`, or Git hook scripts).
- Identify which hooks run on the changed files and whether they invoke formatting, linting, tests, generated-code checks, or secret scanning.
- Use the project-pinned Rust toolchain and the same edition/configuration as CI. Diagnose a hook failure from its actual output; do not bypass it reflexively.

## Before commit

- Run the repository's documented hook runner or the specific affected checks. Typical Rust checks may include `cargo fmt --all -- --check`, focused tests, and Clippy, but choose only what the project actually configures and the change warrants.
- Review generated or reformatted files and the complete diff; hooks may modify files. Do not stage unrelated changes.
- If a hook cannot run because a dependency/tool is missing or the environment is restricted, report that limitation and run permitted equivalent checks where possible.

## Safety and scope

- Never disable, skip, or alter a failing security/quality hook merely to make a commit pass without authorization and a verified reason.
- Do not assume a Git hook ran: some hook frameworks require explicit installation or can be bypassed. Report the command actually executed and its result.
