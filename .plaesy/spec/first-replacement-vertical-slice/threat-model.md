# Threat model: first replacement vertical slice

Status: owner-approved baseline for the first replacement vertical slice, recorded 2026-12-01 from Mahbub's explicit approval in the project conversation. Approved scope: shared self-hosted profile, single organization, and project-scoped principals. This does not approve deployment beyond the documented loopback boundary, multi-host delivery, provider credentials, external side effects, or operational limits left UNKNOWN.
Scope: agent execution with the shared self-hosted profile, single organization, project-scoped principals (see spec `first-replacement-vertical-slice`). Findings below distinguish implemented controls from residual deployment risks; do not infer multi-host readiness.

| # | Threat | Asset | Mitigation in code | Test |
| --- | --- | --- | --- | --- |
| T1 | An agent acts on a project it does not belong to | Project data | Principal bound to one project; every action checks project | identity_policy_other_project_cannot_act_on_this_project |
| T2 | A revoked tool grant is still used | Tools | Revocation takes effect on the next check; denial reason grant_revoked | identity_policy_revoked_grant_is_denied_on_next_action |
| T3 | Denied or allowed actions leave no trace | Audit | Every decision is appended to the audit log, including denials | identity_policy_denies_tool_without_grant_and_audits_it |
| T4 | Secret values leak through logs or exports | Credentials | Secrets are referenced by name; redaction before log and export | approval_secret_redacts_values_from_logs, approval_secret_audit_export_redacts_secret_values |
| T5 | External side effects happen without approval or while disabled | External systems | External effect gate: flag off blocks; flag on still needs approval | approval_secret_external_blocked_when_flag_off, approval_secret_external_requires_explicit_approval, bounded_runtime_external_call_blocked_when_flag_off |
| T6 | A run loops or never ends | Compute | Step budget and cancellation checked before each step | bounded_runtime_budget_exhaustion_stops_before_next_step, bounded_runtime_cancel_stops_before_next_step |
| T7 | A crash repeats a completed step or hides a failure | Run state | Write-ahead log; restart requeues within retry budget; retry_exhausted when out of attempts | task_run_restart_while_running_is_requeued_within_policy, task_run_retry_budget_exhausted_fails_after_restart |
| T8 | A torn or tampered log is read as valid | Run history | Per-line checksum; torn tail reported; corruption is an error | runstore_torn_tail_is_reported_and_not_a_record, runstore_corruption_before_tail_is_an_error |
| T9 | An evidence artifact is altered after success | Artifacts | Content-addressed store; reads re-verify hash | task_run_evidence_tampered_bytes_are_not_served |
| T10 | A message is forged or altered in transit | Messages | HMAC-SHA256 envelope with constant-time tag check; transport is loopback-only and public bind is rejected without an upstream TLS guard | shared_messaging_envelope_round_trips_and_rejects_tampering, shared_messaging_hmac_matches_rfc4231_vector, shared_messaging_transport_refuses_public_bind_without_upstream_tls |
| T11 | A retried message has a second effect | Messages | Idempotency key per message; repeated send adds no effect | shared_messaging_duplicate_delivery_is_one_effect, shared_messaging_lost_ack_stays_unknown_until_acknowledged |
| T12 | The service claims a message was read or a session was woken | Delivery truth | Only observed states are reported; offline recipients are queued | shared_messaging_offline_recipient_is_queued_not_read |
| T13 | An unauthenticated caller asserts another sender identity | Agent API | When labeled tokens are configured, caller identity is bound to its label; open mode intentionally trusts the local caller-supplied identity and disables claim routes. Production deployments must configure labeled tokens. | token_file_token_authenticates_its_own_label, a_label_cannot_send_as_another_or_read_another_senders_task |
| T14 | A remote client connects over an untrusted network | Transport | No general remote-client transport is approved. Current agent server binds loopback; Relay transport rejects public bind without TLS upstream. | shared_messaging_transport_round_trip_over_loopback, shared_messaging_transport_refuses_public_bind_without_upstream_tls |

## Not covered in this slice

- HMAC deployment-key provisioning, rotation and compromise recovery are not specified by code-level tests. Residual-risk owner: deployment operator; review trigger: before any production deployment or key rotation. No credential values belong in this document.
- Remote/multi-host deployment is not approved or evidenced. The CLI agent server currently binds loopback; Relay transport is loopback-only unless an upstream TLS guard is asserted. Residual-risk owner: deployment operator; review trigger: before any public/network bind. Do not expose directly to an untrusted network.
- Multi-process delivery guarantees and cross-host concurrency are UNKNOWN until separately tested. SQLite persistence/restart tests do not prove concurrent multi-host operation. Residual-risk owner: Relay maintainer; review trigger: before claiming multi-process or multi-host support.
- Tenancy beyond a single organization is out of scope. Project-scoped principals and explicit grants are the approved baseline for the first slice. Revisit owner: product owner; trigger: before onboarding a second organization.
- Real external tools, provider credentials and external side effects remain disabled/deferred in this slice. Residual-risk owner: workflow owner; review trigger: before enabling any external side effect/provider credential.
- Denial-of-service limits on message size and queue length are not specified. Current Relay code caps message bodies at 64 KiB; queue/service limits remain UNKNOWN. Residual-risk owner: deployment operator; review trigger: before shared or production deployment.
