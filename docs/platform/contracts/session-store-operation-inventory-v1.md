# Session-Store Operation Inventory v1

Status: **inventory complete for the current runtime consumers** (2026-12-09)

This inventory separates the canonical persistence ports. `DocumentStore` is the
session/document store used by ACP runtime consumers. `RunSink` is the canonical
append/recover port for task-run lifecycle events. Evidence and authorization
audit stores remain separate ports and are not silently substituted by either
facade.

## Canonical operations

| Consumer | Canonical port | Operation | Required behavior | Facade status |
|---|---|---|---|---|
| ACP `session/new` | `DocumentStore` | `put(kind, id, document)` | Create `acp.session` record with cwd and empty messages | required |
| ACP `session/load` | `DocumentStore` | `get(kind, id)` | Load one session; missing session is a user-facing not-found error | required |
| ACP `session/prompt` | `DocumentStore` | `get(kind, id)` | Load current session before generating a reply | required |
| ACP `session/prompt` | `DocumentStore` | `put(kind, id, document)` | Persist updated user/assistant message history only after reply succeeds | required |
| ACP document get | `DocumentStore` | `get(kind, id)` | Read one validated JSON document | required |
| ACP document put | `DocumentStore` | `put(kind, id, document)` | Persist one document after validation | required |
| ACP document list | `DocumentStore` | `list(kind)` | Return sorted IDs | required |
| ACP document delete | `DocumentStore` | `delete(kind, id)` | Delete one document and report whether it existed | required |
| Task-run transitions | `RunSink` | `append(payload)` | Append before applying state; durable before return | required |
| Task-run replay/recovery | `RunSink` | `recover()` | Return verified ordered records and torn-tail signal | required |
| Acceptance artifacts | `EvidenceStore` | `put(bytes)` | Store content-addressed bytes and return hash reference | separate port |
| Acceptance artifacts | `EvidenceStore` | `get(reference)` | Re-read and verify hash | separate port |
| Authorization audit | `AuthzAuditLog` | append/recover/query | Preserve authorization decisions across restart | separate port |

## Explicitly unsupported until separately designed

- transactional multi-port commit across session, run, artifact, and audit stores;
- query by project/task/run without a consumer requirement;
- implicit delete or garbage collection of session history;
- external-side-effect reconciliation APIs;
- a facade operation that approximates `RunSink::recover` using a partial
  `DocumentStore::get` result.

Unsupported operations must return a typed failure or remain unavailable. They
must not be emulated by silently dropping records or inventing state.

## Parity requirements

A worker/child facade is compliant only when:

1. every `DocumentStore` operation listed above has the same key validation,
   missing-value semantics, ordering, and error mapping as the canonical port;
2. every `RunSink` operation listed above preserves append-before-apply and
   replay ordering;
3. facade tests compare results against an in-memory canonical implementation;
4. unsupported operations fail closed;
5. session close, execution completion, deferred settlement, and ambiguous
   outcomes remain task-run events, not ad-hoc session document fields.

## Source evidence

- `crates/plaesy/service/src/port/mod.rs`: `DocumentStore::{put,get,list,delete}`
- `crates/plaesy/interface/acp/src/lib.rs`: session and document consumers
- `crates/plaesy/domain/workflow/src/runstore/mod.rs`: `RunSink::{append,recover}`
- `crates/plaesy/support/common/src/evidence/mod.rs`: content-addressed evidence
- `crates/plaesy/adapter/runstore/src/authz_audit.rs`: authorization audit persistence
