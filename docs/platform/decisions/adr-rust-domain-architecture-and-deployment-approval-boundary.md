# ADR: Rust Domain Architecture and Deployment Approval Boundary

- **Status:** Proposed; owner approval is `UNKNOWN`
- **Date:** 2026-12-10
- **Decision owner:** Product owner, with engineering and security review where noted
- **Scope:** Rust domain layering and the approval gate for deployment/external effects

## Context

The repository already documents a layered Rust workspace and enforces part of that layout with `crates/plaesy/plaesy/tests/architecture_test.rs`. The current checkout also contains a ratified first-slice project/task/run contract, but that ratification explicitly excludes production side effects, transport/API freezing, retention, encryption, deployment, and SLO policy.

The task requests an approved boundary, but no owner approval is available in this work session. This ADR therefore records the evidence-backed architecture boundary, distinguishes recommendations from decisions, and leaves owner-dependent deployment choices as `UNKNOWN`.

## Decision

### Proposed architecture decision

Adopt the following as the implementation boundary unless an owner-approved decision supersedes it:

- `kernel` contains shared primitives.
- `dto` contains transport-neutral data types.
- `domain/*` contains pure business rules and domain state transitions.
- `service` composes domain capabilities and application use cases.
- `adapter/*` implements persistence, runtime, model, filesystem, network, process, and other outbound effects.
- `interface/*` adapts inbound CLI, HTTP, MCP, WebSocket, ACP, and client surfaces.
- `support/*` contains tooling and validation support.
- Business logic is not duplicated in UI or other interface layers.
- Domain crates must not reach the repository's prohibited I/O crates: `tokio`, `axum`, `rusqlite`, `ureq`, `notify`, `ort`, `usearch`, `keyring`, `reqwest`, or `hyper`.
- External effects are represented through explicit ports/adapter contracts and are not enabled merely because a domain or interface exists.

This proposal agrees with the existing `AGENTS.md` architecture notes, domain manifests, and executable architecture tests. It does not change source code or claim that the product owner approved it.

### Deployment approval decision

No deployment profile is approved by this ADR. The following remain `UNKNOWN` and block owner-dependent acceptance:

- first workflow and scope;
- local versus shared deployment;
- runtime and supported platform matrix;
- UI/platform exception;
- identity and tenant boundary;
- database/persistence profile beyond the ratified first-slice runstore boundary;
- network exposure and ingress;
- secret and key management;
- backup, restore, retention, encryption, observability, and SLO policy;
- cutover, rollback, and operational authority;
- authorization to enable production external effects.

The safe interim boundary is local development, domain tests, architecture checks, and fake-adapter behavior only. Production side effects remain disabled until these decisions are recorded by the accountable owner.

## Alternatives considered

### Put business rules in CLI/UI handlers

Rejected. It would duplicate rules across CLI, HTTP, MCP, and client surfaces and make non-interface callers diverge. The existing layering guidance explicitly assigns inbound adaptation to `interface/*` and business behavior to reusable domain/application layers.

### Allow domain crates to use runtime and storage crates directly

Rejected. It would make domain behavior non-portable and couple business rules to deployment technology. The executable architecture test checks the transitive I/O prohibition for `plaesy-domain-*` crates.

### Choose a deployment profile now by recommendation

Rejected. A recommendation is not owner approval. The task explicitly forbids choosing runtime, database, deployment, UI/platform exception, or tenant boundaries for the owner. These items remain `UNKNOWN`.

### Freeze a public transport/API as part of this ADR

Rejected. The ratified project/task/run contract explicitly leaves transport/API freezing outside its scope. Transport remains an interface/adapter concern until separately approved.

## Consequences

### Positive

- Domain rules remain reusable across inbound surfaces and testable without live infrastructure.
- Deployment technology can change without relocating business invariants.
- External-effect enablement has an explicit approval gate.
- Architecture violations are detectable through the existing metadata-based test.
- Unknown owner decisions remain visible instead of becoming accidental defaults.

### Negative

- Work that depends on a runtime, shared deployment, tenant boundary, or production side effect cannot be accepted as complete yet.
- Some contracts must remain proposals until owner decisions are recorded.
- Additional adapter and target-environment tests will be required before deployment claims.

## Threat assumptions

- Interface inputs, imported data, plugins, remote calls, and model output are untrusted.
- Domain purity is not equivalent to authorization; identity and authorization context must be established and enforced at the appropriate application/domain boundary.
- External operations may be duplicated, time out, or return ambiguous results; missing responses must not be treated as success.
- Secrets and host capabilities must remain outside domain values and logs.
- Local execution is not automatically trusted when plugins or remote interfaces are enabled.
- In-process tests do not establish deployed reachability, durability, or availability.

## Portability constraints

- Domain crates must not require an OS runtime, network client, database driver, process API, credential store, or platform-specific handle.
- Platform-specific behavior belongs in adapters and must be selected explicitly through configuration/features.
- The supported OS/architecture/container matrix is `UNKNOWN`.
- Deployment claims require evidence on each named target, including installation/startup and relevant persistence, recovery, shutdown, and rollback behavior.

## Prerequisites for dependent contracts

The following are prerequisites before dependent contracts can be treated as deployment-ready or production-side-effect enabling:

1. owner approval of the first workflow and scope;
2. owner approval of runtime and supported targets;
3. owner approval of deployment mode and network exposure;
4. owner approval of the UI/platform exception;
5. owner/security approval of identity and tenant boundaries;
6. owner/operations approval of persistence, retention, encryption, backup, rollback, and SLO policies;
7. explicit authorization for production external effects.

The first-slice domain/fake-adapter contract may proceed only within its already ratified scope. It must not be read as approval of the `UNKNOWN` deployment decisions above.

## Evidence and validation

Focused evidence collected for this ADR:

- `AGENTS.md` architecture and dependency rules were inspected.
- `crates/plaesy/plaesy/tests/architecture_test.rs` was inspected; it checks workspace layout and domain transitive I/O restrictions.
- Domain `Cargo.toml` manifests were inspected; no prohibited I/O crate is directly declared by the domain manifests.
- `docs/platform/decisions/project-task-run-contract-v1.md` was inspected for the ratified scope boundary.
- Markdown validation is required before acceptance. Owner approval and target deployment validation were not available in this session.

## Revisit triggers

Revisit this ADR when the owner records the first workflow/deployment decision, when a domain crate needs an exception to the I/O rule, when a new interface or adapter category is introduced, or before enabling production external effects.
