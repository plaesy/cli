# First replacement vertical slice

**Status:** adopted for implementation planning; production release remains gated.
**Decision date:** 2026-12-10
**Decision owner:** repository owner, delegated to the implementation session.

## Decision

Build the first end-to-end vertical slice around the existing web tenancy/control-plane workflow:

- CLI server and versioned HTTP API are the service boundary.
- SQLite is the persistent local-development backend.
- PostgreSQL is the shared/production backend.
- OIDC bearer authentication remains mandatory for authenticated HTTP success paths.
- Tenancy authorization and append-only audit behavior remain domain-owned and backend-neutral.
- External effects remain disabled until the production readiness gate passes.

## Deployment profile for development evidence

Use a single-host, self-hosted development profile:

- loopback HTTP for local development;
- SQLite file under the application data directory for local mode;
- FlyEnv-managed PostgreSQL for integration mode;
- no public network exposure;
- no production credentials or external-effect enablement;
- disposable data and database artifacts for recovery drills.

This profile is not a production approval. Production still requires a separately verified target, secret manager, private network, rollback authority, and release approval.

## Scope order

1. Runtime configuration and persistent tenancy parity.
2. Authenticated HTTP tenancy flow and audit verification.
3. Install, backup, restore, and rollback behavior for the selected local profile.
4. Operator observability and recovery controls.
5. Production readiness evidence without enabling external effects.

## Explicit exclusions

Design-code IR, visual flow editing, incumbent parity, remote relay, OS automation, document authoring, and external work-management adapters remain separate follow-up slices. They must not be silently pulled into this first vertical slice.

## Rationale

This choice uses the already implemented CLI/HTTP/tenancy boundaries, gives local development a fast SQLite path, preserves PostgreSQL production direction, and provides a bounded workflow that can be exercised end to end before expanding product scope.
