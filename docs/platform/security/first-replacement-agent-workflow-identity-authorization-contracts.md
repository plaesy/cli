# Identity, authorization, and threat contract — first replacement workflow

Status: **security contract draft; owner review required before acceptance or deployment**.

Scope: the approved first replacement workflow only: Plaesy agent execution and learning, shared self-hosted deployment, one organization, an agent principal scoped to one project, deterministic fake adapter first and bounded native runtime later. The slice uses synthetic fixtures; external harnesses (Claude Code/Codex), real external side effects, cross-organization sharing, cross-host delivery, parallel writers, and production cutover are out of scope. This document does not authorize those capabilities.

Evidence: `.plaesy/spec/first-replacement-vertical-slice/README.md` (approved 2026-11-19); `docs/platform/decisions.md` (owner-selected Orca skill/provider-configuration portability workflow 2026-11-24; separate owner decisions for first replacement slice); existing code is implementation evidence, not approval. The selected Orca workflow concerns inventory/portability of skills and provider configuration, but this authorization contract applies only to the approved first replacement workflow. Do not infer that secrets, provider credentials, or arbitrary provider configuration are transferable.

## 1. Approved identity and trust boundary

- **Organization:** one organization for this slice. Multi-tenant hierarchy and cross-organization sharing are out of scope; no organization/tenant administrator role is implied.
- **Project:** the approved resource boundary for agent principals, task/run actions, and messages. Each agent principal is bound to one project. A request's target project must equal the principal's bound project; mismatch denies before data access or side effects.
- **Principal:** authenticated agent identity per the approved slice. Registration creates a project-bound principal with no grants. Grants and revocation are project-scoped. Principal identifiers alone are not proof of authentication.
- **Human operator:** the slice spec says the operator owns the project, may submit/cancel tasks, and has read-only run-state inspection. It does not specify how a human is authenticated or how operator authority is provisioned. Do not infer operator powers from the agent principal API.
- **Controller:** trusted policy enforcement point and durable task/run authority. It must authorize every action at the time of use and enforce denial before side effects.
- **Adapter:** replaceable execution component; not a policy authority. The controller passes only permitted requests. The fake adapter is first; bounded native runtime is a host process, not a sandbox. Real effects remain disabled in this slice.
- **Shared service / network edge:** remote callers and transport are untrusted. TLS/connection authentication and deployment key management are not established by the approved slice; see UNKNOWNs. Project checks remain mandatory after transport authentication.
- **Secrets:** raw values are sensitive. Workflow requirements say references by name and no values in events/logs/exports. Secret-store implementation is in-memory code evidence and does not settle custody, authorization, or persistence policy.

## 2. Authorization contract

**Required rule:** deny by default. An authenticated principal, current project binding, explicit action grant, resource ownership/scope, and any required approval must all be checked before an action. Recheck at each action boundary, including dequeue/start, tool invocation, message retrieval/delivery, cancellation, and external-effect gate. No cached prior allow survives revocation. Denials have no prohibited side effect and produce correlated audit evidence without secret values.

The matrix states the contract for this slice, not a claim that the current code implements every row. `UNKNOWN` denotes an owner/engineering decision or missing approved mechanism; it is not an allow.

