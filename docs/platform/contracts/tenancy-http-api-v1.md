# Tenancy HTTP API contract v1

**Status:** frozen for the current `/v1/tenancy` implementation.

This document freezes the observable HTTP boundary used by web and mobile clients. Clients use
these routes and JSON DTOs; they do not read PostgreSQL, SQLite, adapter snapshots, or database
models. The HTTP interface depends on the tenancy service boundary and receives storage through
`TenancyStorage`.

The contract is intentionally limited to the routes that exist today. It does not define login,
session creation, pairing, token issuance, refresh, or any other authentication endpoint. A client
must obtain a bearer access token from the configured identity system. If the BFF sign-in setup is
disabled, `/auth/*` remains unavailable; that is fail-closed behavior, not an invitation to add an
authentication route here.

## Authentication and common errors

Every `/v1/tenancy/*` request requires `Authorization: Bearer <access-token>`. Cookies are not an
API authentication mechanism.

| Condition | Status | JSON body | Observable behavior |
|---|---:|---|---|
| Missing, forged, or unverifiable bearer token | `401` | `{ "error": "unauthorized" }` | Includes `WWW-Authenticate: Bearer`. |
| Valid token, but caller lacks permission | `403` | `{ "error": "<stable denial code>" }` | The denial code is from the domain contract, not a database error. |
| Caller cannot distinguish a scope without leaking it | `404` | `{ "error": "unknown_scope" }` | Cross-tenant and unknown-scope reads use the same response. |
| Missing or malformed request field | `400` | `{ "error": "<stable validation message>" }` | No persistence operation is attempted. |
| Unknown role or enum value | `400` | `{ "error": "<stable validation message>" }` | Enum values are the documented strings below. |
| Duplicate bootstrap or resource | `409` | `{ "error": "already_exists" }` | The existing resource is not replaced. |
| Body exceeds the interface limit | `413` | `{ "error": "body permintaan terlalu besar" }` | Rejected before the handler reads it. |
| Storage or task failure | `500` | `{ "error": "<server error>" }` | Internal adapter details are not a client contract. |

Authorization is default-deny. A valid token with no tenant membership receives an empty tenant list
from `GET /v1/tenancy/orgs`; it does not receive data from another tenant.

## Stable identifiers and DTOs

All identifiers are opaque domain identifier strings supplied as JSON fields or path segments:
`org`, `workspace`, `project`, `user`, `role`, and `feature`. Clients must treat them as opaque and
must not infer a PostgreSQL key type or query shape from them.

The request DTOs are:

- `POST /bootstrap`: empty JSON body.
- `POST /super-admins`: `{ "user": string }`.
- `POST /orgs`: `{ "id": string, "admin": string }`.
- `POST /orgs/{org}/members`: `{ "user": string, "role": "admin" | "member" }`.
- `PUT /orgs/{org}/features/{feature}`: `{ "status": "active" | "maintenance" | "disabled" }`.
- `POST /workspaces`: `{ "id": string, "org": string }`.
- `PUT /workspaces/{workspace}/roles/{role}`: `{ "default": level, "overrides"?: { feature: level } }`.
- `PUT /workspaces/{workspace}/members/{user}`: `{ "role": string }`.
- `POST /projects`: `{ "id": string, "workspace": string }`.
- `PUT /projects/{project}/members/{user}`: `{ "role": string }`.
- `POST /authorize`: `{ "project": string, "feature": string, "level"?: level }`.

`level` is one of `none`, `view`, `edit`, or `full`; an omitted authorization level means
`view`.

Responses are DTOs, not persistence records:

- Organization list: an array of `{ "id", "your_role": "admin" | "member" | null, "features": { feature: status } }`.
- Member list: an array of `{ "user", "role" }`.
- Workspace list: an array of `{ "id", "org" }`.
- Project list: an array of `{ "id", "workspace" }`.
- Create/update acknowledgements contain only the relevant domain IDs and role/status fields.
- Successful authorization is `{ "allowed": true }`.

No response exposes `Snapshot`, `OrgRecord`, `WorkspaceRecord`, `ProjectRecord`, SQL columns,
PostgreSQL metadata, or audit storage rows.

## Route surface

| Method | Path | Success |
|---|---|---:|
| `POST` | `/v1/tenancy/bootstrap` | `201` |
| `POST` | `/v1/tenancy/super-admins` | `201` |
| `GET` / `POST` | `/v1/tenancy/orgs` | `200` / `201` |
| `GET` / `POST` | `/v1/tenancy/orgs/{org}/members` | `200` / `201` |
| `GET` | `/v1/tenancy/orgs/{org}/workspaces` | `200` |
| `GET` | `/v1/tenancy/workspaces/{workspace}/projects` | `200` |
| `PUT` | `/v1/tenancy/orgs/{org}/features/{feature}` | `200` |
| `POST` | `/v1/tenancy/workspaces` | `201` |
| `PUT` | `/v1/tenancy/workspaces/{workspace}/roles/{role}` | `200` |
| `PUT` | `/v1/tenancy/workspaces/{workspace}/members/{user}` | `200` |
| `POST` | `/v1/tenancy/projects` | `201` |
| `PUT` | `/v1/tenancy/projects/{project}/members/{user}` | `200` |
| `POST` | `/v1/tenancy/authorize` | `200` or `403` |

## Idempotency and audit

The current mutation routes do not advertise an `Idempotency-Key` contract. Clients must not assume
that retrying a mutation is idempotent: a repeated create/bootstrap can return `409 already_exists`.
Callers that need retry semantics must reconcile the response by domain ID rather than retrying
blindly. Adding an idempotency-key store is a separate versioned change.

Authorization decisions are observable through their response and are appended to the tenancy audit
stream by the service, including denied decisions. The HTTP response does not expose audit rows.
A storage adapter must preserve audit entries when saving tenancy state; it must not rewrite or delete
prior entries as part of a normal request. Contract tests exercise this through the in-memory
`TenancyStorage` implementation, without starting PostgreSQL or deploying the service.

## Evidence

The focused contract tests in `crates/plaesy/interface/http/src/tenancy_test.rs` verify:

- bearer-only authentication and the stable `401` challenge;
- exact DTO-shaped organization, member, workspace, and project responses;
- default-deny and cross-tenant `404 unknown_scope` behavior;
- stable `400`, `403`, and `409` error codes;
- body-limit behavior before handler execution; and
- append-only audit growth for authorization decisions using an injected in-memory storage port.

The PostgreSQL runtime baseline remains authoritative for deployment and persistence selection:
`docs/platform/decisions/postgresql-runtime-and-production-baseline.md`.
