# Herald OS: gap analysis

- **Upstream revision:** `d8733e9393c7186e5e8c843ea4abc97d9173ee45`.
- **Ledger:** [README](../../herald-os/README.md), no leaf table.
- **Rows:** 402. belum 394, sebagian 8. No `ada`.
- **Disposition:** mostly out of domain. Herald OS is a consumer desktop assistant (Office, Pet, Canvas, Calculator, Voice, Screen, Theme, Window, Mac, Studio, Dictation). The categories in domain are permissions, automation, security, keys, CLI, memory, Hermes, installation, updates, notifications, usage, and terminal.

## Verified sebagian

Evidence from the section "Catatan status plaesy" in the [inventory](../../herald-os/features/README.md).

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| HLD-042 | Approval card: Allow once, Allow this session, Always allow | `domain/workflow/src/policy/` (`policy_test.rs`, `approvals_test.rs`) | No card UI. `plaesy approvals` is wired, without a card |
| HLD-054 | Model provider and API key in settings | `adapter/model-anthropic-tools`, `model-openai-tools`, `model-ollama` (one test per adapter) | No settings UI |
| HLD-197 | Memory added with "remember that ..." | `adapter/memory/` (`remember` test) | Markdown notes in the vault, not `MEMORY.md` and `USER.md` |
| HLD-199 | Memory search | `adapter/memory/` (`search` test) | No filters for Preferences, Projects, People, Knowledge |
| HLD-201 | Memory deletion with confirmation | `adapter/memory/` (`forget` test) | |
| HLD-202 | Memory as plain text files | `adapter/memory/` | Location and format differ |
| HLD-205 | Scheduled automation from phrases | `adapter/memory/src/schedule/` (memory jobs from configuration) | Plaesy does not run scheduled agent instructions |
| HLD-233 | Audit log for every action | `domain/identity/src/authz/` (`AuditEvent`, `AuditLog`, JSON-lines export, `authz_test.rs`, `export_test.rs`) | Library only (no caller). Records Plaesy permission decisions, not Herald's permission levels |

## Belum by category

| Category | Count | Disposition | Notes |
|---|---:|---|---|
| Office | 47 | out of domain | |
| Pet | 24 | out of domain | |
| Canvas | 24 | out of domain | |
| Calculator | 20 | out of domain | |
| System tools | 19 | out of domain | |
| Voice | 18 | out of domain, partial | `interface/cli/src/cli/voice.rs` (parsing only, no audio) |
| Desktop | 18 | out of domain | |
| Updates | 16 | in domain, partial | `update.rs`, `installer.rs` |
| Screen | 16 | out of domain | |
| Permissions | 16 | in domain, partial | `approvals` (CLI), without a card |
| Installation | 16 | in domain, partial | `installer.rs` |
| Automation | 15 | in domain, partial | `automation.rs` |
| Security | 14 | in domain, partial | `policy`, `secrets` |
| Theme | 11 | out of domain | |
| Window | 11 | out of domain | |
| Apps | 11 | out of domain | |
| CLI | 10 | in domain | |
| Mac | 9 | out of domain | |
| Hermes | 9 | in domain, partial | See [hermes-agent](hermes-agent.md) |
| Mission | 7 | | No mission code in `crates/` (inventory note: HLD-190, 191) |
| Keys | 7 | in domain, partial | `domain/identity/src/secrets` |
| Dictation | 6 | out of domain | |
| Terminal | 5 | in domain, partial | `adapter/pty` |
| Studio | 5 | out of domain | |
| Reminders | 5 | out of domain | |
| Usage | 5 | in domain, partial | `runtime/usage.rs` |
| Notifications | 5 | in domain, partial | `notify.rs` |
| Memory | 4 | in domain, partial | `adapter/memory` |
| Crash | 4 | out of domain | |
| Clipboard, Widget, Overview, Connection, System, Privacy, Accessibility, Linux | 12 | out of domain | |

## Discrepancies

- **"Not wired" note:** the notes say that the `policy` and `authz` evidence is not wired to the binary. `approvals` is wired through the CLI. The sentence in the notes needs updating.
