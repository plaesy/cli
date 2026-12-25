# Hermes Agent Capability Matrix

**Hermes baseline:** upstream `NousResearch/hermes-agent` commit [`383114b6842b3ceec7f0c4f8f715cc561e0157a1`](https://github.com/NousResearch/hermes-agent/tree/383114b6842b3ceec7f0c4f8f715cc561e0157a1), resolved from `refs/heads/main` on 24 December 2026. The source checkout was not available locally in this session; this matrix is a planning index, not a fresh source/test parity audit.
**Plaesy baseline:** repository commit `cf4ff51ba06c14c718e320cee2e7da59ff984d4c` (`main`), plus the listed local capability-slice changes. The skill-bundle slice has focused unit coverage; full crate test results and other limitations are recorded in the current work report.
**Status vocabulary:** `partial` means a related Plaesy path exists but parity is not established; `missing` means no traced equivalent; `unknown` means source/runtime evidence is insufficient.

This is an implementation backlog, not a claim of feature parity.

| Capability track | Hermes reference paths | Plaesy paths | Status | Highest-value gap |
|---|---|---|---|---|
| Agent loop and provider routing | `agent/conversation_loop.py`, `agent/turn_tool_round.py`, `agent/provider_registry.py`, `plugins/model-providers/` | `support/loop/src/delegate/`, `interface/cli/src/cli/agent_loop.rs`, `adapter/model-openai-tools/`, `adapter/model-anthropic-tools/` | Partial | Broader provider catalog, credential pools, outage budgets, auxiliary providers, and fallback matrix. |
| Web UI | `web/src/App.tsx`, `web/src/components/`, `web/src/lib/gatewayClient.ts`, `apps/desktop/` | `interface/client/src/platform/web/`, `platform/web_chat.rs`, `platform/web_admin.rs`, `interface/http/src/ws.rs`, `web_visual_test.rs` | Partial | Gateway/session viewer, PTY attachment, profile/auth flows, schedules, plugin management, and desktop breadth. |
| Terminal, files, tools, permissions | `terminal_backends/`, `agent/tool_executor.py`, `agent/tool_guardrails.py`, `approval/`, `acp_adapter/permissions.py` | `interface/cli/src/cli/agent_tools.rs`, `agent_loop.rs`, `domain/workflow/src/policy/approvals.rs`, `interface/http/src/ws.rs` | Partial | Broader tool catalog, PTY lifecycle, tool batching, redaction, guardrails, and durable per-session tool state. |
| Memory, context, skills | `agent/memory_manager.py`, `agent/context_engine/`, `agent/context_compressor.py`, `agent/skill_commands.py`, `plugins/memory/` | `adapter/memory/`, `interface/cli/src/cli/memory.rs`, `skills.rs`, `skill_bundles.rs`, `interface/client/src/features/skills/` | Partial | Automatic context injection, context pinning/compaction lifecycle, broader skill trust scanning/registries, and provider-independent context management. |
| Delegation and subagents | `agent/subagents/`, `agent/subagent_lifecycle.py`, `agent/delegation_context.py` | `support/loop/src/delegate/`, `interface/cli/src/cli/chat_subagent.rs`, `delegate.rs`, `.plaesy/subagents/runs.jsonl` | Partial | Plaesy now supports detached background and batch child runs, durable progress/live logs, resume of queued/interrupted runs, explicit capability inheritance, and bounded nested delegation. Broader lifecycle parity (steering, cancellation, transcript delivery, and isolated worker supervision) remains. |
| Tasks and schedules | `cron/jobs.py`, `cron/scheduler.py`, `cron/executions.py`, `cron/delivery_queue.py`, `web/src/components/ScheduleBuilder.tsx` | `support/tasks/`, `interface/cli/src/cli/tasks*.rs`, `chat_schedule.rs`, `adapter/memory/src/schedule/` | Partial | General scheduler with delivery queues, missed-run handling, retry, liveness, ownership, and gateway integration. |
| Browser and web | `browser/exec_workspace.py`, `browser/session*.py`, `browser/supervisor.py`, `plugins/browser/`, `plugins/web/`, `agent/web_search_provider.py` | `support/analysis/src/reach/adapters/web.rs`, `interface/cli/src/cli/agent_tools.rs`, `docs/commands/reach.md`, visual tests | Partial | Plaesy now has opt-in bounded agent `web_fetch` and `web_search`; first-class browser automation/session/CDP/cloud paths and provider/plugin registry remain. |
| Relay and gateway | `gateway/run.py`, `gateway/session*.py`, `gateway/relay/`, `gateway/outbound/`, `acp_adapter/gateway_server.py` | `adapter/relay/`, `interface/cli/src/cli/{relay,gateway,agent_serve}.rs`, `agent_relay_e2e.rs` | Partial | Remote sessions, reconnect/replay across processes, hosted rooms, outbound platforms, delivery ledgers, and multi-device semantics. |
| Media | `agent/media_input.py`, `agent/provider_media.py`, `agent/*_provider.py`, `plugins/{image_gen,video_gen}/` | `interface/cli/src/cli/{images,voice}.rs`, `support/common/src/{imagegen,voice}.rs` | Partial | Video generation, inbound attachments, transcription/TTS breadth, and gateway/platform media delivery. |
| Plugins, connectors, deployment | `plugins/`, `plugin-catalog/`, `apps/desktop/`, release/Docker workflows | `support/plugins/`, `plugin/sdk/`, `interface/cli/src/cli/chat_plugins.rs`, work-management adapters, release workflows | Partial | Plugin/catalog breadth, connector governance, platform adapters, and verified shared deployment readiness. |

## First complete workflow status

The following pieces are present in the current checkout:

- agent loop with tool rounds and approval callbacks;
- WebSocket streaming for deltas, tool calls/results, approvals, terminal output, and replay;
- Web UI state/rendering for tool steps, approval, denial, reasoning, terminal output, and final answers;
- SQLite chat history for user/assistant text;
- structured event persistence for transcript reload after WebSocket resync;
- executable local server CRUD/restart E2E test.

The structured transcript reload slice now persists event frames in `chat_threads.sqlite`, exposes them through `GET /v1/chat/history/{id}`, restores tool steps through the client state layer, and permits the same GET through the authenticated BFF allowlist. The opt-in `PLAESY_CHAT_FIXTURE=tool` provider gives browser E2E a deterministic tool workflow without external API credentials.

## Immediate implementation order

1. Extract and stabilize the shared agent/event contract.
2. Implement the next capability track only after its acceptance scenario and focused test exist.
3. Keep PostgreSQL, OIDC, non-loopback, and production deployment as later tracks; they must not block local capability development.

## Evidence and limitations

- `cargo test -p plaesy-interface-http --locked`: 121 passed.
- `cargo test -p plaesy-interface-cli --locked chat_threads`: 10 passed.
- `cargo test -p plaesy-interface-client --locked --features ui`: 307 passed, including 22 visual tests.
- `cargo test -p plaesy --locked --test server_e2e -- --nocapture`: 1 passed.
- `cargo clippy -p plaesy-interface-http --all-targets --locked -- -D warnings`: passed.
- `cargo clippy -p plaesy-interface-cli --all-targets --locked -- -D warnings`: currently fails on the pre-existing unused `FailingStreamingFake` in `cli/chat_test.rs`; this is not caused by the transcript change.

Passing related tests does not establish Hermes parity. Each partial track still needs its own runtime acceptance and evidence.
