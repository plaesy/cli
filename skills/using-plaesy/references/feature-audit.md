# Source-backed CLI and interface feature audits

Use this workflow when extending a Plaesy feature/CLI audit. The goal is a precise evidence map, not a claim that features are comprehensively tested.

## Procedure

1. **Pin the source.** In the target checkout, record `git status --short --branch`, `git rev-parse HEAD`, and `git branch --show-current`. Fetch the intended upstream branch and compare its full SHA to the required baseline before editing. Read `CLAUDE.md` and the existing audit first; retain the audit's stated scope and any read-only restriction.
2. **Build the source inventory.** Read the top-level Clap enum and dispatch, then trace each relevant subcommand enum, aliases, arguments/options, handler, and nested dispatch. Search usages and tests rather than inferring dispatch from parser declarations. Check the executable's `--help` when the audit requires a claim about the rendered command surface; distinguish the executable's build/revision from checkout source.
3. **Map assertions, not filenames.** Inspect test bodies and record test names alongside the behavior actually asserted: parser/help, dispatch, handler, schema, error/permission, persistence, or transport. A test file's existence is not behavior evidence, and a passing broad filter is not evidence for every similarly named leaf. For grouped tests, state which branches are grouped and which are not independently asserted.
4. **Reconcile documentation with implementation.** For MCP, compare the complete registered tool list and dispatch schemas/handlers with documentation inventories and client configuration examples. Distinguish source registration from a client-specific allowlist or proof of runtime availability. Check whether prose claims (for example, read-only/no-replacement behavior) conflict with mutation handlers and their preconditions.
5. **Run only focused, not-yet-executed tests.** Use the repository's scoped package/test filters with `--locked`; preserve earlier recorded results as earlier evidence rather than silently replacing them. Record exact commands and pass/fail counts. Avoid workspace-wide gates when repository guidance forbids them.
6. **Investigate failures without broadening scope.** Inspect the failing line and fixture/path construction, resolve paths relative to their actual base, and rerun the smallest relevant test group. Do not change implementation or tests in a documentation-only audit. If a prior failure is not reproducible, say so and preserve the original result; do not invent its cause.
7. **Classify transport evidence accurately.** In-process router `oneshot` tests prove handler routing, not a live listener. Pure route or SSE-frame helpers do not prove a live streamed connection. A loopback socket round trip proves that tested local path only, not external access or deployment. Keep runtime verification claims bounded to what was exercised.
8. **Edit only the requested audit artifact.** Record completed evidence, exact test commands/results, unresolved gaps, and checkout SHA. Keep findings from unmerged branches out unless expressly in scope.
9. **Validate and close.** Run the repo-required Markdown validator and `git diff --check`; inspect the final diff, re-check `HEAD` and `git status`, and state exact changed files, executed tests, unresolved gaps, and SHA. Do not commit or publish unless explicitly authorized.

## Evidence wording

Use distinct labels or explicit wording for: source/parser declaration; dispatch/handler located; named test assertion inspected; test executed in this pass; prior recorded test result; documentation found; and runtime behavior exercised. Do not collapse these into a single “supported” or “covered” claim.

## Common pitfalls

- **Resolve fixture paths from the test's actual base directory before diagnosing `NotFound` — `CARGO_MANIFEST_DIR` is crate-relative, so the same relative path can exist or fail depending on the number of parent segments.**
- **Preserve a prior failure when a rerun passes — different test environments can explain the discrepancy, while the original execution context may be unavailable.**
- **Inspect the test body before crediting a leaf — substring filters may select unrelated tests or grouped assertions may cover only a subset of operations.**
- **Treat documentation inventories as claims to compare, not as authoritative access controls — tool registration and per-client filtering are separate mechanisms.**
- **Do not infer end-to-end behavior from route helpers or in-process tests — their execution bypasses sockets, deployment configuration, and sometimes streaming.**
- **Keep parser completeness separate from test completeness — enumerate command leaves/options from source/help, then independently map each to dispatch and named assertions; count enum variants and match arms with patterns that handle both tuple and unit variants, and compare rendered help only against a binary whose revision is verified.**
- **Validate every numerical inventory claim against the complete source region and a second check — regexes can miss an item outside the assumed block or confuse source variants with rendered/help entries, so report mismatches as unresolved rather than explain them speculatively.**