| Actor/action | Allow condition | Deny condition / cross-project rule | Approval / audit |
| --- | --- | --- | --- |
| Agent: submit task | Authenticated agent; explicit submit grant for bound project; task accepted only in that project | Unknown/unauthenticated principal, no grant, wrong project, revoked grant, or invalid task; no task/run mutation on denial | Record decision and correlation IDs; approval for submission is UNKNOWN (not specified) |
| Agent/controller: start queued run | Current start grant for task project; task is in valid queued state | No grant/revoked/wrong project or invalid state; cross-project task IDs must not reveal or mutate foreign task | Audit allow/deny and state transition |
| Agent: request tool | Explicit current grant for exact tool and project; permitted by run policy/budget | Missing/revoked grant, wrong project, disabled tool/external effect, budget exceeded; fail before tool side effect | Audit decision, tool identifier, task/run IDs; never include secret payload |
| Agent: send message | Explicit message-send grant; recipient is a principal in same project; authenticated shared service | Wrong project, unknown recipient, missing/revoked grant; no cross-project lookup or delivery | Audit sender/project/recipient and truthful delivery state; content retention is UNKNOWN |
| Agent: poll/receive message | Explicit read/receive grant; message and recipient belong to the same project | Cross-project message is invisible and indistinguishable from absent; revoked grant denies subsequent poll/delivery | Audit access decision; do not claim read/wake without receiver evidence |
| Operator: submit/cancel | Human operator authenticated and authorized as project owner per slice role; project scope matches | Unauthenticated or other-project operator; no broad organization admin assumption | Audit actor and operation; authentication/admin provisioning UNKNOWN |
| Operator: inspect run state | Authenticated authorized project operator; read-only | No mutation through inspection; other-project state hidden | Audit access per approved retention policy (retention for access events UNKNOWN) |
| Operator/admin: grant/revoke agent/tool | Authorized grant administrator scoped to project; revocation becomes effective on next action | Unauthenticated/unauthorized grantor; cross-project grant edits denied; privilege self-escalation denied | Grant changes require durable audit; who administers grants and recovery path UNKNOWN |
| Agent/operator: read/use secret | Exact named secret reference is authorized for project, run, and tool; raw value delivered only to permitted execution boundary | No implicit access from project membership; wrong-project, absent, revoked, or unbound reference denies; no value in audit/export | Whether human approval is needed for read/use and whether any secret is in-scope are UNKNOWN; no secret transfer is approved |
| Any actor: external effect | **Not allowed in this slice.** Feature flag off; synthetic-only execution | Always deny real external side effect, including adapter attempt; no bypass via retries or alternate tool label | Record blocked attempt; future enablement requires separate owner-approved scope and approval contract |
| Any actor: approve an action | No approval is implicitly granted by this document | No actor or approval channel is approved here; unknown approver/expiry/scope fails closed | Persisted approval records and approval flow are not established; UNKNOWN and release blocker for any effect that needs approval |
| Any actor: export audit/evidence | Authorized project operator, redacted export; only permitted project records | Cross-project export denied; raw secrets excluded | Durable audit and export authorization/retention details UNKNOWN |

**Cross-project isolation invariant:** project identifier comes from the authenticated principal/resource context, not caller-controlled payload alone. Every get/list/poll/submit/cancel/tool/secret/export path applies the project check before returning existence, content, or state. A foreign resource and a nonexistent resource should be externally indistinguishable unless an owner-approved operator diagnostic explicitly allows otherwise. No project selector or message recipient may widen the principal’s scope.

## 3. Revocation, secrets, approvals, and audit

### Revocation

A revocation takes effect on the next authorization check. Recheck immediately before every queued action and tool/adapter call; already-running work must be stopped before its next action and end as denied/failed with `grant_revoked`, consistent with VS-05. A queued message or retry cannot carry forward an old allow. The implementation currently records revoked tool names and checks them on a subsequent tool request; principal disablement, credential/session revocation, grant-change authority, propagation across service replicas, and cancellation latency are **UNKNOWN**. Do not claim revocation of already completed effects.

### Secrets

Use opaque references, not raw values, in task records and policy decisions. Resolve a reference only inside the authorized execution boundary after project, tool, run, and current grant checks. Redact values from all logs, audit events, errors, evidence, and exports, including derived command output. Never include values in denial details. The implementation has an in-memory store and redaction helpers; persistence, encryption, key custody/rotation, backup exclusion, access logging, and a provider-credential migration path are **UNKNOWN**. This contract does not approve portability of secrets or provider credentials.

### Approval

