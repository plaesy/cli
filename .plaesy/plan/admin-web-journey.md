# Admin web journey: implementation contract

## Scope and precedence

This plan records the owner's explicit request (2026-12-01) to implement the full admin web journey on the isolated `ao/admin-web-journey/root` branch. It supersedes the implementation prohibition in `.plaesy/tasks/doing/high_chore-specify-identity-tenancy-threat-model-and-authorization-contracts/task.md` only for this requested admin journey. It does not waive that task's security requirements, the accepted ADR 0012, default-deny authorization, or tenant isolation. No changes to PR #44, its branch, CI, reviews, or publication are authorized.

## Required user journey

1. First-run page reports bootstrap readiness without exposing whether a secret/token exists. User signs in through a configured external OIDC provider; account creation/credential checks remain entirely at the IdP.
2. An authorized local bootstrap operation creates the first `super_admin` exactly once. Bootstrap is not remotely available before local operator setup; no passwords are stored by Plaesy.
3. Super admin creates organizations (tenant boundary), manages tenant admins/members, then workspaces, roles and projects under ADR 0012's organization > workspace > project hierarchy.
4. Authorized users can manage tenant-scoped tasks; every list/read/write is authenticated, tenant-filtered and default-deny. Logout clears/revokes the app session and returns to sign-in.

## Security and integration contract

- OIDC authorization-code flow with PKCE (S256), `state` and `nonce`; exact redirect URI allowlist; issuer/audience/signature/expiry validation. Never accept an ID token as an API access token.
- Prefer a same-origin backend-for-frontend session using `Secure`, `HttpOnly`, `SameSite=Lax` cookies and CSRF protection. Do not persist access/refresh tokens in localStorage/sessionStorage. If deployment requires a browser bearer token instead, document the threat model and keep it memory-only.
- IdP user registration is delegated; Plaesy neither collects nor stores raw passwords.
- First super-admin bootstrap is local/operator-authorized, one-time and auditable. Public bootstrap endpoint must not let an unauthenticated caller claim the role.
- Keep tenancy queries tenant-scoped and use domain authorization. Never trust tenant IDs supplied by a UI without checking membership and scope.
- OIDC issuer/audience/client ID/redirect URI, API origin, bootstrap availability, and feature support use explicit validated configuration. Missing configuration produces a specific safe setup state, not fake data or simulated success.

## Current evidence and gaps

- ADR 0012 is accepted and implemented in `domain/identity/src/tenancy`, with PostgreSQL persistence and bearer-token-authenticated mutation routes.
- `interface/http/src/auth.rs` verifies externally minted JWT access tokens. It does not initiate OIDC, issue browser sessions, or implement callback/logout.
- Tenancy HTTP routes are mutations plus authorization; there are no authenticated list/detail endpoints for organizations, workspaces, roles, or projects.
- No tenant-scoped task API is registered in this server. The web client is a fixture-backed flow editor and has no admin auth/session layer.
- The active identity task remains in progress; this owner-authorized journey must add tests/evidence rather than mark that task complete or weaken its security requirements.

## Phases and acceptance gates

### Phase 1 — contract + safe live OIDC onboarding vertical slice

- Define configuration and browser callback/session contracts; implement externally hosted IdP sign-in and logout with the security properties above. If a same-origin session issuer cannot be provided, block the UI safely and do not store bearer credentials in web storage.
- Implement local-only, one-time first-super-admin bootstrap and authenticated UI bootstrap state.
- Tests: configuration validation; PKCE/state/nonce and callback rejection cases; bootstrap one-time semantics, authz and audit; no secrets in browser storage; browser journey against a local standards-compliant IdP when feasible.

### Phase 2 — tenant administration

- Add authenticated, authorized list/detail routes for organizations, members, workspaces, projects and roles. Scope every query to `organization_id`; test cross-tenant denial.
- Connect UI flows for tenant creation, members, workspaces, projects and role assignment to those real routes. Show empty/error/loading states from actual API responses.

### Phase 3 — tasks and session lifecycle

- Specify/implement tenant-scoped task persistence and CRUD/list APIs, authorization/audit and migration tests. Bind tasks to organization and appropriate project/workspace scope.
- Complete member/role editing and logout/session-expiry/revocation UX; browser tests cover the full journey.

## Current implementation checkpoint

