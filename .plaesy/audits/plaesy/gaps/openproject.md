# OpenProject: gap analysis

- **Upstream revision:** `729734e478b19b009b856c96d53eaad89d436254`.
- **Ledger:** [README](../../openproject/README.md).
- **Rows:** 366. belum 347, sebagian 18, ada 1 (OPN-012).
- **Disposition:** work packages, projects, permissions and roles, relations, wiki, API, and notifications are in domain (partial). Gantt, sprints, time tracking, meetings, budget, BIM, calendar, forum, and news are out of domain (project management features, not Plaesy targets).

## Verified sebagian

Evidence from the section "Catatan verifikasi" in the [inventory](../../openproject/features/README.md) (rechecked 2026-11-23).

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| OPN-006 | Work package types | `support/tasks/src/tasks/issue_test.rs::rejects_unknown_types_and_duplicate_metadata` | The type list differs |
| OPN-017 | Blocks relation; reject missing or self references | `issue_test.rs::detects_missing_references_and_cycles`, `cycle_detection_handles_shared_children_self_edges_and_disconnected_nodes` | No named "Blocks by" relation |
| OPN-021 | Change parent; reject cycles | `interface/cli/src/cli/tasks_issue_test.rs::rejected_parent_cycle_restores_original_json` | One parent per work package |
| OPN-071 | Full-text search, combined results | `adapter/memory/src/search/search_test.rs::test_rrf_prefers_docs_in_both_lists_and_dedupes` | Markdown notes only |
| OPN-073 | Filters on search results | `adapter/memory/src/search/filter_test.rs` (`path_prefix`) | Partial match |
| OPN-143 | Wiki links `[[...]]` | `adapter/memory/src/mcp/mcp_test.rs::backlinks_hygiene_and_stats_tools` | The `[[Project identifier:...]]` syntax does not exist |
| OPN-144 | Backlinks | `mcp_test.rs::backlinks_hygiene_and_stats_tools` | |
| OPN-148 | Delete a wiki page | `adapter/memory/src/cli/cli_test.rs::forget_requires_confirmation_and_a_structured_reason` | With a structured reason, not the More menu |
| OPN-161 | Permissions per role | `domain/identity/src/identity/identity_test.rs`, `authz/authz_test.rs` | Grants per tool, not OpenProject's role matrix; authz has no caller |
| OPN-163 | Non-member denied without a grant | `authz_test.rs::identity_policy_denies_tool_without_grant_and_audits_it` | Library only |
| OPN-164 | Revocation applies on the next action | `authz_test.rs::identity_policy_revoked_grant_is_denied_on_next_action` | Library only |
| OPN-165 | Access only in registered projects | `authz_test.rs::identity_policy_other_project_cannot_act_on_this_project` | Library only |
| OPN-166 | Add, change, and remove members | `identity_test.rs::identity_policy_grant_then_revoke_is_recorded` | Library only |
| OPN-210 | MCP server with tools | `adapter/memory/src/mcp/mcp_test.rs::search_tool_returns_cited_text_and_structured_hits` | No tracker tools |
| OPN-309 | Prometheus metrics | `adapter/memory/src/metrics/metrics_test.rs::test_render_prometheus` | Memory metrics only |
| OPN-310 | Health endpoint | `interface/http/src/http_test.rs::http_health_is_ok` | Only `{"ok": true}`, with no database check |
| OPN-315 | Schema migration on upgrade | `adapter/sqlite/src/sqlite_test.rs::sqlite_migrates_an_unversioned_database_on_open` | Applies to Plaesy's SQLite |
| OPN-317 | Install, repair, upgrade, uninstall | `plaesy/tests/install_e2e.rs::release_bundle_installs_repairs_upgrades_and_uninstalls_with_the_real_os_path` | For plaesy, not OpenProject |

Row `ada`: OPN-012 (assignee kept when other fields change). Evidence: `interface/cli/src/cli/tasks_issue_test.rs::update_preserves_unspecified_fields`. Clearing the assignee with `--clear-assignee` has no test of its own.

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| API | 58 | in domain, partial | `interface/http` |
| Work package | 29 | in domain, partial | Local tasks; status folders (`support/tasks/src/tasks/mod.rs`) and labels (`issue.rs`) exist without tests |
| Projects | 29 | in domain, partial | `interface/cli/src/cli/projects.rs` (local) |
| Admin | 25 | out of domain | Admin interface |
| Permissions and roles | 16 | in domain, partial | `authz` (library) |
| Sprints | 15 | out of domain | |
| Integrations | 15 | in domain | |
| Time | 13 | out of domain | Time tracking not found |
| Notifications | 13 | in domain, partial | `notify.rs` |
| Meetings | 12 | out of domain | |
| Migration | 12 | in domain, partial | `sqlite` (migration on open) |
| Mobile | 11 | out of domain | |
| Wiki | 10 | in domain, partial | `adapter/memory` |
| Account | 9 | in domain, partial | `domain/identity` |
| Operations | 8 | in domain, partial | `remote.rs`, `http_health_is_ok` |
| Gantt | 8 | out of domain | Not found |
| Display | 7 | out of domain | |
| Activity | 7 | in domain | `authz/export.rs` (permission log, not work-package activity) |
| Export | 6 | in domain, partial | `authz/export.rs` |
| BIM | 6 | out of domain | |
| Configuration | 5 | in domain | |
| Board | 5 | in domain, partial | `tasks board` (folders) |
| Budget | 5 | out of domain | Not found |
| Relations | 4 | in domain, partial | `issue.rs` |
| Calendar | 4 | out of domain | |
| Installation | 4 | in domain, partial | `installer.rs` |
| Search | 3 | in domain, partial | `adapter/memory/src/search` |
| Documents | 3 | in domain, partial | |
| Import | 1 | in domain | |
| Forum, news, accessibility, AI | 4 | out of domain | |

## Discrepancies

- **Authz wiring:** seven sebagian rows (OPN-161, 163, 164, 165, 166, and others) depend on `authz`, which has no caller from the CLI or HTTP. This is a library strength, not a feature users can use.
- **Gantt, budget, time:** keyword searches found no match. The inventory already records this.
- **Index:** `.plaesy/audits.md` records 18 `sebagian` and 1 `ada`. This matches the raw count.