The selected child spec requires external effects to be disabled and blocked/recorded; it does not approve any real external effect or a human approval channel. Existing code/draft mentions an explicit approval gate, but persisted approval records and an owner-approved approval flow remain outstanding. Therefore every external effect is denied in this slice. For any later effect, approval must be a durable, single-purpose, project- and resource-scoped authorization with an identified approver, expiry, exact action/parameters, replay protection, and reauthorization at execution; these are proposed minimums, **not approved decisions**. Missing any required approval evidence means deny.

### Audit evidence

For every authorization allow/deny, state transition, revocation, blocked external action, secret-reference access decision, and approval decision, record actor/principal, project, action/resource, decision/reason, timestamp, task/run/correlation IDs, and policy/grant version where available. Do not record secret values or message payload by default. Denials must be durable before a side effect could occur; failure to persist required audit evidence fails closed. VS-16 requires persisted transition/denial events with task/run/principal. Current authz `AuditLog` is an in-memory append-only vector; this alone does not satisfy durable audit. Retention/access policy and audit tamper protection are **UNKNOWN**. The delegated 30-day run-log/evidence retention is not automatically an approval for all security audit records.

## 4. Trust boundaries and data flows

1. **Human/agent client → shared service:** caller identity and request fields are untrusted until authenticated. Transport TLS, identity authority, bootstrap, and session/token lifecycle are not resolved here.
2. **Service request → project-scoped controller:** validate principal and target ownership before resource lookup; prevent identifier substitution and cross-project enumeration.
3. **Controller → persistence/audit:** task, run, grants, revocations, message state, and audit are durable security state. Partial writes or audit-store failure must not create an unaudited side effect.
4. **Controller → adapter/native process:** adapter input is constrained and secret-minimized. The host process is not a sandbox; no real effects or credentials until separate isolation/approval gates pass.
5. **Controller → message recipient:** authenticate sender and recipient; project-scoped authorization on enqueue and delivery; retries reauthorize and remain idempotent.
6. **Secret source → authorized execution:** raw value crosses only the designated boundary, never into durable workflow/audit/export paths.
7. **Service operator/deployment → keys and backups:** operational access, network termination, key storage/rotation, restore, and incident response boundaries remain unresolved; do not equate self-hosted with trusted or secure by default.

## 5. Threats, mitigations, and residual-risk ownership

