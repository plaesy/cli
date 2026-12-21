# Feature inventory and CLI/API audit

This is a source-backed audit snapshot for Plaesy at commit `42c8d79e5b3fd29ced472801e14d95bbbf0f5678` (`main`). It records evidence gathered from the CLI tree, implementation files, tests, and documentation; it is not a claim of production readiness or complete behavioral coverage. The checkout was read-only during the audit.

## How to read this audit

- **Handler found** means the implementation path was identified, not that every code path was exercised.
- **Test file found** means a test module/file exists; it does not imply every leaf or option has a focused assertion.
- **Executed** is reserved for tests actually run and reported below.
- A documentation gap means no dedicated page was found in the inspected documentation paths; related information may exist elsewhere.
- Platform specs and ADRs describe intended/design behavior and are not implementation proof.

For current command behavior use the [CLI command reference](../commands/README.md) and the installed executable's `plaesy --help` / `plaesy <command> --help`. The user-facing command reference, tutorials, how-to guides, and design explanations remain distinct from this evidence inventory.

## Audit scope and reproducibility

Target checkout: `/home/ubuntu/cli`, branch `main`, HEAD `42c8d79e5b3fd29ced472801e14d95bbbf0f5678`. At the last check, the only worktree change was the untracked `docs/features/` audit document. No source or tests were changed.

The executable's top-level help exposed 46 commands in the inspected build. This audit does not claim exhaustive coverage of every leaf, argument, option, or dispatch path: parser/help, dispatch, assertion-level tests, docs, and runtime behavior remain separate evidence categories.

## Nested CLI command evidence

| Command family | Handler/source | Test evidence found | Documentation and known limits |
|---|---|---|---|
| `tasks` and nested label/time commands | `crates/plaesy/interface/cli/src/cli/tasks.rs`, `tasks_label.rs`, `tasks_time.rs` | Detailed assertion mapping below; task module tests are wired from `tasks.rs` | `docs/commands/tasks.md`. `tasks validate` executes commands recorded in task contracts; treat those files as executable input. |
| `memory` | `crates/plaesy/interface/cli/src/cli/memory.rs`; engine under `crates/plaesy/adapter/memory/src/` | `memory_test.rs`; engine MCP tests listed below | `docs/commands/memory.md`, `docs/features/memory/`, `docs/features/memory/mcp.md`. Wrapper forwards arguments to the engine; it is not a complete leaf inventory. |
| `validate` | `crates/plaesy/interface/cli/src/cli/validate.rs` | `validate_test.rs`; task validation tests listed below | `docs/commands/validate.md`. Individual targets are not all directly tested. |
| `approvals`, `projects`, `reach`, `skills`, `automation`, `notify` | Corresponding files in `crates/plaesy/interface/cli/src/cli/` | Named assertions listed below; see uncovered leaves | Dedicated pages found for projects/reach/skills. Dedicated pages not found for approvals/automation/notify. |
| `decisions`, `files`, `sessions`, `workspace`, `trim`, `chat-schedule` | Corresponding files under `crates/plaesy/interface/cli/src/cli/` | No clearly attributable leaf-specific assertion located in inspected test modules; see below | Pages found for files/sessions/trim; no dedicated workspace/chat-schedule page found. |
| Other families | `telemetry.rs`, `images.rs`, `loop_cmd.rs`, `remote.rs`, `gateway.rs`, `harness.rs`, `delegate.rs`, `advisor.rs`, `server.rs`, `relay.rs`, `agent_serve.rs`, `voice.rs`, `mcp.rs`, among others | Partial examples below; not a full leaf map | Remaining command families require explicit parser/dispatch/docs/test mapping. |

## HTTP, MCP, agent, remote, ACP, and WebSocket interfaces

