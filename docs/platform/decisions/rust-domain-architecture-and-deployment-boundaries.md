# Rust Domain Architecture and Deployment Boundaries

Status: proposed; owner approval is `UNKNOWN`.

Date: 2026-12-10

## Evidence baseline

This document records the boundary that is supported by the current checkout. It does not claim that the product owner approved the workflow, runtime, deployment profile, UI/platform exception, or tenant boundary.

- `AGENTS.md` places shared primitives in `kernel`, transport-neutral types in `dto`, application composition in `service`, business rules in `domain`, outbound I/O in `adapter`, inbound surfaces in `interface`, and tooling in `support`.
- `AGENTS.md` states that domain crates must not reach `tokio`, `axum`, `rusqlite`, `ureq`, `notify`, `ort`, `usearch`, `keyring`, `reqwest`, or `hyper`.
- `crates/plaesy/plaesy/tests/architecture_test.rs` checks the package layout, virtual workspace, and transitive I/O restrictions with `cargo metadata`.
- Existing domain manifests show domain crates using only other domain crates and/or `plaesy-kernel`; no domain manifest declares the prohibited I/O dependencies.
- `docs/platform/decisions/project-task-run-contract-v1.md` authorizes domain behavior, fake-adapter behavior, persistence contracts, and focused tests, while leaving production side effects, transport/API, retention, encryption, deployment, and SLO policies outside its ratification.
- The replacement platform is described by `AGENTS.md` as in progress and not wired into the `plaesy` binary. No deployment-gate runbook exists in this checkout.

## Boundary model

### Layers

| Layer | Responsibility | Must not own |
| --- | --- | --- |
| `plaesy-kernel` | Small shared primitives and stable low-level helpers | Product workflow policy, transport, storage, or deployment wiring |
| `plaesy-dto` | Transport-neutral input/output data transfer types | Persistence, network clients, UI state, or business-policy decisions |
| `plaesy-domain-*` | Pure business rules, value objects, state transitions, validation, and domain errors | I/O, process control, runtime selection, database access, network access, secrets, UI, or deployment policy |
| `plaesy-service` | Application orchestration across domain crates and ports | Owning transport-specific parsing or outbound implementation details |
| `plaesy-adapter-*` | Outbound integrations, persistence, model providers, runtime execution, filesystem, and external effects | Re-defining domain invariants or bypassing domain ports |
| `plaesy-interface-*` | CLI, HTTP, MCP, WebSocket, ACP, and client-facing input/output adaptation | Duplicated business rules, persistence decisions, or direct replacement of domain invariants |
| `plaesy-support-*` | Development and operational tooling | Becoming an implicit domain dependency |

The exact first workflow composition is `UNKNOWN` pending owner confirmation. The layer rule itself is an evidence-backed architectural proposal, not an owner approval.

### Dependency direction

Allowed normal dependency direction is inward toward stable abstractions:

```text
interface -> service -> domain -> kernel
adapter  -> service/domain ports and kernel
support  -> tooling targets as explicitly needed
```

An interface may depend on adapters only through application wiring or explicitly declared ports. A domain crate may depend on another domain crate when the dependency expresses a stable domain concept, and may depend on `plaesy-kernel` where the current crate contract requires it. A domain crate must not depend on an interface or adapter crate.

### Business-logic rule

Business rules belong in reusable domain code. CLI, HTTP, MCP, WebSocket, ACP, and UI/client layers may parse, authorize at the boundary, map errors, select presentation formats, and invoke application services. They must not duplicate lifecycle rules, validation invariants, retry semantics, authorization policy, or external-effect decisions.

A failing interface test is not evidence that a rule belongs in the interface. Move the rule inward unless the rule is genuinely presentation- or transport-specific.

## Rust-core principles

1. Keep domain crates deterministic and testable without a live service, database, network, model, or OS runtime.
2. Represent invalid states with types and explicit domain errors where practical; do not use panics for expected input or policy failures.
3. Keep external effects behind explicit ports and adapters. The domain can model an effect request and its result, but cannot perform the effect.
4. Preserve stable identifiers, correlation, lifecycle state, and evidence semantics defined by the ratified first-slice contract. Do not infer success from missing external responses.
5. Keep stdout protocols and transport framing in interface crates; diagnostics belong on stderr where the interface contract requires it.
6. Make portability constraints visible in APIs: avoid platform-specific handles, paths, threads, or environment assumptions in domain types.
7. Treat serialization, persistence, transport, and deployment formats as adapter concerns unless a versioned domain contract explicitly requires a transport-neutral representation.
8. Add focused tests at the domain boundary and architecture tests for dependency direction. Do not treat helper tests as proof of deployed or externally reachable behavior.

