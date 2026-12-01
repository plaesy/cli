# Rust Repository Workflow and Review

## Establish the actual state

- Read the nearest `AGENTS.md`, project notes, toolchain files, Cargo manifests, CI and repository scripts before choosing commands or conventions.
- Identify application/library/proc macro/FFI/embedded/no-std/workspace context; note edition, MSRV, dependency policy, feature matrix, supported platforms, and any Cargo/session restrictions.
- Reproduce a reported failure using the relevant revision and environment before assigning a cause. Obtain the actual failing-step output, not only a job's cleanup tail.
- Keep scope precise. A branch/PR no-touch restriction does not prohibit unrelated authorized work, but never alter the restricted surface or assert remote state without evidence.

## Architecture changes

- Trace existing crate ownership, dependency direction, callers and tests before relocating behavior. For UI-facing network features, establish the base-URL/configuration and availability contract before claiming the feature is wired end to end; keep the first adapter slice independently testable and explicitly report when it is not yet connected to UI state.
- Place reusable domain/application behavior in a shared non-interface layer. Keep CLI/MCP adapters focused on input/protocol translation and dependency wiring.
- After refactoring, search all call sites and verify each adapter reaches the same shared behavior, with focused tests and a compile check before broader verification.
- Avoid speculative partial fixes. If the cause is unconfirmed or a complete design cannot be tested, revert only your own incomplete edits and report the verified blocker.

## CI diagnosis

- Identify exact source SHA, job, target, features and platform. Compare failing diagnostics with current source; cfg-gated branches may not compile on the host.
- When normal CI tooling omits logs while a matrix job is running, use repository-approved job-log access (for GitHub Actions, an individual job logs endpoint via `gh api`) and isolate the earliest source diagnostic.
- For formatting failures, inspect formatter diff and verify the changed file and edition before editing/pushing. A single-file pass does not establish workspace formatting.
- If output seems stale, check process state and current diff, then rerun one focused command. Use fresh output over superseded diagnostics.

## Review and closure

- Review the complete diff for scope, accidental generated changes, secrets, API compatibility, feature/platform effects, and tests.
- Do not commit, push, or change unrelated dirty files unless requested/authorized.
- Report outcome first, then changed behavior, exact checks and their results. State skipped targets, timeouts, tool unavailability, and real blockers clearly; do not make generic unverified claims.
- Continue useful independent work while waiting for tests or external actions, but do not duplicate conflicting work or bypass approvals. After pushing, verify the PR head SHA matches the pushed commit, then monitor every required matrix job to a terminal state; a green platform or test step is not a green workflow. If jobs are legitimately slow, report exact pending and completed jobs, then return control rather than sending repetitive progress updates or claiming overall success.