| Surface | Handler/source and tests | Docs / observed limits / status |
|---|---|---|
| Document HTTP, validation, OpenAPI, codegen | `crates/plaesy/interface/http/src/lib.rs`; `http_test.rs` | Named assertions below. Prior run: 3 passed, 4 failed at `http_test.rs:95:58` with filesystem `NotFound`; root cause unresolved and failing assertions were not verified by that run. |
| Document MCP | `crates/plaesy/interface/mcp/src/lib.rs`; `mcp_test.rs` | `docs/commands/mcp.md` describes project-scoped stdio, `.plaesy/` path scope, and read-only `analysis/` writes. Tests group several tool operations. |
| Memory MCP | `crates/plaesy/adapter/memory/src/mcp/mod.rs`; `mcp/mcp_test.rs` | `docs/features/memory/mcp.md` documents transports/auth and a subset of tools. Prior focused run reported 14/14 tests passing. Docs/source mismatch described below. |
| Agent HTTP, claims, task events | `crates/plaesy/interface/cli/src/cli/agent_http.rs`, `agent_serve.rs`; `agent_http_test.rs` | Prior focused run: 28/28 passed. Platform specs describe intended behavior. Pure router tests do not establish live socket/SSE behavior. |
| Remote HTTP | `crates/plaesy/interface/cli/src/cli/remote.rs`; `remote_test.rs` | Named route assertions below; suite was not run in this audit pass. Real socket/SSE behavior remains unverified. |
| ACP | `crates/plaesy/interface/acp/src/lib.rs`; `acp_test.rs` | Inbound methods and outbound peer requests are distinguished below. |
| WebSocket | `crates/plaesy/interface/ws/src/lib.rs`, `server.rs`; `ws_test.rs`, `server_test.rs` | Hub replay/gap and server replay behavior have named assertions below; live broadcast lag path not explicitly tested by a named assertion located here. |

## Corrected source inventory

- `tasks`: `TasksCommand` variants in `tasks.rs`: `Create`, `CreateSubtask`, `Children`, `Issues`, `UpdateIssue`, `Comment`, `Comments`, `Label`, `Time`, `List`, `ListStatus`, `Start`, `Complete`, `Block`, `Unblock`, `Move`, `Show`, `Check`, `Run`, `Validate`. Nested label: `Add`, `Remove`; time: `Log`, `Show`. `Board`/`Next` are not variants in this enum.
- `validate`: `Constitution`, `Memory`, `Markdown`, `Links`, `Assumptions`, `Docx`, `Pptx`, `Xlsx`, `Design`; `contracts` and `evals` are targets, not variants. Also supports no-argument/project-wide validation and `--list`.
- `memory`: CLI wrapper forwards trailing arguments to `crate::memory::cli::run_args`; exact leaves come from the engine parser/dispatch, not this wrapper alone. It selects vault/database defaults and redirects onboarding to `plaesy onboard`.
- `decisions`: `Config`, `Model`, `Choose`; nested `ConfigCommand::Set`; `ModelCommand::{Info, Pull, Remove}`.
- `files`: `Claim`, `Who`, `List`, `Watch`, `Release`. `projects`: `Register`, `List`, `Get`, `SetConfig`, `Rm`.
- `reach`: `Configure`, `List`; query is an argument path. Documented platforms include web, youtube, github, rss, twitter, reddit, bilibili, xiaohongshu, linkedin, exa, v2ex, xueqiu, xiaoyuzhou, bosszhipin, facebook, instagram; this is not proof that each works.
- `chat-schedule`: `Install`, `RunOnce`, `Uninstall`, `List`; enum declarations alone do not prove parser exposure or runtime success.
- Other source variant sets: `sessions::{List, Status, Heartbeat, Stop}`; `workspace::{Create, Delete, Add, Remove, List}`; `trim::{Run, Compress, LlmQueue, ApplyLlm}`; `automation::{Create, Ls, Pause, Resume, Rm, Runs, RunDue}`; `approvals::{Approve, Revoke, Check}`; `skills::{List, Sync}`; `notify::{Add, Ls, Read, Clear}`. These are source declarations, not proof each branch has a passing focused test.
- Other nested declarations include remote serve, gateway serve, harness check, delegate report, advisor compare/triage, agent serve, images create, voice parse, MCP project/memory, and telemetry subcommands. This is not a complete top-level inventory.

## Named assertion mapping at the pinned SHA

Names below were extracted from test functions and matched to the asserted behavior. A named test is not exhaustive branch, option, parser, or transport coverage. “No direct assertion located” means no clearly attributable assertion was found in the inspected modules; it does not prove indirect coverage is absent. No tests were run in this mapping pass.

### Nested command leaves

