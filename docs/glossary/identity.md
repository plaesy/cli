# Identity and Access

This package contains related but distinct identity, user authentication, tenancy, authorization, provenance, and secret-handling models. Terms below state their local scope; similarly named roles and identifiers are not interchangeable.

## Principals and users

**Principal**:
An agent identity bound to one project, with tool grants, revoked grants, and optionally one project-level role.
_Avoid_: local user

**Principal role**:
The project-bound `Owner` or `Operator` role assigned to an agent principal. An Owner can manage roles; both roles can start and cancel project runs.
_Avoid_: user role; tenancy role; portfolio role

**Local user**:
A locally managed account with a display name, user role, and salted digest record for API-key authentication. The raw key is not stored.
_Avoid_: agent principal

**User role**:
A local-user access level: Viewer, Operator, or Admin. Higher variants include permissions of lower variants.
_Avoid_: principal role; organization role; portfolio role

**API key**:
A high-entropy credential used to authenticate a local user. The raw key is returned to the caller at creation and not stored; the user record holds a salted digest.

## Tenancy and authorization

**Authorization decision**:
An allow or deny result for an agent principal's action in a project. The decision is recorded in the audit log with its reason, including denials.
_Avoid_: authentication result

**Tenant**:
An organization-level boundary in the tenancy model. A user may belong to multiple tenants; each tenant controls feature availability.
_Avoid_: workspace; project

**Workspace**:
A level in the tenancy hierarchy between tenant and project.
_Avoid_: tenant; project

**Tenant project**:
A project record within the tenant/workspace hierarchy, with project-level authorization inputs.
_Avoid_: portfolio project; workflow project

**Tenant role**:
A role definition assigning default and per-feature access levels. Effective feature access combines project and workspace roles; disabled features deny access.
_Avoid_: user role; principal role

**Access level**:
One of None, View, Edit, or Full for a feature. Unspecified access defaults to None.
_Avoid_: role (the role supplies levels)

## Knowledge trust

**Knowledge item**:
An item whose source, ingestion, scanner result, trust, review history, and scope are tracked by provenance rules.
_Avoid_: memory note (memory indexes vault notes independently)

**Provenance**:
Recorded origin and lineage of a knowledge item, including source, ingestion, scan, trust, review history, inputs, aliases, and access scope.
_Avoid_: citation (a retrieval citation points to a source location)

**Trust state**:
The provenance model's ordered state for a knowledge item: Denied, Quarantined, Pending, Accepted, or Owner. A source's declared trust does not set this state.
_Avoid_: access level

**Review decision**:
An Accept or Reject decision recorded in a knowledge item's review lineage.
_Avoid_: trust state

## Secrets

**Secret reference**:
A name by which a task refers to a secret; the raw value remains in the secret store.
_Avoid_: secret value

**Redaction**:
Replacement of stored secret values and recognized sensitive patterns before text is written to events, logs, or exports.
_Avoid_: secret resolution
