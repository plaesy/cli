# Provider and incumbent support matrix

This matrix separates **native Plaesy runtime support**, **client integration**, and **audit-only evidence**. An audited product is not automatically an installed backend or a parity claim.

## Current matrix

| Product or provider | Current Plaesy state | Evidence | Boundary |
|---|---|---|---|
| Hermes Agent | MCP client integration and connection snippets; not a built-in delegate provider | `crates/plaesy/adapter/memory/src/config/mcp.rs`, `docs/commands/delegate.md` | Hermes runs its own agent runtime. Plaesy exposes memory/tools through MCP; Hermes one-shot mode is not treated as native provider execution. |
| Agent Orchestrator / `orchestrator.inc` | Audited incumbent and capability comparison only | `audits/agent-orchestrator/`, `audits/cross-product/orchestrator-candidates.md` | No native Orchestrator runtime or connector is present in this checkout. Shared Plaesy task/run/worktree capabilities are separate implementations. |
| DeepSeek Harness | Audited incumbent and harness readiness entry only | `audits/deepseek-harness/`, `crates/plaesy/support/common/src/harness_test.rs` | No native DeepSeek Harness runtime adapter is present. Provider credentials, package runtime, and parity remain unverified. |
| Orca | Audited incumbent only | `audits/orca/`, `audits/plaesy/gaps/orca.md` | No native Orca runtime or connector is present. Identity, release, cloud/mobile transport, and provider behavior remain bounded/unknown. |
| Claude Code / Claude CLI | Native local CLI delegate provider | `docs/commands/delegate.md`, `crates/plaesy/support/loop/src/delegate/providers.rs` | Uses the user's existing `claude` installation/login. It is disabled only if configuration disables it; no credential is stored by Plaesy. |
| OpenAI Codex CLI | Supported local CLI delegate provider, disabled by default | `docs/commands/delegate.md`, `crates/plaesy/support/loop/src/delegate/providers.rs` | Uses `codex exec --ephemeral -` and the user's existing Codex login/configuration. It must be explicitly enabled. |
| Kilo / KiloCode | MCP connection snippet generation | `crates/plaesy/adapter/memory/src/config/mcp.rs` | Plaesy can generate KiloCode MCP configuration, but does not execute KiloCode as a native model/delegate runtime. |
| OpenCode | Harness detection and MCP/client ecosystem support where configured | `crates/plaesy/support/common/src/harness_test.rs`, memory MCP snippets | Not a guaranteed built-in delegate provider unless configured through a supported local command/provider entry. |
| Anthropic API | Provider implementation | `crates/plaesy/support/loop/src/delegate/providers.rs` | Requires explicit endpoint/model/API-key environment configuration and billable-provider confirmation. |
| OpenAI-compatible API | Provider implementation | `crates/plaesy/support/loop/src/delegate/providers.rs` | Requires explicit endpoint/model/API-key environment configuration. |
| Ollama | Provider implementation | `crates/plaesy/support/loop/src/delegate/providers.rs` | Requires a reachable local Ollama endpoint and configured model. |

## What is and is not implemented

Implemented as native Plaesy capabilities:

- durable task/run lifecycle and crash recovery;
- supervised local workflow execution with approval and evidence criteria;
- local CLI delegation with retry/fallback behavior;
- Anthropic, OpenAI-compatible, and Ollama provider adapters;
- Claude CLI and Codex CLI subprocess providers;
- MCP server/client configuration snippets for Hermes, Codex, KiloCode, and other clients;
- memory, provenance, skills, sessions, operator controls, visual flow, document authoring, and local dashboard slices.

Not implemented as native product clones or connectors:

- Hermes Agent runtime itself;
- Agent Orchestrator/`orchestrator.inc` runtime;
- DeepSeek Harness runtime;
- Orca runtime;
- KiloCode execution engine;
- general Claude Code/Codex feature parity beyond the configured delegate/MCP boundaries.

## Verification boundary

The audit ledgers describe incumbent capabilities and gaps. They do not authorize copying upstream code, claiming parity, or silently enabling external providers. External provider use remains explicit, configured, and bounded by the provider's own login/credentials and Plaesy's approval/cost controls.

The support matrix is intentionally conservative: a product appears as **native**, **client integration**, or **audit-only**, never as implemented merely because it appears in an audit.