| Leaf/family | Named assertion evidence | Remaining gap |
|---|---|---|
| `tasks create`, `create-subtask` | `tasks_create_test.rs`: `invalid_metadata_is_rejected_before_task_creation`, `duplicate_name_does_not_remove_or_overwrite_existing_task`, `create_subtask_records_parent_and_subtask_type`, `create_subtask_rejects_missing_parent_without_creating_task`, `create_rejects_blank_parent_before_touching_the_task_tree`, `create_subtask_under_a_task_in_another_status_is_accepted` | No direct named assertions located for other CLI leaves/dispatch paths in this family. |
| `tasks label add/remove`, `tasks time log/show` | `tasks_label_test.rs`: `add_appends_new_labels_and_skips_existing_ones`, `remove_deletes_only_the_named_labels`, `invalid_label_fails_without_changing_metadata`, `unknown_issue_is_an_error`, `no_op_change_does_not_rewrite_metadata`; `tasks_time_test.rs`: `log_appends_entries_in_order_and_trims_notes`, `log_without_date_records_today`, `rejected_log_inputs_leave_metadata_unchanged`, `effort_line_reports_remaining_overrun_or_nothing`, `show_succeeds_with_estimate_and_entries` | Helper assertions do not establish full parser/dispatch coverage. |
| `tasks children/issues/update-issue` | `tasks_issue_test.rs`: `children_lists_only_direct_children`, `children_of_a_task_without_subtasks_is_empty_and_ok`, `children_rejects_unknown_parent`, `listing_rejects_dangling_relationships_instead_of_reporting_them_as_waiting`, `update_preserves_unspecified_fields`, `update_rejects_blank_values_and_duplicate_labels_without_changing_metadata`, `update_sets_and_clears_start_and_due_dates`, `search_matches_id_or_title_ignoring_case`, `due_filters_select_by_limit_and_overdue_without_done_issues` | No direct CLI invocation/format assertion for every leaf. |
| `tasks comment(s), list/status, start/complete/block/unblock/move/show/check/run/validate` | `tasks_validate_test.rs`: `build_and_doc_items_are_exempt_from_the_behaviour_rule`, `a_plaesy_segment_counts_as_behaviour_evidence`, `invokes_plaesy_accepts_cargo_test_runs`; `tasks_run_test.rs`: `load_claimed_task_reads_regular_doing_task`, `task_prompt_includes_task_spec_and_contracts` | Those tests cover contract/task-run helpers, not every command dispatch/effect. Direct per-leaf assertions not located. |
| `validate` targets | Task validation names above | No direct named assertion located per `ValidateCommand` target or project-wide/list dispatch. The former `validate contracts` test was removed with that target. |
| `approvals` | `approvals_test.rs`: `approve_is_recorded_in_the_audit_log`, `approval_check_records_the_result` | Direct `revoke` assertion not located. |
| `projects` | `projects_test.rs`: `projects_flag_wins_over_environment`, `projects_environment_is_used_when_the_flag_is_absent`, `projects_blank_values_are_absent`, `projects_no_selector_falls_through_to_the_working_directory`, `projects_values_are_trimmed` | Selector precedence is covered; direct assertions for register/list/get/set-config/rm dispatch not located in this module. |
| `reach` | `reach_test.rs`: `unknown_platforms_are_rejected_with_the_list_hint` | No platform success assertions located; configure/list/query dispatch not established by this test. |
| `skills` | `skills_test.rs`: `list_succeeds_when_no_provider_dirs_exist`, `sync_dry_run_writes_nothing`, `sync_apply_copies_only_missing_and_keeps_existing_target_bytes`, `sync_rejects_same_source_and_target`, `sync_does_not_copy_symlinks`, plus store-resolution tests | Helper behavior is covered; not complete parser/dispatch coverage. |
| `automation` | `automation_test.rs`: `create_writes_an_enabled_definition_and_refuses_a_duplicate`, `an_interval_is_queued_once_per_period`, `a_paused_automation_is_not_queued_until_resumed`, `queued_runs_are_recorded_and_removal_deletes_them`, plus schedule validation/queue/lock/history assertions | No complete per-leaf CLI assertion map for ls/pause/resume/rm/runs/run-due. |
| `notify` | `notify_test.rs`: `parse_kind_accepts_the_four_names_and_rejects_others`, `format_line_shows_read_state_and_message`, `target_needs_exactly_one_of_id_or_all` | Add/list/read/clear execution paths not directly shown by these helper assertions. |
| `memory`, `decisions`, `files`, `sessions`, `workspace`, `trim`, `chat-schedule` | `memory_test.rs`: `explicit_vault_is_selected`, `default_database_is_outside_the_vault`, `missing_explicit_vault_is_rejected` | No leaf-specific assertion located for the listed memory operations; decisions/config/model/choose; files claim/who/list/watch/release; sessions; workspace; trim; or chat-schedule. |
| Other nested families | `remote_test.rs`: `routes_map_paths_and_methods`, `reply_serves_health_with_version`, `reply_maps_unknown_and_wrong_method_routes`; `harness_test.rs`: `only_a_found_harness_counts_as_ready`; `advisor_test.rs`: `compare_requires_two_options_at_runtime` | Examples only, not a complete leaf map. |