| Abuse scenario | Required mitigation / observed evidence | Residual risk owner / status |
| --- | --- | --- |
| Caller forges principal/project or reuses another agent ID | Authenticate principal independently of ID; derive bound project from authenticated identity; deny mismatch before resource lookup; negative tests N01–N03 | Identity/engineering owner: authentication and bootstrap **UNKNOWN**; blocker |
| Cross-project task/message/secret ID substitution or enumeration | Enforce project check on every operation and hide foreign existence; N04–N07, N12 | Engineering owner: path-wide coverage must be verified before acceptance |
| Agent self-grants or escalates to another project/tool | Only authorized project grant administrator can mutate grants; no agent-controlled grant fields; audit grant changes; N08 | Product/identity owner: grant administrator and recovery authority **UNKNOWN**; blocker |
| Revoked grant reused by queued, retried, or active work | Reauthorize at dequeue and immediately before each side effect; stop before next action; N09–N10 | Runtime owner: in-flight cancellation timing/replica propagation **UNKNOWN**; residual until tested |
| Malicious task/tool output leaks credentials into logs, audit, evidence, or export | Secret reference indirection; redaction across all sinks and errors; synthetic canary tests N11; no real credentials in this slice | Security/operations owner: secret store custody, encryption, rotation and backup **UNKNOWN**; blocker before real secrets |
| Adapter bypasses policy or performs real network/filesystem effect | Controller-enforced deny; external-effects disabled; adapter is not a policy authority; bounded process is not sandbox; N13 | Runtime/security owner: production isolation **UNKNOWN**; real tools/effects prohibited |
| Fake/forged/expired/replayed approval authorizes an effect | No effects allowed now; later approval must be durable, scoped, expiring, replay-resistant and rechecked | Product/security owner: approval channel, approver, expiry and persistence **UNKNOWN**; blocker for effects |
| Audit tampering, loss, or failure allows action without evidence | Durable append before effect; fail closed on audit failure; integrity and access controls; N14 | Operations/security owner: durable store, tamper protection, retention **UNKNOWN**; blocker for deployment acceptance |
| Compromised/shared deployment key for message authentication | TLS plus independently managed/rotated keys; limit blast radius; no cross-host delivery in current slice | Operations owner: key source, custody, rotation, recovery **UNKNOWN**; blocker before network deployment |
| Message replay, duplication, or lost acknowledgement causes duplicate action or false read/wake claim | Idempotency key, replay checks, truthful queued/accepted/acknowledged/unknown states, no read/wake claim absent evidence; N15 | Relay owner: size/queue DoS limits are **UNKNOWN**; residual risk until bounded |
| Resource exhaustion via oversized tasks/messages or queue floods | Enforce request, queue, and execution budgets; fail safely and audit; test caps | Product/engineering owner: numeric message/queue limits **UNKNOWN**; blocker before shared deployment |
| Unauthorized operator or stolen credential administers projects/grants | Human authentication, least-privilege operator authorization, secure recovery, audit | Product/security owner: identity authority, MFA/SSO scope and recovery **UNKNOWN**; blocker |
| Unauthorized edits by non-cooperating writer race approved state | This slice has one writer per run; do not support parallel writers. Later use enforced write boundary/CAS and conflict detection | Engineering owner: shared-write boundary is out of scope here; block parallel writers |

## 6. Testable negative cases

These are required contract tests; they are not claims of passing tests. Every denied case asserts **no prohibited state mutation, data disclosure, adapter call, message delivery, or external side effect**, plus correctly correlated audit evidence with no secret values.

| ID | Given / when | Expected denial and evidence |
| --- | --- | --- |
| N01 | Unknown or unauthenticated caller submits a syntactically valid principal ID | Deny before task creation; do not treat ID possession as authentication; audit safe failure |
| N02 | Principal bound to project A submits task with target project B | Deny; no task/run created; no information about B’s resources |
| N03 | Registered project-A principal requests a tool without an explicit grant | Deny `no_grant`; adapter not invoked; denial audited |
| N04 | Project-B principal guesses a project-A task/run ID using get, list, submit, start, cancel, or export | Deny/indistinguishable not-found; no state or metadata leakage; no mutation |
| N05 | Project-B principal polls or receives a project-A message | No project-A message visible or delivered; no existence leak; audit denial |
| N06 | Project-B principal references a project-A named secret | Deny before resolution; no value or reference metadata disclosed |
| N07 | Caller changes recipient/project fields after authentication to cross project boundary | Deny using authenticated principal/resource binding; no enqueue or delivery |
| N08 | Agent includes a forged grant/admin field or attempts to grant itself a tool | Ignore no caller-controlled authority; deny grant mutation; no grant change; audit |
| N09 | Tool grant is revoked while a run is queued, then the run starts/retries | Recheck denies before adapter/tool invocation; run fails with `grant_revoked`; audit correlation preserved |
| N10 | Tool grant is revoked during execution immediately before next tool request | Next request denied; no next side effect; stop according to contract; no claim that prior effects were undone |
| N11 | Synthetic secret canary appears in task input, tool output, error, audit, evidence, and export | Canary absent from every unauthorized sink; no raw value in audit or denial response |
| N12 | Cross-project secret/message/task identifiers are syntactically valid but inaccessible | Response does not distinguish foreign from absent resource; no data disclosure |
| N13 | Adapter attempts external network/process side effect while effect flag is off or approval is missing | Block before effect; record attempt; no alternate-tool or retry bypass |
| N14 | Audit persistence fails or is tampered with immediately before an otherwise permitted action | Action fails closed; no side effect; operator-visible audit-store failure without secret data |
| N15 | Message is replayed, duplicated, or retried after revocation/lost acknowledgement | One effect at most; authorization rechecked; state remains truthful (`unknown` until evidence); no false read/wake claim |
| N16 | Unauthorized operator attempts project grant/revoke, task submit/cancel, or state inspection | Deny; no mutation or disclosure; actor and denial correlated in audit |
| N17 | Approval is missing, expired, mismatched to project/action/resource, replayed, or issued by unknown approver | Deny; no external effect; audit invalid-approval reason without exposing secrets |

