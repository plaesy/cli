# Hermes Agent: gap analysis

- **Upstream revision:** `40d1e95f37e409f9f618f32c170661c66b86a4f4`.
- **Ledger:** [README](../../hermes-agent/README.md), no leaf table.
- **Rows:** 608. belum 578, sebagian 30. No `ada`.
- **Disposition:** most categories are in domain (slash-command, tool, skill, CLI, automation, security, configuration, integration, memory, agent, plugin, model, gateway, session). UI and messaging platforms are out of domain or partial.

## Verified sebagian

All evidence below comes from the section "Bukti status plaesy (baris `sebagian`)" in the [inventory](../../hermes-agent/features/README.md).

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| HRM-041 | The `memory` tool stores memory | `adapter/memory/src/mcp/mod.rs`, `mcp_test.rs` | New notes only; no MEMORY.md or USER.md in the prompt |
| HRM-100 | `/resume` for named sessions | `interface/cli/src/cli/chat.rs`, `chat_history.rs`, `chat_history_test.rs` | No name from the user; no interactive picker (HRM-101 belum) |
| HRM-192 | `hermes -z` one non-interactive prompt | `interface/cli/src/cli/delegate.rs` | No tools and no session |
| HRM-196, HRM-320 | Fallback providers | `support/loop/src/delegate/providers.rs:50` (`fallback_models`), `providers_test.rs` | The chain is chosen through configuration; there is no `hermes fallback` command |
| HRM-218, HRM-428, HRM-429 | Task board | `support/tasks/src/tasks/mod.rs`, `claim_test.rs`, `contracts_test.rs`, `check_test.rs`; `interface/cli/src/cli/tasks.rs` | Folder-based; no dispatcher, worker, or dependency that blocks a task |
| HRM-241, HRM-399 | ACP stdio | `interface/acp/src/lib.rs`, `acp_test.rs`; `interface/cli/src/cli/acp.rs` | `mcpServers` is only validated for type (HRM-400 belum) |
| HRM-243, HRM-395 | MCP server | `interface/mcp/src/lib.rs`, `mcp_test.rs` | Four document tools, not conversation tools |
| HRM-260, HRM-261, HRM-477, HRM-478, HRM-601 | Install, update, uninstall | `support/common/src/installer.rs`, `installer_test.rs`, `installer/path_cleanup.rs`, `plaesy/tests/install_e2e.rs` | No update from a release |
| HRM-267 | Scan memory for credentials | `adapter/memory/src/hygiene/secrets.rs`, `hygiene_test.rs` | Credential patterns only; no injection or exfiltration patterns |
| HRM-325, HRM-326, HRM-327, HRM-473 | OpenAI-compatible, Anthropic, and Ollama adapters | `adapter/model-openai-tools/src/lib.rs`, `openai_test.rs`; `adapter/model-anthropic-tools/src/anthropic_test.rs`; `adapter/model-ollama/src/ollama_test.rs` | llama.cpp and LM Studio have no adapter |
| HRM-364 | Loop stops on a condition or limit | `support/loop/src/loop_run/completion_test.rs`, `driver_test.rs`, `stophook_test.rs`; `interface/cli/src/cli/loop_cmd.rs` | No interval mode and no LLM judge (HRM-096 belum) |
| HRM-378 | Plugin opt-in through grants | `plugin/sdk/src/lib.rs:4,97`, `sdk_test.rs` | Analogous to an allowlist, not a complete plugin system |
| HRM-417 | Image generation | `support/common/src/imagegen.rs`, `imagegen_test.rs`; `interface/cli/src/cli/images.rs` | One backend (gpt-image-1) |
| HRM-422 | Web search | `support/analysis/src/reach/adapters/social.rs`, `social_test.rs`; `interface/cli/src/cli/reach.rs` | One backend (Exa); not an agent tool |
| HRM-453 | Approval of dangerous commands | `domain/workflow/src/policy/approvals.rs`, `approvals_test.rs` | Manual, smart, and off modes do not exist (HRM-452 belum) |
| HRM-463 | Saved sessions | `interface/cli/src/cli/chat_history.rs` | JSON Lines in `.plaesy/chats/`, not SQLite FTS5 |
| HRM-588, HRM-589 | Agent loop with tool calls | `support/loop/src/delegate/providers.rs`, the tool-calling path | Same path as the OpenAI-compatible adapter |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| slash-command | 113 | in domain, partial | `interface/cli/src/cli/chat.rs` (`/resume`, `/find`, `/subagent`); other commands not checked one by one |
| tool | 96 | in domain, partial | `interface/cli/src/cli/chat_tools.rs` (including `web_search` at `:475`, and image generation that is refused when off) |
| skill | 67 | in domain, partial | `interface/cli/src/cli/skills.rs`: copies skills between providers |
| CLI | 67 | in domain | No `kanban` or `fallback` commands (see HRM-218 and HRM-196 above); other commands not checked one by one |
| platform | 34 | in domain, partial | `interface/cli/src/cli/gateway.rs` (local listener for one agent); not a messaging platform |
| automation | 26 | in domain, partial | `interface/cli/src/cli/automation.rs`, `support/loop` |
| security | 23 | in domain, partial | `domain/workflow/src/policy` (called from the CLI `approvals`), `domain/identity/src/secrets`, `triage.rs` |
| configuration | 22 | in domain | |
| integration | 22 | in domain, partial | MCP, ACP, gateway |
| memory | 21 | in domain, partial | `adapter/memory`; Hermes memory lives in MEMORY.md, Plaesy's in a Markdown vault |
| agent | 20 | in domain | |
| plugin | 18 | in domain, partial | `support/plugins`, `plugin/sdk` (capability grants) |
| model | 18 | in domain, partial | Three adapters; `support/loop/src/delegate/providers.rs` |
| gateway | 17 | in domain, partial | `interface/cli/src/cli/gateway.rs` |
| UI | 9 | out of domain | |
| session | 5 | in domain, partial | `chat_history.rs` |
| developer | 1 | in domain | |

## Discrepancies

- **HRM-196, HRM-320, HRM-378:** considered being lowered to `belum` because searches for the words "fallback" and "allowlist" found nothing. That was a mistake: the code uses the words "chain" and "grant". They stay `sebagian`.
- **"Not wired" note:** AGENTS.md says `policy` is not wired. `approvals.rs` is wired through the CLI, so HRM-453 differs from that note.
