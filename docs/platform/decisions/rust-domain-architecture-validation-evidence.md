# Focused Validation Evidence

Date: 2026-12-10

## Markdown

Command:

```text
plaesy validate markdown C:/Users/User/_/projects/plaesy-cli/tasks/backlog/high_chore-define-rust-domain-architecture-and-approved-deployment-boundaries/adr-rust-domain-architecture-and-deployment-approval-boundary.md C:/Users/User/_/projects/plaesy-cli/tasks/backlog/high_chore-define-rust-domain-architecture-and-approved-deployment-boundaries/rust-domain-architecture-and-deployment-boundaries.md --no-baseline
```

Result: PASS. The repository Markdown configuration scanned 2 files; 0 files had violations.

## Architecture test

Command:

```text
cargo test -p plaesy --locked --test architecture_test
```

Result: PASS. Three tests passed, zero failed:

- `root_manifest_is_a_virtual_workspace`
- `domain_crates_do_not_depend_on_io_crates`
- `workspace_members_use_plaesy_prefix_and_live_under_crates_plaesy`

The test build emitted an existing MSVC warning from `esaxx-rs` about ignoring `-std=c++11`; it did not fail the command.

## Acceptance boundary

These checks validate documentation syntax and the repository's executable architecture guard. They do not establish owner approval, production deployment acceptance, or target-environment behavior. Those remain `UNKNOWN` and are listed as blockers in the ADR and boundary document.
