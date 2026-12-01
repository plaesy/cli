# Craft Anything: gap analysis

- **Upstream revision:** `ba46f341abf0c31e83d050bbc0f0d7ebba295367`.
- **Ledger:** [README](../../craft-anything/README.md).
- **Rows:** 442. belum 433, sebagian 9. No `ada`.
- **Disposition:** mostly out of domain. The product is a toolkit for reverse engineering and program analysis (native, Apple, Android, Frida, .NET, Java, Electron, telephone). The categories in domain are security, AI agents, AI providers, plugins, distribution, installation, files, and checks.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| CRA-008 | Approval gate for actions with external effects | `domain/workflow/src/policy/policy_test.rs` (and `policy/approvals.rs`, wired through `plaesy approvals`) | Actions refused without explicit approval need checking one by one |
| CRA-058 | Claude Code as the builder, using its own login | `support/common/src/config/delegate_test.rs` | See the inventory note |
| CRA-070 | Anthropic provider | `adapter/model-anthropic-tools/src/anthropic_test.rs` | |
| CRA-071 | OpenAI provider | `adapter/model-openai-tools/src/openai_test.rs` | |
| CRA-074 | Local OpenAI-compatible server | Not mapped to a path here (see the inventory note) | |
| CRA-089 | MCP server over stdin and stdout | `interface/mcp/src/mcp_test.rs` | |
| CRA-100 | Versioned files with staged migration | `adapter/sqlite/src/sqlite_test.rs` | This test checks database **migration**, not project files. Equivalence needs review |
| CRA-101 | Files from a newer version are refused | `adapter/sqlite/src/sqlite_test.rs` | Same as CRA-100 |
| CRA-108 | Two selectable themes | `interface/client/src/state/preferences_test.rs` | Desktop UI is out of domain |

## Belum by category

| Category | Count | Disposition | Notes |
|---|---:|---|---|
| Tool: native programs | 36 | out of domain | Reverse engineering |
| Tool: file formats | 36 | out of domain | |
| Tool: essentials | 36 | out of domain | |
| Tool: telephone (adb) | 24 | out of domain | |
| Tool: websites (browser) | 24 | out of domain | |
| Tool: projects | 21 | out of domain | |
| Tool: comparison and rebuild | 17 | out of domain | |
| Security | 15 | in domain, partial | `policy`, `secrets` (redaction wired in `triage.rs`) |
| Desktop app | 15 | out of domain | |
| AI agents | 15 | in domain, partial | `chat`, `delegate` |
| Tool: running programs (runtime) | 14 | out of domain | |
| Tool: Apple | 14 | out of domain | |
| Tool: Android | 14 | out of domain | |
| Distribution | 14 | in domain, partial | `installer.rs` |
| Interface | 12 | out of domain | |
| Tool: Electron and JavaScript | 11 | out of domain | |
| Tool: rebuild (crates/ai) | 10 | out of domain | |
| Tool: Frida | 9 | out of domain | |
| Tool: engine and settings | 9 | out of domain | |
| Tool: .NET | 8 | out of domain | |
| Plugin | 7 | in domain, partial | `plugin/sdk` |
| Tool: Java | 6 | out of domain | |
| Tool: build | 6 | out of domain | |
| Files | 5 | in domain, partial | |
| Tool: setup (crates/setup) | 4 | out of domain | |
| Checks | 4 | in domain | |
| Installation | 4 | in domain, partial | `installer.rs` |
| AI providers | 3 | in domain, partial | Three adapters |
| Localisation | 3 | out of domain | |
| Tool: asset keys (crates/ai) | 3 | out of domain | |
| Tool: AI models (crates/ai) | 2 | out of domain | |
| Studies | 2 | | |
| Products, modes, build | 5 | | |
| Tool: databases | 1 | out of domain | |
| Developer | 1 | in domain | |
| Reporting, evidence, assets | 3 | | |

## Discrepancies

- **CRA-100 and CRA-101:** the evidence is a SQLite migration test, not a test of Craft project files. Lower these if equivalence cannot be shown.
- **Out-of-domain categories:** about 360 rows. They were not checked row by row because this product is not a Plaesy target.
