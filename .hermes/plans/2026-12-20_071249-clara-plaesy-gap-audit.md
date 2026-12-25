# Clara–Plaesy Capability Crosswalk Plan

**Goal:** Produce a pinned, evidence-backed audit of Clara and identify concrete, non-duplicative opportunities for Plaesy without implementing features or claiming parity.

**Approach:** Extend the existing incumbent audit in the Plaesy vault, map Clara’s testable capabilities to Plaesy’s existing code, tests, decisions, and backlog, then recommend only verified gaps. Keep Clara source facts, Plaesy status, unknowns, and proposed adoption decisions distinct.

**Relevant stack:** Plaesy Rust workspace; Clara TypeScript/Node.js repository; shared audit files live outside this Git checkout in `/home/ubuntu/_.`

## Goal and scope

Audit Clara at immutable upstream revision `06f8293bada8c3a19249d870629a4e8b6d444e5e` (verified as upstream `main` by `git ls-remote` during planning). Compare behaviors relevant to Plaesy’s task/work-management, agent platform, Relay, memory, CLI, and MCP surfaces.

Deliverables belong in the configured Plaesy audit vault, not this repository: Clara capability ledger, feature inventory with Plaesy status, Plaesy-specific gap analysis, and updates to the vault audit indexes. No code implementation, new backlog tasks, or changes to the subject repository during the audit.

## Current context / assumptions

- Repo instructions set audit root to `/home/ubuntu/_.` project audit data: `projects/plaesy-cli/audits/`, index `projects/plaesy-cli/audits.md`.
- Existing cross-product report `audits/cross-product/work-management-and-os-products.md` already identifies shared work-management/governance work and project-portfolio decisions. Reuse its existing task mapping; do not duplicate tasks.
- Plaesy task state is tracked under `.plaesy/tasks/`; the checked paths did not contain literal task identifiers mentioned in the cross-product report. Implementer must resolve the configured authoritative task root before making any task reference; audit itself must not edit task state.
- Checkout has unrelated uncommitted chat changes and an untracked `docs/platform/hermes-agent-parity-inventory.md`; preserve all of them. The requested audit artifacts are outside this checkout.
- Clara snapshot and public docs currently reviewed through search snippets only. The upstream web extractor failed. Planning has not inspected Clara’s source or tests. Audit must retrieve the exact pinned tree and inspect source/docs/tests read-only; otherwise mark those claims `UNKNOWN` and report bounded documentation-only scope.
- User’s standing project constraints: do not run full workspace tests; do not ask follow-up questions; report assumptions. Audit skill says upstream tests/builds require authorization; use read-only source/test inspection only unless separately authorized.
- Plaesy’s platform decisions for workflow, runtime, identity and deployment remain unresolved per existing project context. This audit cannot approve those decisions.

## Architecture / proposed approach

Treat Clara as a source of candidate behaviors, not as a target architecture. Record each behavior once with immutable source/test citations and an evidence level; crosswalk it to Plaesy modules and tests, using `sebagian` only when matching behavior and test coverage are actually established. Recommend reuse or follow-up only where there is a verified gap and an existing approved decision/work item; defer undecided product direction.

## Step-by-step tasks

### 1. Resolve authoritative audit paths and existing records

- Read `/home/ubuntu/_.agents/AGENTS.md` and `/home/ubuntu/_.agents/skills/using-plaesy/SKILL.md` if present; if absent, use repo instructions and report unavailable reference.
- Inspect `/home/ubuntu/_.` for the project-specific `AGENTS.md`, relevant `.plaesy/context.md`, audit index, product ledger/inventory conventions, and current Plaesy task/decision roots. Do not modify these yet.
- Read `/home/ubuntu/cli/audits/cross-product/work-management-and-os-products.md`, `audits/cross-product/agent-runtime-workspace-recovery-index.md`, relevant Plaesy gap files, and referenced task definitions from the authoritative vault.
- Confirm no Clara product folder or existing IDs already exist; search the vault before choosing a short product prefix.
- **Acceptance:** exact writable audit root, current indexes, existing ID namespace, relevant tasks/decisions, and any conflicts recorded in the audit notes. If the vault is inaccessible, stop before writing anything and report the blocker.

### 2. Pin upstream Clara evidence

- Retrieve exact commit tree for `sherwinvishesh/clara@06f8293bada8c3a19249d870629a4e8b6d444e5e` using a read-only GitHub API/raw fetch or local temporary bare clone outside the Plaesy worktree. Do not checkout over or modify user work.
- Read at least pinned `README.md`, `docs/STATUS.md`, `docs/FORMAT.md`, `docs/MCP.md`, `docs/SECURITY-MODEL.md`, `docs/CLI.md`, `docs/REST.md`, `docs/CONCEPTS.md`, `docs/DECISIONS.md`, plus relevant architecture/evidence pages.
- Follow docs to source and tests for representative behaviors: file format/migrations; task lifecycle/approval; agent identity and MCP authorization; trust and command execution; worktree creation/revalidation; context fencing; run limits/cancellation; review/landing; memory graph; operation adapters/conformance.
- Cite immutable URLs in the form `https://github.com/sherwinvishesh/clara/blob/06f8293bada8c3a19249d870629a4e8b6d444e5e/<path>#Lx-Ly`. Use source-reviewed/test-read labels only after reading actual files/assertions. Do not run upstream tests.
- **Acceptance:** every source-backed claim has pinned path/line evidence; behavior claimed tested cites the specific assertion location and is labeled `test-read`, never `test-executed`.