- Added a standalone `admin` web example and page. It intentionally exposes no password/token input or fake login; it states that IdP registration is delegated, browser OIDC callback/session/logout are missing, first-super-admin bootstrap needs local/operator setup, and tenant-read/task APIs are absent.
- Added browser HTTP mutation transport that attaches an externally issued bearer token only to the outgoing Authorization header and never persists it. This transport is not yet connected to a browser auth/session provider; do not treat it as a sign-in journey.
- Added request builders/tests for existing tenancy mutation routes: bootstrap, org create/member, workspace create/member/role, project create/member. Dynamic path segments are percent-encoded.
- Not implemented: OIDC authorization-code + PKCE, callback/token verification, session/logout/revocation, bootstrap readiness API, tenant read/list APIs, task API, or fully interactive CRUD UI. These are the next authorized phases, not completed features.

## Intended validation

Run focused tests first for each changed crate, then relevant scoped clippy/fmt and a web WASM build. Run browser E2E only when a local IdP and app runtime can actually be started. Distinguish source/unit tests, router tests, server wiring, and browser end-to-end evidence; never claim an unavailable IdP/runtime was tested. Do not run workspace-wide gates unless the owner asks.

## Validation results (2026-12-01)

- Passed: `cargo test -p plaesy-interface-client --features web --locked tenancy_requests_use_real_authorized_mutation_routes`.
- Passed: `cargo clippy -p plaesy-interface-client --all-targets --features web --locked -- -D warnings`.
- Passed: `cargo check -p plaesy-interface-client --example admin --features web --locked` on host.
- Blocked: `cargo check ... --target wasm32-unknown-unknown`; target is not installed.
- Not run: browser/IdP end-to-end; Docker is absent and browser OIDC flow is not implemented.
- Next: implement a configured standards-based OIDC code+PKCE flow with a server-side secure session, local-only bootstrap status/operation contract, authorized tenant read routes, then live UI; specify and implement tenant-scoped task APIs before task UI.
- No commit, push, PR, CI, or review operations.

The owner request explicitly authorizes continuation on the isolated branch despite the older in-progress task's blanket prohibition. It does not authorize weakening that task's security requirements; coordinate its final completion separately.

## Branch validation

Do not run workspace-wide gates unless the owner asks.

## Intended validation details

After each phase, run targeted tests, scoped clippy/fmt, and a web WASM build when the target is available. Browser E2E requires a runnable local IdP and server. Clearly distinguish compilation and unit/router checks from actual end-to-end proof.

## Current known gaps (source-level)

Backend read/task contract work is required before the full journey can honestly be called complete. Browser auth/session must use OIDC authorization-code + PKCE and never local password storage; do not expose a raw token entry screen as a substitute.

## Contract acceptance

All writes and reads must be authenticated and authorized server-side, tenant-scoped, default-deny, and tested for cross-tenant denial. One-time bootstrap must be locally/operator-authorized and auditable. External IdP owns signup/password lifecycle. Logout must clear/revoke the app session.

## Checkpoint scope

Keep changes on `ao/admin-web-journey/root` only. Never touch PR #44's worktree, branch, CI, review, or publication actions.

## Original intended validation

Run relevant scoped crate tests and clippy, formatting, plus the web target/browser only if prerequisites are available. Avoid full-workspace tests.

## Completion criteria

The required journey is not complete until authenticated first-run bootstrap, OIDC sign-in/callback/session/logout, tenant/member/role CRUD backed by read+write APIs, and tenant-scoped task CRUD/list all work end-to-end against real services. The current page is explicitly an honest onboarding/status surface, not completion.

## Assumptions

This work assumes a standards-compliant externally hosted or self-hosted OIDC provider and no Plaesy-managed user passwords. A live provider can be self-hosted in a suitable runtime, but this environment currently has no Docker executable. No managed IdP credentials are assumed.

## Plan update rule

Update this file when API evidence or verified runtime capability changes the phases; do not silently classify unsupported features as complete.

## Authored in this isolated worktree

All implementation and plan edits stay in `cli-72` on `ao/admin-web-journey/root`; no changes are made to PR #44.

## Current delivery note

This checkpoint supplies the durable contract and a runnable UI shell plus real route-construction/authenticated-transport groundwork. Further implementation must continue from the endpoint/security gaps above; do not stop at the status page if safe backend/API work is available.

## Task supersession note

The explicit owner request authorizes implementation beyond the prior task's no-auth scope. Keep that task's threat-model requirements active and do not mark it complete unless its own acceptance checks pass.

## Remaining milestone

Implement the server-side session/OIDC contract, bootstrap status, read routes, task domain/API and UI workflows in ordered, tested slices. Browser verification must exercise real IdP login and API-backed actions when runtime prerequisites are available.

