# Decision: Data Portability and Source Migration Contract v1

Date: 2026-12-09
Status: **conditional design decision; not production approval**

## Decision

Use [`data-portability-source-migration-v1.md`](../contracts/data-portability-source-migration-v1.md)
as the canonical design and synthetic-test boundary for source export/import
work. Use its synthetic fixture until an owner approves a concrete source,
source version, first workflow, and deployment profile.

## Ratified within this design slice

- Source identity is the full `(source, version, scope, type, id)` tuple.
- Email, display name, title, timestamps, and record order are not implicit
  identity or conflict-resolution keys.
- Checksums use canonical UTF-8 JSON/JSONL bytes and SHA-256.
- Referential-integrity failures, checksum mismatches, identity collisions,
  conflicting duplicates, and error-severity losses block apply by default.
- Exact duplicates are collapsed deterministically and reported.
- Dry-run performs validation and reporting without target or source mutation.
- Apply requires the exact dry-run inputs and a staged/journaled target write.
- Rollback restores the target from a verified journal or backup and never
  mutates the source.
- Unsupported fields/entities are reported as explicit losses; no silent drop is
  permitted.
- Unknown source/workflow scope permits planning and dry-run only, not apply or
  compatibility claims.

## Not decided

The following remain **UNKNOWN** and block production use:

- concrete source product/version and adapter;
- complete entity and field scope for the selected workflow;
- source consistency, pagination, retention, deletion, and attachment behavior;
- target transaction, backup, restore, and journal implementation;
- conflict/merge, loss-threshold, and data-retention policies;
- production performance, downtime, retry, and support thresholds;
- compensation for external workflow side effects;
- any parity or compatibility claim against an incumbent.

## Evidence

- The contract links to the existing project/task/run/artifact/event contract for
  stable identifiers, evidence references, SHA-256 artifacts, and fail-closed
  unknown external outcomes.
- The synthetic fixture contains checksummed projects/tasks, an exact duplicate,
  a same-key payload conflict, an identity collision, a dangling relation, and an
  unsupported field.
- No source-specific adapter or migration implementation was changed or claimed
  by this decision.

## Consequence

Contract and fixture tests may be authored now. A production import, source
mutation, cutover, or compatibility statement requires a follow-up decision with
source evidence and executable adapter/reconciliation results.