### 3. Define behavior-level inventory

- Use one row per independently testable behavior. Candidate domains: board/file format and migrations; task lifecycle/dependencies; claim and identity; agent context; worktree isolation; trusted commands and permission gate; limits/cancellation/recovery; human review and exact-commit landing; MCP tools/resources/prompts; CLI/web/API consistency; memory/wiki graph; activity/insights; hosted mode; privacy/supply chain.
- Include only behaviors demonstrated at pinned revision. Mark uninspected, contradicted, or ambiguous claims `UNKNOWN`; list documented limits and not-built features separately.
- Distinguish Clara’s local CLI/MCP design from hosted service behavior. Distinguish documentation statements from source and test assertions.
- **Acceptance:** inventory has unique stable IDs, immutable source permalink per row, evidence state, scope boundary, and no product-level parity conclusion inferred from feature names.

### 4. Crosswalk each behavior to Plaesy

- Inspect relevant Plaesy implementation, tests, decisions, and docs under `crates/plaesy/support/tasks/`, `crates/plaesy/adapter/relay/`, `crates/plaesy/interface/cli/`, agent-platform crates, and relevant `docs/platform/` / `.plaesy/` records. Verify exact paths before citing.
- Trace runtime entrypoints and enforcement for claimed behavior; a type/module declaration or design-only spec is not shipped behavior. Record test names and assertion evidence for `sebagian` or `ada`.
- Use `ada` only for full behavior with evidence; `sebagian` only for verified partial implementation with module and test named; otherwise `belum` or `UNKNOWN` according to whether source/tests were sufficiently inspected.
- Respect existing audit finding/task taxonomy and map gaps to existing tasks or unresolved decisions. Do not create tasks and do not edit the local repo.
- **Acceptance:** every status is traceable to source and test evidence; unknown platform repos or runtime surfaces stay `UNKNOWN` rather than inferred absent.

### 5. Write audit artifacts in the vault

- Create/update Clara ledger at `/home/ubuntu/_. /projects/plaesy-cli/audits/clara/README.md` (remove the space in the literal path; actual intended path: `/home/ubuntu/_. /` is not valid). **Path resolution must be done first:** expected root is `/home/ubuntu/_/projects/plaesy-cli/audits/`; use the configured root discovered in Task 1, not the illustrative typo.
- Create `clara/features/README.md` with the project’s required columns and `Status in plaesy`; include evidence notes for every `sebagian` or `ada` row.
- Add or update a Plaesy gap-analysis file under `plaesy/gaps/` following `audits/.agents/skills/audits/references/gaps.md`; use stable IDs and required severity/evidence fields. Separate actionable gaps from undecided or unknown areas.
- Update audit root index and `/home/ubuntu/_. /projects/plaesy-cli/audits.md` only after confirming canonical paths; preserve unrelated records and language conventions.
- **Acceptance:** audit files identify full pinned SHA, inspection boundaries, methods, findings, unknowns, existing-task disposition, and links that resolve within audit root. No implementation task is created.

### 6. Validate and hand off

- Run the audit’s documented Markdown lint against changed vault files only: `plaesy validate markdown <changed-paths> --no-baseline` using the installed/source binary and syntax confirmed from `plaesy validate markdown --help`. If vault-specific validator is not available, report exact limitation; do not substitute a guessed command.
- Run read-only link checks on changed audit scope if documented validator supports it; record cross-scope/pre-existing broken links separately.
- Check IDs/counts/index consistency and verify paths/links by read-back. Review `git status --short` in `/home/ubuntu/cli` to confirm audit work did not alter protected repository files.
- **Acceptance:** lint result and scope stated exactly; all `UNKNOWN`s retained; no upstream execution, local implementation, task mutation, or accidental changes to dirty checkout.

## Tests / validation

This is an audit/documentation task, not a code change. Do not run code tests or upstream builds. Read Clara test assertions and Plaesy tests only to classify evidence. Run the documented Markdown and link validators only after writing the audit artifacts. Do not report test execution based on source inspection.

## Risks, tradeoffs, and open questions

- **Vault root ambiguity:** runtime memory refers to `/home/ubuntu/_`; project instructions also point there, but a prior read of `/home/ubuntu/_.agents/AGENTS.md` failed. Resolve authoritative root/config before writes; never create a parallel audit tree in this checkout.
- **Dirty checkout:** extensive unrelated chat changes are protected. Do not format, stash, reset, or commit them.
- **Upstream drift:** pin all evidence to the SHA above; current `main` can move independently.
- **Security overclaim risk:** Clara’s threat model and tests have explicit limits; report those limits and inspect the security boundary in code rather than repeat README promises.
- **Test evidence:** tests cited by documentation are not equivalent to reading assertion source, and reading assertions is not a test run. Preserve those distinctions.
- **Product direction:** do not copy Clara’s Markdown board, hosted service, web UI, or workflow wholesale. Owner decisions and existing Plaesy platform roadmap control any implementation.
- **Execution authorization:** no implementation or upstream test execution included. Any later code work needs a separate scoped request and should reuse existing Plaesy work items.