## Security reminder

Never log tokens, put them in URLs, or persist them in browser storage. All dynamic tenant scopes must be authorized by the server from verified identity and stored membership, not trusted from the client.

## API gaps are in scope

Missing routes and domain contracts are part of the requested work, not a reason to avoid implementation. Prioritize small tested slices and keep reporting honest when a given phase cannot run end-to-end.

## Progress

Contract + first runnable admin status slice and route builders implemented; auth, backend reads/tasks, and full browser integration remain.

- Read-only `GET /v1/tenancy/orgs` (per-caller scope, no member lists) and its client decoder and org list on the admin page.
- Fail-closed OIDC settings check (`PLAESY_ADMIN_OIDC_*`): missing, partial, or malformed settings show a specific state. A valid set still offers no sign-in; the code-flow, callback, and session are not implemented.
- Read-only member, workspace, and project lists (`GET /v1/tenancy/orgs/{org}/members`, `.../orgs/{org}/workspaces`, `/v1/tenancy/workspaces/{ws}/projects`) are implemented. Member visibility follows the owner decision below. Workspaces and projects are visible to any member of the tenant; that part is still the proposal above, pending domain-owner confirmation. Detail routes are not implemented.
- Client: the admin page has a "Show members" action per organization, backed by a strict decoder and the member-list route. It stays disabled without a session, so it shows no data yet.

## Owner decisions (revocable)

- **2026-12-01, members visibility:** every member of an organization may see the full member list of that organization, and a super admin may see it too. Callers outside the organization get `404 unknown_scope`, the same as for a missing organization. This decision is revocable: the owner may narrow or revoke it. A change must update `Tenancy::org_members_visible_to`, the HTTP route, and its tests together.
- **2026-12-01, browser token source: option A, backend-for-frontend, same origin (revocable).** The server runs the OIDC authorization code flow with PKCE as a confidential client and keeps the tokens. The browser holds only a session cookie and a CSRF token sent in `X-Plaesy-Csrf`. Logout revokes the session on the server. Option B (memory-only public-client PKCE in the browser) is not chosen. Option C (manual token entry) stays rejected. The cookie attributes stated here are superseded by the 2026-12-02 decision below.
- **2026-12-02, host layout and cookie (owner decision, revocable).**
  - `plaesy.mahbubzulkarnain.com`: the admin UI and the BFF, at the root. There is no `/web` path. The `/web` and `/api` routes described before are removed from the plan.
  - `api.plaesy.mahbubzulkarnain.com`: the API, bearer tokens only.
  - `mcp.plaesy.mahbubzulkarnain.com`: the MCP endpoint, bearer tokens only.
  - The UI calls only the BFF. The BFF forwards requests to the API. The browser never calls the API or MCP host directly, so no CORS is needed for them.
  - Session cookie: name `__Host-plaesy_session`; `Path=/`; `SameSite=Strict`; `Secure`; `HttpOnly`; no `Domain` attribute, so the cookie is host-only on `plaesy.mahbubzulkarnain.com` and is not sent to the `api.` or `mcp.` hosts.
  - The API and the MCP endpoint must reject cookie authentication. They accept only `Authorization: Bearer` tokens.
  - Redirect URI unchanged: `https://plaesy.mahbubzulkarnain.com/auth/callback`.

- **2026-12-02, in-process API proxy (owner decision, revocable).** For now the BFF forwards `/bff/api/*` to the API router in the same process, not over the network. The forwarded requests carry the session's access token as the bearer, and only an allowlist of tenancy routes is forwarded. No DNS record, Caddy route, or server setting is added for `api.plaesy.mahbubzulkarnain.com` yet. That host is still reserved for bearer-only external clients, and the in-process proxy stays. This decision is revocable: a later owner decision may move the proxy to HTTP against `api.`. The move needs a server setting and an explicit owner decision at that time, and the allowlist and CSRF rules move with it.

## BFF framework status (not enabled)

