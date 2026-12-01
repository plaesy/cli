# DeepSeek Harness: gap analysis

- **Upstream revision:** `39163dd30f703a79079e2d2446545cff3c453738`.
- **Ledger:** [README](../../deepseek-harness/README.md), no leaf table.
- **Rows:** 153. belum 148, sebagian 5. No `ada`.
- **Disposition:** in domain for most categories (agents and tools, models and credentials, security, automation, integration, profiles and plugins, CLI, sessions). Web UI and Desktop/SDK are out of domain.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| DSH-045 | Automatic retry of failed model requests | `support/loop/src/delegate/retry.rs:39` (`RetryPolicy`), `support/loop/src/delegate_test.rs` | The `always` policy without a limit needs checking |
| DSH-047 | `openai-completions` protocol for models with tool calls | `adapter/model-openai-tools/src/lib.rs` | OpenAI-compatible adapter only |
| DSH-048 | `anthropic-messages` protocol for models with tool calls | `adapter/model-anthropic-tools/src/lib.rs` | |
| DSH-073 | Background commands: output read through `job_output`, notification on completion | `support/loop/src/loop_run/jobs.rs` (`start`, `read_result`) | Notification to the session does not exist yet |
| DSH-133 | ACP stdio: `dsh --profile acp` | `interface/cli/src/cli/acp.rs`, `interface/acp/src/acp_test.rs` | The alias `dsh` is registered only as a harness (`support/common/src/harness.rs:106`), with no ACP profile named `dsh` |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| Agents and tools | 19 | in domain, partial | `chat_tools.rs`, `delegate` |
| Models and credentials | 19 | in domain, partial | Three adapters; `providers.rs` (chain) |
| Security | 14 | in domain, partial | `policy`, `secrets`, `triage.rs` |
| Network and privacy | 14 | in domain, partial | `telemetry.rs` (local opt-in) |
| Automation | 13 | in domain, partial | `automation.rs`, `support/loop` |
| Integration | 12 | in domain, partial | MCP, ACP, gateway |
| Profiles and plugins | 11 | in domain, partial | `plugin/sdk` (capability grants) |
| CLI | 10 | in domain | |
| Sessions | 9 | in domain, partial | `chat_history.rs` |
| Web UI | 7 | out of domain | `dashboard.rs` (static, no server) |
| Desktop and SDK | 5 | out of domain | |

## Discrepancies

- **DSH-073 and DSH-133:** the evidence exists, but the gaps (notification, the `dsh` profile) need recording in the inventory so they are not read as full parity.
