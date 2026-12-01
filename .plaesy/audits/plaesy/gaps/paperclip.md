# Paperclip: gap analysis

- **Upstream revision:** `7685b7a4fc00fb5469c4e1fb38b1d8ba534322af`.
- **Ledger:** [README](../../paperclip/README.md).
- **Rows:** 250 unique (235 belum, 15 sebagian). The index records 265 because 15 evidence rows duplicate inventory IDs.
- **Disposition:** tasks, MCP, approvals, CLI, agents, routines, execution, cost, secrets, and inbox are in domain. Document categories (specifications, plans, roadmap claims) are not measurable features.

## Verified sebagian

Evidence from the evidence table (4 columns: ID, path, test, note). This table has no status column, so the `sebagian` status is taken from the inventory.

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| PPC-026 | Run history and usage | `adapter/runstore/src/file.rs`, `adapter/runtime/src/runtime/usage.rs` | Adapter logs and session state are not covered |
| PPC-029 | Atomic checkout | `support/tasks/src/tasks/claim.rs` (`concurrent_workers_claim_a_task_only_once`) | No execution lock per run. This test is flaky according to `.plaesy/context.md` (root cause not yet found) |
| PPC-034 | Runs in a container | `adapter/runtime/src/runtime/container.rs` | No cloud sandbox provider |
| PPC-037 | Native runner | `adapter/runtime/src/runtime/native.rs` | Plaesy's runner, not Paperclip's |
| PPC-041 | Sub-tasks | `support/tasks/src/tasks/issue.rs`, `issue_test.rs:344` | Parent through metadata; no link card in the feed |
| PPC-044 | Blockers between tasks | `issue_test.rs:344` (`detects_missing_references_and_cycles`) | Blocker and blocked-status semantics do not match yet |
| PPC-047 | Labels | `issue_test.rs:330` | No exclusive label groups |
| PPC-048 | Task status | `support/tasks/src/tasks/movement.rs`, `claim_test.rs:42` | Folders todo, doing, done; other Paperclip statuses do not exist |
| PPC-053 | Priority | `tasks_test.rs:282`, `tasks_test.rs:617` | Plaesy's priority order, not Paperclip's scale |
| PPC-082 | Secret redaction in logs | `domain/identity/src/secrets/mod.rs`, `secrets_test.rs:4` (`approval_secret_redacts_values_from_logs`) | No Slack progress |
| PPC-126 | Cost per call | `adapter/runtime/src/runtime/usage.rs`, `usage_test.rs`; daily budget per provider at `support/loop/src/delegate/usage.rs:210,228` | No budget per company or agent |
| PPC-161 | Redaction of secret values in runs | `secrets_test.rs:4` | Same as PPC-082 |
| PPC-162 | Audit export without secret values | `domain/identity/src/authz/export.rs`, `export_test.rs:6` | No `secret_access_events` table |
| PPC-180 | Install, update, uninstall from the CLI | `support/common/src/installer/path_cleanup_test.rs`; `interface/cli/src/cli/mod.rs` | |
| PPC-184 | Issue commands from the CLI | `interface/cli/src/cli/tasks.rs`, `tasks_create_test.rs:36` | Comments, attachments, and cancelling interactions do not exist yet |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| Tasks | 21 | in domain, partial | See the verified rows above |
| MCP gateway and connections | 17 | in domain, partial | `interface/mcp`, `interface/cli/src/cli/mcp.rs` |
| Approvals and governance | 16 | in domain, partial | `policy/approvals.rs` (wired), `authz` (library) |
| CLI | 14 | in domain, partial | |
| Chat | 13 | in domain, partial | `plaesy chat` |
| Skill | 12 | in domain, partial | `interface/cli/src/cli/skills.rs` |
| Agent | 12 | in domain | |
| Connectors (behaviour documents) | 11 | | Documents, assessed by content |
| Model targets (TASKS.md) | 9 | | Paperclip internal document |
| Specifications (v1 document) | 8 | | Document |
| Documents and files | 8 | in domain, partial | |
| Access and privacy | 8 | in domain | `authz` (library) |
| Organisation | 7 | in domain | `domain/identity/src/tenancy` (wired to `server.rs`) |
| Deployment and auth | 7 | | |
| Plans (claimed as implemented) | 6 | | Document claim; not verified |
| Routines | 5 | in domain, partial | `automation.rs` |
| Plans (not yet released) | 5 | | Plan |
| Cases (experimental) | 5 | | |
| Inbox | 5 | in domain, partial | `adapter/relay` |
| Execution | 5 | in domain, partial | `adapter/runstore`, `adapter/runtime` |
| Cost | 5 | in domain, partial | `runtime/usage.rs` |
| Workspace and runtime | 4 | in domain, partial | `runtime/container.rs`, `native.rs` |
| Telemetry and observability | 4 | in domain, partial | `telemetry.rs` |
| Secrets | 4 | in domain, partial | `domain/identity/src/secrets` |
| Portability | 4 | in domain, partial | `export` |
| Search | 4 | in domain, partial | `adapter/memory/src/search` |
| Announcements | 3 | out of domain | |
| Notifications | 3 | in domain, partial | `notify.rs` |
| Plugins and extensions | 2 | in domain, partial | `plugin/sdk` |
| Activity | 2 | in domain | |
| Access and auth | 2 | in domain | |
| Roadmap claims | 2 | | Document claim |
| Identity and access | 1 | in domain | |
| Experimental | 1 | | |

## Discrepancies

- **Row count:** the index says 265, but the unique inventory has 250. The other 15 are duplicates in the evidence table.
- **Document categories:** specifications, plans, roadmap claims, and model targets are document claims. They are not counted as feature gaps until there is testable behaviour.