- Implemented in `interface/http/src/bff.rs`, with tests against a fake issuer and test keys (`bff_test.rs`). These tests do not show that a real login works.
- Not implemented: the token-endpoint HTTP adapter (`TokenEndpoint`), OIDC discovery, and the production wiring in `interface/cli/src/cli/server.rs` (which sets `bff: None`).
- Sessions are in process memory. A restart or a second instance logs everyone out or fails to recognize sessions.
- **Aligned with the 2026-12-02 decision in code** (`server.rs` still sets `bff: None`, so none of this is live):
  - The session cookie is `__Host-plaesy_session`, with `Path=/`, `Secure`, `HttpOnly`, `SameSite=Strict`, and no `Domain` (`bff.rs`, commit `d86543f7`).
  - API routes accept only `Authorization: Bearer`. A cookie alone gets `401` with `WWW-Authenticate` (`tenancy.rs` `actor()`, commit `390e7f2a`). The CSRF guard wraps only the BFF routes. `/auth/logout` still needs the `X-Plaesy-Csrf` header.
  - The MCP endpoint is not in this crate; no cookie is read in any other crate, so there was nothing to remove there.
- **Still open, not decided by the owner:**
  - Token forwarding: implemented in-process (see the 2026-12-02 in-process proxy decision). The session's access token is the bearer. Still open: whether the Keycloak access token carries audience `plaesy-api` (needs an audience mapping), since the API rejects tokens with another audience.
  - Host separation: nothing stops the BFF routes from being reached on the `api.` or `mcp.` hosts. Whether the deployment must refuse `/auth/*` on those hosts is not decided.

### Values the owner must fill

Hosts (final, from the owner, 2026-12-02): UI and BFF `plaesy.mahbubzulkarnain.com`, API `api.plaesy.mahbubzulkarnain.com`, MCP `mcp.plaesy.mahbubzulkarnain.com`. The browser talks only to the UI host.

Keycloak realm: the server worker is still choosing it.

1. Issuer URL: `https://auth.mahbubzulkarnain.com/realms/<realm>`. `<realm>` is **UNKNOWN** until the realm is confirmed. `PLAESY_OIDC_ISSUER` is already used for API token checks; it must be the same value.
2. Client ID for the admin client (proposed `PLAESY_OIDC_CLIENT_ID`). **UNKNOWN.** The ID token `aud` must equal it.
3. Client secret for the confidential client (proposed `PLAESY_OIDC_CLIENT_SECRET`). **UNKNOWN.** Never logged, never sent to the browser. Do not write it into the repo.
4. Redirect URI, fixed by the orchestrator: `https://plaesy.mahbubzulkarnain.com/auth/callback`. It must be registered exactly at the Keycloak client. Redirect URIs are exact-match, so a trailing slash or other variation fails.
5. Authorization endpoint (proposed `PLAESY_OIDC_AUTHORIZATION_ENDPOINT`), usually `https://auth.mahbubzulkarnain.com/realms/<realm>/protocol/openid-connect/auth`. The realm is **UNKNOWN**, so the value is too. The token endpoint comes from the discovery document (`.../.well-known/openid-configuration`) once the realm is set.
6. Audience. `PLAESY_OIDC_AUDIENCE` is used for API access tokens. The BFF checks the ID token against the client ID, as OIDC requires. The owner should confirm this split.
7. Session lifetime (`session_ttl`, at most 24 hours). No value is chosen yet.
8. Same-origin hosting: the UI and BFF share `plaesy.mahbubzulkarnain.com`. The reverse proxy must route `api.` and `mcp.` hosts to their backends and must not route BFF paths on those hosts. The cookie is host-only and `Secure`, which the `__Host-` prefix requires.

Resolved by the 2026-12-02 layout: the `/api` and `/mcp` path questions are closed (there are no such paths; the API and MCP have their own hosts). The cookie is host-only, so the browser does not send it to the `api.` or `mcp.` hosts.

Still open: the forwarded token and the audience mapping (see the code gaps above), and the realm, client ID, and client secret.

## Validation rerun reminder

Re-run focused client tests/clippy after any follow-up edit and inspect `git diff --check` before reporting.

## Environment note

The local environment currently reports `docker: command not found`; no IdP E2E can be claimed unless an alternate real runtime becomes available.

## Phase 2 decision

Read-route implementation is gated on an explicit domain authorization/visibility contract. Initial safe domain query implemented: `Tenancy::list_orgs(actor)` exposes all organizations only to super admins and otherwise returns only the actor's memberships. This does not authorize exposing the full snapshot or other entity lists. `TenancyStorage::load()` returns the full mutable model and current HTTP `run()` always saves, including denied operations. Do not expose the snapshot through GET handlers or treat a full-state load as safe scoped reads.

Next API slice: implement a dedicated read transaction which loads state without saving, then expose only `GET /v1/tenancy/orgs` with the domain-scoped list and minimal `{id}` DTO, bearer authentication, and tests for unauthenticated rejection plus cross-tenant exclusion. Defer members/workspaces/projects lists until equivalent domain query methods and visibility rules exist.

