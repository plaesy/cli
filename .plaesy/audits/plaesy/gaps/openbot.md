# OpenBot: gap analysis

- **Upstream revision:** `0f1737857e878a8f46c5a5bce2fdd1e80f5eefe5`.
- **Ledger:** none. The analysis comes only from the [inventory](../../openbot/features/README.md).
- **Rows:** 270. belum 260, sebagian 10. No `ada`.
- **Disposition:** providers, routines, skills, server, local automation, webhooks, queues, workflows, agents, memory, and security are in domain. Browser, mobile, computer use, remote desktop, display, billing, and localisation are out of domain.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| OBT-036 | FIFO queue per agent | `adapter/relay/src/relay.rs` | |
| OBT-037 | Queued messages survive restart | `adapter/relay/src/relay.rs` (SQLite) | |
| OBT-039 | Agent-to-agent messages from the inbox | `adapter/relay/src/relay.rs` (`send`, `inbox`) | |
| OBT-040 | `--id` idempotency key | `adapter/relay/src/relay.rs:93-94,220` (`IdempotencyConflict`) | A key reused with different content is rejected |
| OBT-044 | Cancelling a queued message or run | `domain/workflow/src/task_run/mod.rs` | |
| OBT-045 | Run status from queue status | (not mapped to a path here; see the inventory note) | |
| OBT-095 | Custom OpenAI-compatible endpoint with an API key | `adapter/model-openai-tools/src/openai_test.rs` | |
| OBT-097 | Ollama with tool calls and a turn limit | `adapter/model-ollama/src/ollama_test.rs` | |
| OBT-104 | Store memory with the `remember` tool | `adapter/memory/src/mcp/mcp_test.rs` | Tool name differs (`memory_remember`) |
| OBT-105 | Search memory with the `search_memories` tool | `adapter/memory/src/mcp/mcp_test.rs` | Tool name differs (`memory_search`) |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| Provider | 35 | in domain, partial | Three adapters; provider chain (`providers.rs:50`) |
| Routines | 16 | in domain, partial | `automation.rs`, `support/loop` |
| Skill | 13 | in domain, partial | `skills.rs` |
| Server | 13 | in domain, partial | `interface/cli/src/cli/server.rs`, `remote.rs` |
| Local automation | 13 | in domain, partial | `automation.rs` |
| Webhook | 12 | in domain, partial | Test `chat_webhook_test.rs` in `support/common` (needs reading) |
| Release | 12 | in domain, partial | `update.rs`, `installer.rs` |
| Chat | 12 | in domain, partial | `plaesy chat` |
| Browser | 12 | out of domain | |
| Messaging | 11 | in domain, partial | `relay`, `notify.rs` |
| Workflow | 11 | in domain, partial | `domain/workflow` |
| Agent | 10 | in domain | |
| Mobile | 9 | out of domain | |
| Attachments | 9 | | |
| Queue | 9 | in domain, partial | `adapter/relay` |
| Installation | 8 | in domain, partial | `installer.rs` |
| Computer Use | 8 | out of domain | |
| Account | 7 | in domain | `domain/identity` (library); `tenancy` wired |
| Display | 6 | out of domain | |
| Billing | 5 | out of domain | |
| Memory | 5 | in domain, partial | `adapter/memory` |
| Status | 4 | in domain | |
| Remote desktop | 4 | out of domain | |
| Security | 4 | in domain, partial | `policy`, `secrets` |
| Channel | 4 | in domain, partial | |
| Telemetry | 3 | in domain, partial | `telemetry.rs` |
| Notifications | 2 | in domain, partial | `notify.rs` |
| Access and team | 2 | in domain | `authz` (library, no caller) |
| Localisation | 1 | out of domain | |

## Discrepancies

- **No ledger:** the upstream architecture claims cannot be checked. A ledger is needed before the gaps can be examined in depth.
- **OBT-104 and OBT-105:** the evidence exists, but the tool names differ. The status stays `sebagian`, with a note that the tool contract is not the same.