### MCP, ACP, HTTP, WebSocket

| Surface / leaf | Named assertion evidence | Remaining gap |
|---|---|---|
| Document MCP initialize/tool list/put/get/list/delete | `crates/plaesy/interface/mcp/src/mcp_test.rs`: `mcp_initialize_announces_protocol_and_tools_capability`, `mcp_tools_list_names_the_four_document_tools`, `mcp_put_get_list_delete_through_tools`, `mcp_storage_errors_are_tool_errors_not_protocol_errors`, `mcp_unknown_method_and_bad_params_are_json_rpc_errors`, `mcp_serve_writes_one_json_line_per_reply_and_reports_parse_errors` | Four-tool roundtrip is grouped; no independent test per tool/schema branch. |
| Memory MCP tools | `crates/plaesy/adapter/memory/src/mcp/mcp_test.rs`: `handshake_and_tool_listing`, `search_tool_returns_cited_text_and_structured_hits`, `mcp_explain_includes_breakdown_when_requested`, `mcp_search_result_conforms_to_output_schema`, `mcp_explain_omitted_by_default`, `tool_errors_are_results_not_protocol_errors`, `backlinks_hygiene_and_stats_tools`, `missing_tool_lists_gaps_read_only`, `remember_session_tool_saves_indexed_summary_and_rejects_bad_input`, `remember_creates_indexed_note_and_never_overwrites`, `update_and_archive_require_current_fingerprint`, `remember_graph_note_is_listed_and_rejects_incomplete_metadata`, `read_only_rejects_session_capture`, `serve_loop_survives_garbage_lines` | Several tools grouped; no independent assertion located for `memory_fingerprint`. `docs/features/memory/mcp.md` names nine tools (`memory_search`, `memory_backlinks`, `memory_hygiene`, `memory_missing`, `memory_curate`, `memory_stats`, `memory_remember`, `memory_remember_session`, `memory_resolve_gap`); source inventory also names `memory_fingerprint`, `memory_update`, `memory_archive`. Whether exposed in each documented client configuration remains unresolved. |
| ACP inbound methods | `crates/plaesy/interface/acp/src/acp_test.rs`: `acp_initialize_advertises_v1_and_load_session`, `acp_session_new_requires_absolute_cwd`, `acp_prompt_without_model_says_so`, `acp_prompt_text_goes_to_the_configured_model`, `acp_model_failure_is_a_server_error_and_leaves_history_unchanged`, `acp_session_load_replays_history_after_restart`, `acp_session_load_rejects_a_different_cwd`, `acp_document_extension_roundtrip`, `acp_invalid_key_is_invalid_params_not_server_error`, `acp_unknown_method_is_method_not_found`, `acp_cancel_notification_gets_no_reply` | initialize/session new/load/prompt and document extension are tested; document get/put/list/delete are grouped in a roundtrip, not separately named. |
| ACP outbound peer requests | `acp_read_file_inside_cwd_uses_client_when_capable`, `acp_read_file_outside_cwd_is_refused_without_calling_client`, `acp_read_file_without_capability_is_refused`, `acp_permission_returns_the_selected_option`, `acp_permission_cancelled_gives_none`, `acp_terminal_runs_create_wait_output_release`, `acp_terminal_denied_by_user_is_not_created` | These are client-side requests, not inbound methods. `fs/write_text_file` lacks a clearly named assertion in the inspected list. |
| HTTP routes | `http_test.rs`: `http_health_is_ok`, `http_put_get_list_delete_roundtrip_with_slash_in_kind`, `http_control_character_in_id_is_bad_request`, `http_validate_reports_valid_and_errors`, `http_openapi_returns_spec_or_422`, `http_codegen_flow_js_and_go_return_source_and_report`, `http_codegen_flow_invalid_or_unknown_language_is_refused` | Grouped route assertions; prior execution 3 passed/4 failed (`NotFound` at `http_test.rs:95:58`), so not all assertions completed. |
| WebSocket hub/server | `ws_test.rs`: `ws_sequence_numbers_are_monotonic_from_one`, `ws_replay_returns_only_events_after_last_seen`, `ws_replay_filters_by_topic`, `ws_buffer_overflow_is_reported_as_gap_not_silent_loss`, `ws_empty_hub_replays_nothing`, `ws_encode_and_decode_roundtrip`, `ws_decode_rejects_malformed_frames`; `server_test.rs`: `server_replays_missed_events_then_streams_live_ones`, `server_client_resuming_after_seq_gets_only_newer_events`, `server_reports_gap_when_replay_buffer_has_moved_on` | No explicit named assertion located for live broadcast lag/reload handling; this pass did not rerun tests. |