The following policy for other read routes is a proposal requiring domain-owner confirmation; do not treat it as approved implementation contract yet:

- Org membership/admin boundaries and owner/member detail visibility need explicit decision.
- Workspaces/projects must derive org scope from stored relations, not client query parameters.
- Responses must be purpose-built DTOs, excluding agents, grants, pending transfers, audit, and unrelated tenant data.
- Lists need stable ordering and bounded pagination; cursor semantics must match persistence.
- Guessed out-of-scope IDs should not disclose existence; tests must assert cross-tenant denial and response-body non-leakage.

Task APIs remain gated on tenant-scoped persistence and authorization.

### Initial domain query evidence

`Tenancy::list_orgs(actor)` and its unit test establish super-admin all-org visibility, regular-member visibility, and empty result for a registered non-member. This does not prove HTTP exposure; route/auth tests remain required.
Proposed exact API contract for owner/domain approval before implementation:

- `GET /v1/tenancy/orgs`: super admins receive all organizations; ordinary users receive only organizations where they are members.
- `GET /v1/tenancy/orgs/{org}` and `/members`: require super-admin or membership in that organization; otherwise return indistinguishable `404` for nonexistent and out-of-scope IDs. Members list exposes user IDs and org roles only to tenant admins/super admins; ordinary members can read their own membership only.
- `GET /v1/tenancy/orgs/{org}/workspaces`: require org membership (or super-admin); return only workspaces under that org.
- `GET /v1/tenancy/workspaces/{ws}`: require org membership; `/members` and `/roles` require workspace owner, tenant admin, or super-admin (matching existing mutation management policy).
- `GET /v1/tenancy/workspaces/{ws}/projects`: require org membership and derive org from stored workspace relation; never accept org scope from query parameters.
- `GET /v1/tenancy/projects/{project}` and `/members`: require workspace membership; project-member details restricted to workspace admins or project owner unless domain policy explicitly grants broader visibility.
- Read methods return immutable, purpose-specific DTOs; never serialize `Snapshot`, agent secrets/grants, pending transfers, audit, or unrelated tenant data. Reads do not call `save()` and do not append audit unless an approved read-audit policy requires it.
- Lists use deterministic ordering and bounded pagination (`limit` default 50, maximum 100; opaque cursor contract to be specified with persistence implementation). Cross-tenant/unknown scopes return the same not-found response; tests cover guessed IDs for org/workspace/project and no leakage in response bodies.

Until this contract is approved and implemented in domain/storage, do not add GET handlers or UI read calls. Task API remains gated on tenant-scoped persistence and authorization.

## Phase 3 decision

Task APIs require persisted task ownership scope, migrations, audit, and policy tests; do not build tasks only in client memory.

## Phase 1 decision

Do not hand-roll OAuth/OIDC cryptography or exchange a user-pasted bearer token. Use a standards-compliant OIDC client integration and secure same-origin session, or leave the login state blocked with explicit configuration instructions.

## No publication

This task is local-only; no commit, push, or PR publication is authorized.

## Confirmed route source

The route list was checked directly in `crates/plaesy/interface/http/src/tenancy.rs`; builders must stay synchronized with that router and its payloads.

## Current branch

`ao/admin-web-journey/root` at `17e0563aa57c96dcac8115ce0f3e46221d35e094` before local edits; branch identity must be rechecked before further changes.

## Browser limitation

A host `cargo check` validates the new example's Rust compilation only; it does not prove browser runtime behavior.

## Account lifecycle

Account creation is delegated to the configured IdP; Plaesy only creates tenant membership/roles after verified authentication and authorization.

## Bootstrap lifecycle

Only a locally/operator-authorized one-time bootstrap can establish the first super-admin; UI must not imply self-service privilege escalation.

## Read route requirement

For each tenant list/detail route, enforce authorization in domain/service layer and test unrelated tenant access is denied even when IDs are guessed.

## Logout lifecycle

Logout must terminate the server session (and revoke refresh/session material when supported), clear cookie client-side, and return to the IdP/app sign-in state.

## Acceptance evidence

A successful full journey requires observed API-backed state changes and browser-visible updated state, not merely compilation or route-builder tests.

## Configuration

Validate issuer, audience/client identifier, redirect URI and API origin as deployment configuration; absent or invalid config must fail closed with an actionable safe message.

## Further work is expected

Do not treat this checkpoint as the end of the owner's requested feature; continue implementation on this branch in subsequent turns until the full journey works or a concrete safety/runtime barrier is reached.