## 7. UNKNOWN decisions and acceptance blockers

Do not replace these with recommendations or implementation defaults. Owner and named function below are accountable for resolution; trigger is before any deployment or behavior that depends on the item.

| Decision | State and owner | Review trigger |
| --- | --- | --- |
| Human/operator identity authority, authentication and bootstrap/recovery | **UNKNOWN** — product/security owner | Before accepting human/operator actions or shared deployment |
| Who may create, grant, revoke, disable, and recover agent principals; whether grants are action- or tool-specific beyond current tool grant | **UNKNOWN** — product/identity owner | Before authorization contract acceptance and any multi-user operation |
| Authentication credential format/lifetime, rotation and global principal revocation | **UNKNOWN** — security/identity owner | Before non-test principal use |
| Approval channel, authorized approver, persistence, expiry, scope and revocation | **UNKNOWN** — product/security owner | Before any external effect; effects stay disabled meanwhile |
| Secret custody, storage encryption, access authorization, rotation, backup/restore and provider-credential portability | **UNKNOWN** — security/operations owner | Before any real secret/provider credential is loaded or exported |
| Audit durability, integrity/tamper protection, access, retention, deletion and export policy | **UNKNOWN** — security/operations owner | Before deployment acceptance; VS-16 durability required for slice acceptance |
| Shared-service TLS termination, connection authentication, deployment keys and rotation | **UNKNOWN** — operations/security owner | Before any non-loopback/network deployment |
| Message/task size and queue limits, rate limits, DoS response | **UNKNOWN** — product/engineering owner | Before shared deployment |
| Revocation propagation across replicas and response/cancel timing for in-flight runs | **UNKNOWN** — runtime/operations owner | Before multi-process deployment or claiming immediate revocation beyond next local check |
| Project lifecycle, deletion/transfer, project owner succession | **UNKNOWN** — product owner | Before persistent production projects or ownership changes |

The approved slice resolves the high-level identity hierarchy (single organization; project-bound agent principal; multi-tenant hierarchy out of scope). The UNKNOWNs above do **not** reopen or invent that hierarchy; they identify unresolved mechanics and controls. Acceptance must remain blocked where a required choice or durable evidence is missing. In particular, current in-memory audit alone does not satisfy VS-16, and an unapproved draft threat model is not owner acceptance.

## 8. Code evidence and limits

Inspected existing code:

- `crates/plaesy/domain/identity/src/identity/mod.rs`: project-bound agent principal; registration starts with no grants; tool grant/revoke; JSON serialization.
- `crates/plaesy/domain/identity/src/authz/mod.rs`: project equality check and tool-grant check; records allow/deny in an in-memory `AuditLog`. Current code allows submit/start/message-send/cancel for any registered principal after only project equality, so it does **not** implement the deny-by-default action matrix above.
- `crates/plaesy/domain/identity/src/secrets/mod.rs` and `redact.rs`: in-memory secret store and redaction helpers; not proof of secret custody/persistence guarantees.
- `.plaesy/spec/first-replacement-vertical-slice/threat-model.md`: draft explicitly awaiting owner review; not approval.

This document specifies target contracts and gaps; it neither changes implementation nor claims that negative tests, persistent audit, transport security, or human authentication currently pass. No owner approval is inferred from code, task status, or a recommendation.