## Deployment boundary proposal

The following is the safe boundary supported by repository evidence. It is not an approved deployment decision.

- The domain and fake-adapter slice may be developed and tested locally.
- Production external effects remain disabled unless an owner-approved deployment profile explicitly enables them. Existing workflow/runtime documentation requires an explicit deployment setting for external effects; this document does not select that setting.
- A deployment profile must explicitly state runtime, supported operating systems, process/container model, network exposure, secret source, persistence, backup/restore, encryption, retention, observability, rollback, and operator authority before production side effects are enabled.
- Local-only capabilities remain local by default. Network access is not a default consequence of adding a domain or interface crate.
- No shared Relay, multi-tenant boundary, external database, hosted control plane, or public transport is approved by this document.

### Deployment decisions that remain UNKNOWN

| Decision | Current state | Accountable owner | Required before |
| --- | --- | --- | --- |
| First workflow and acceptance scope | `UNKNOWN` | Product owner | Contract freeze for the selected workflow |
| Runtime strategy and supported targets | `UNKNOWN` | Product/engineering owner | Runtime adapter conformance and release packaging |
| Local versus shared deployment | `UNKNOWN` | Product owner | Any shared service or network exposure |
| UI/platform exception and supported UI surface | `APPROVED: UI is in scope; web plus Android and iOS are targets; exact desktop surface/framework remains UNKNOWN` | Product owner | Web/mobile implementation or platform-specific adapter |
| Tenant and identity boundary | `UNKNOWN` | Product/security owner | Multi-user, shared, or remote deployment |
| Database and persistence profile | `UNKNOWN` outside ratified runstore boundary | Product/engineering owner | Production persistence or migration work |
| Network exposure and ingress policy | `UNKNOWN` | Security/operations owner | Any non-loopback listener or remote relay |
| Secret/key management | `UNKNOWN` | Security/operations owner | Production credentials or external effects |
| Backup, restore, retention, encryption, and SLOs | `UNKNOWN` | Operations owner | Production acceptance and operating runbook |
| Rollback and cutover authority | `UNKNOWN` | Product/operations owner | Migration, rollout, or replacement cutover |

## Threat assumptions

- Inputs at every interface are untrusted, including task data, imported files, remote requests, plugin data, and model output.
- A domain crate is not a security boundary by itself; authorization and identity context must be established by the application boundary and enforced by domain policy where applicable.
- External effects can fail, time out, be duplicated, or return an ambiguous outcome. The domain must preserve ambiguity rather than infer success.
- Secrets, credentials, deployment keys, and host capabilities must not enter domain values or logs.
- A local deployment is not automatically trusted when plugins, imported data, or remote interfaces are enabled.
- Availability and durability claims require target-environment evidence; unit tests and in-process route tests are insufficient.

## Portability constraints

- Domain crates must compile without platform-specific runtime or I/O dependencies.
- OS-specific filesystem, process, credential-store, socket, and container behavior belongs in adapters.
- Interface and adapter crates may use platform facilities only behind explicit feature/configuration choices and tests for each supported target.
- The first supported target matrix is `UNKNOWN`; no operating-system, architecture, container, or hosted-service support is approved here.
- A deployment claim requires evidence on the named target, including installation, startup, persistence/recovery, shutdown, and rollback behavior where applicable.

## Preconditions for freezing dependent contracts

Before a dependent implementation contract is treated as frozen, the owner must approve or explicitly reject:

1. the first workflow and scope;
2. runtime and supported target profile;
3. deployment mode and network exposure;
4. UI/platform exception;
5. identity and tenant boundary;
6. persistence, retention, encryption, backup, and rollback policy;
7. production external-effect authorization.

Until then, `UNKNOWN` items are blockers for owner-dependent acceptance and side-effect enablement, not reasons to invent defaults.