### Exact route/protocol source inventory

- HTTP router in `crates/plaesy/interface/http/src/lib.rs`: `GET /v1/health`; `GET /v1/documents/{kind}`; `GET|PUT|DELETE /v1/documents/{kind}/{id}`; `POST /v1/validate`; `POST /v1/openapi`; `POST /v1/codegen/flow/{lang}`.
- Agent pure router in `crates/plaesy/interface/cli/src/cli/agent_http.rs`: `POST /message:send`, `GET /.well-known/agent.json`, task GET by sender/id, task POST `:cancel` and `:input`; separate authenticated label claim routes include `POST /claims:next`, `GET /claims/{from}/{id}`, and settle actions `:complete`, `:release`, `:request-input`. SSE task events are in `agent_serve.rs`, not the pure router.
- Remote pure route matcher in `remote.rs`: `GET /health`, `/tasks`, `/events`; known paths with another method are rejected. `remote_test.rs` exists but was not run in this pass.
- ACP inbound dispatch in `acp/src/lib.rs`: `initialize`, `session/new`, `session/load`, `session/prompt`, `_plaesy/document/get|put|list|delete`. `fs/read_text_file`, `fs/write_text_file`, `session/request_permission`, and terminal create/wait/output/release are outbound client requests, not inbound dispatch.
- WebSocket in `ws/src/lib.rs` and `server.rs`: client begins with `{"last_seq": N}`; numbered events include `{seq, topic, payload}`; replay gaps cause reload handling. Hub replay/gap tests exist; explicit lag-handling assertion was not located.

## Focused test execution results at the pinned SHA

Ran only named behavior groups relevant to this mapping; no source or test code was changed.

- `cargo test --locked -p plaesy-interface-cli tasks_` — 70 passed.
- `cargo test --locked -p plaesy-interface-cli approvals_` — 2 passed; `automation_` — 13; `notify_` — 3; `projects_` — 5; `skills_` — 13; `reach_` — 1; all passed.
- `cargo test --locked -p plaesy-interface-cli chat_schedule_` — 3 passed; `memory_` — 3 passed.
- `cargo test --locked -p plaesy-interface-cli decisions_` — 8 passed, but these are chat decision behaviors, not the `plaesy decisions` handler. `files_` matched unrelated “files” tests only (2 passed); `sessions_`, `workspace_`, `trim_` each matched 0 tests. These are not evidence of coverage for the similarly named CLI leaf families.
- `cargo test --locked -p plaesy-interface-cli validate_` — 4 passed; includes task-contract validation helper assertions, not every `ValidateCommand` leaf.
- `cargo test --locked -p plaesy-interface-acp acp_test::` — 19 passed.
- `cargo test --locked -p plaesy-interface-ws ws_test::` — 7 passed; `server_test::` — 3 passed.
- `cargo test --locked -p plaesy-interface-mcp mcp_test::` — 7 passed.
- `cargo test --locked -p plaesy-adapter-memory mcp::mcp_test::` — 14 passed.
- Earlier runs remain: agent HTTP 28 passed; HTTP suite 3 passed / 4 failed at `http_test.rs:95:58` with filesystem `NotFound`. The HTTP failure remains unresolved.

These are scoped test results, not a workspace-wide result. Passing helper/handler tests do not prove complete parser, transport, deployment, or production behavior.

## Outstanding verification gaps

1. Compare every leaf, alias, argument, and option from the pinned executable with parser/dispatch/handler behavior.
2. No matching direct tests were found for `plaesy files`, `sessions`, `workspace`, `trim`, or `decisions` handlers; similar substring filters matched unrelated tests or zero tests. Add/locate direct evidence before claiming coverage.
3. Match all MCP schemas and individual error/permission cases to assertions/docs; resolve memory MCP exposure/documentation discrepancy.
4. Diagnose the HTTP filesystem `NotFound` failure in a separate scoped pass; preserve the recorded failed result.
5. Verify live HTTP/ACP/WebSocket/remote transport behavior where available; declarations and helper tests are not full end-to-end evidence.
6. Complete remaining top-level family inventory and dedicated documentation review.
7. Re-check SHA and worktree status before a future extension; do not import findings from unmerged worker branches.
