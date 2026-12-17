# Data Portability and Source Migration Contract v1

Status: **conditional design contract**. It is testable with the synthetic fixture in
[`fixtures/data-portability-source-migration-v1.json`](fixtures/data-portability-source-migration-v1.json), but it is not an implementation, source adapter, cutover approval, or compatibility claim.

This contract defines the observable boundary for exporting data from a named
source and importing it into a selected Plaesy workflow. It complements the
[first-slice project/task/run contract](project-task-run-artifact-event-v1.md).
The source, workflow, adapter, deployment profile, and production thresholds
remain conditional unless explicitly ratified with evidence.

## 1. Evidence boundary and conditional scope

The contract is based on the repository's existing identity boundary:

- runtime identity uses an opaque internal identifier; email is not an identity
  key;
- stable records and SHA-256 evidence references are required by the first-slice
  contract;
- unsupported behavior is reported rather than silently approximated;
- external side effects remain behind an explicit adapter boundary.

These are design inputs, not evidence that a source adapter or production
migration exists. The following are **UNKNOWN** until a source and workflow are
approved and exercised:

- source product, version, export API/file format, and authentication method;
- selected workflow and its complete entity/field inventory;
- source rate limits, pagination, retention, deletion, and consistency model;
- production volume, performance, downtime, and recovery thresholds;
- whether source-side export includes all historical records and attachments;
- whether source IDs are globally unique or only unique within a source scope;
- production compatibility or parity with any incumbent.

A migration run MUST carry an explicit scope declaration. If any required scope
field is `UNKNOWN`, the run MAY be planned or dry-run, but MUST NOT be applied or
used to claim compatibility.

```json
{
  "contract": "plaesy.data-portability-source-migration",
  "version": 1,
  "source": {
    "kind": "synthetic",
    "name": "fixture-source",
    "version": "unknown-until-approved",
    "scope": "fixture-001"
  },
  "workflow": {
    "id": "workflow-unknown",
    "version": "unknown"
  },
  "mode": "dry-run",
  "unknowns": ["source-version", "workflow-version"]
}
```

## 2. Bundle and canonical representation

An export is an immutable bundle with these logical members:

```text
manifest.json       contract/version, source scope, counts, checksums, policy
entities/<type>.jsonl
relations/<type>.jsonl
losses.jsonl        explicit omissions, conversions, and unsupported fields
```

The physical archive, transport, compression, encryption, and storage location
are **UNKNOWN**. A provider MAY use another container only if it preserves the
same logical members and canonical bytes.

Each entity record MUST contain:

| Field | Requirement |
|---|---|
| `source_type` | Source entity type in the approved scope. |
| `source_id` | Original source identifier, preserved as a string. |
| `source_scope` | Source tenant/project/account scope that qualifies the ID. |
| `target_type` | Plaesy entity type, or `null` when unmapped. |
| `target_id` | Stable Plaesy ID after mapping, or `null` before mapping. |
| `payload` | Canonical field object after declared normalization. |
| `payload_sha256` | SHA-256 of canonical `payload` bytes. |
| `source_revision` | Source revision/updated marker when available; otherwise `UNKNOWN`. |

Canonical JSON bytes MUST use UTF-8, sorted object keys, no insignificant
whitespace, and a terminating newline for JSONL records. Numbers, timestamps,
Unicode normalization, and null/missing-field treatment MUST be declared in the
manifest. A consumer MUST NOT calculate a checksum over an implementation-
specific in-memory representation.

## 3. Identity mapping

The mapping key is the tuple:

```text
(source_name, source_version, source_scope, source_type, source_id)
```

`source_id` MUST NOT be matched by email, display name, title, position, or
creation time. Such fields MAY be used as operator-visible evidence for a
manually approved mapping, but they MUST NOT silently choose a target identity.

The mapping output is a versioned table:

```json
{
  "source_key": [
    "fixture-source", "synthetic", "fixture-001", "project", "p-1"
  ],
  "target_type": "project",
  "target_id": "project-1",
  "method": "synthetic-fixture-explicit",
  "confidence": "verified",
  "approved_by": "fixture-owner"
}
```

Rules:

1. Every imported record has exactly one mapping outcome: `mapped`,
   `unmapped`, `rejected`, or `not-in-scope`.
2. A source key maps to at most one target key in a run.
3. Two source keys MUST NOT map to one target key unless the manifest declares
   an approved merge rule and the loss/conflict report records both inputs.
4. A target ID already belonging to a different source key is a conflict, not an
   implicit update.
5. Mapping tables are part of the run evidence and are checksummed.

## 4. Referential integrity

Relations MUST use source keys before mapping and target IDs after mapping. A
relation is valid only when:

- its source record is in scope and mapped;
- its target record is in scope and mapped;
- the relation type is declared for the target workflow;
- cardinality and required/optional rules are satisfied.

The preflight MUST report every missing parent, missing child, invalid relation,
cycle where cycles are disallowed, and cardinality violation. The default policy
is **reject apply when any required reference is unresolved**. Optional
references MAY be omitted only with a `losses.jsonl` entry and an operator-visible
count.

No record may be committed in a state that points at a non-existent target. A
partial import is allowed only when the manifest explicitly selects a partition
policy and the contract for that workflow permits it; otherwise the transaction
is all-or-nothing.

## 5. Conflicts and duplicates

### Conflicts

A conflict is any non-equivalent claim about the same target identity or
relationship. The run MUST classify it as one of:

- `identity_collision`: two source keys claim one target key;
- `payload_conflict`: same mapped identity, different canonical payload hash;
- `relation_conflict`: incompatible relationship or cardinality;
- `scope_conflict`: record is outside the declared source/workflow scope;
- `version_conflict`: source revision is older than the target revision under an
  approved compare rule.

The default policy is `reject-conflict`. `source-wins`, `target-wins`, and
`merge` are not defaults; each requires a declared field-level policy, preserved
losing values where possible, and a report entry. A conflict MUST NOT be resolved
from record order or last-write-wins behavior.

### Duplicates

The importer MUST distinguish:

- `exact-duplicate`: same source key and same canonical payload hash; retain one
  logical record and report the duplicate count;
- `same-key-different-payload`: same source key with different hashes; reject the
  source export or quarantine the record;
- `different-key-same-payload`: distinct source keys with equal payload hashes;
  preserve both unless an approved merge rule exists.

Duplicate handling MUST be deterministic and idempotent. Re-running an
unchanged bundle MUST NOT create additional target records.

## 6. Checksums and reconciliation

The manifest MUST contain:

- `sha256` for every logical member;
- `payload_sha256` for every entity record;
- counts by entity type and relation type;
- counts of mapped, rejected, conflicted, duplicated, and lost items;
- a checksum over the canonical manifest with its checksum field omitted;
- a bundle checksum over the ordered member names and member checksums.

The importer MUST verify checksums before validation and again before commit if
the bundle can change during a run. A mismatch is a hard failure; no target
write is allowed. Reconciliation MUST compare source export counts, accepted
records, rejected records, target counts, relation counts, and loss report counts.
A count that cannot be reconciled is `UNKNOWN`, not zero.

## 7. Loss and transformation reporting

Nothing outside the approved target model may disappear silently. Every loss or
transformation MUST produce a loss record:

```json
{
  "source_key": ["fixture-source", "synthetic", "fixture-001", "task", "t-2"],
  "path": "payload.custom_field",
  "category": "unsupported-field",
  "reason": "target workflow has no declared field",
  "severity": "warning",
  "action": "omitted",
  "original_sha256": "sha256:..."
}
```

Required categories are `unsupported-field`, `unsupported-entity`,
`invalid-value`, `truncated-value`, `unresolved-reference`, `redacted`,
`conflict`, and `duplicate`. Severity is `info`, `warning`, or `error`.
`error` losses block apply by default. The report MUST state whether the source
value was retained, transformed, quarantined, or omitted. A successful run with
losses is not lossless and MUST NOT be described as lossless portability.

## 8. Dry-run, apply, and rollback

### Dry-run

A dry-run MUST perform bundle checksum verification, scope validation, identity
mapping, duplicate detection, conflict detection, referential-integrity checks,
and loss accounting. It MUST produce a deterministic plan and report, but MUST
NOT:

- write or delete target records;
- mutate the source;
- advance a source cursor or acknowledge source work;
- send external notifications or invoke workflow side effects;
- replace the target mapping table.

The source filesystem/database/API MUST remain byte-for-byte or
semantically unchanged according to the source's available observation method.
The fixture acceptance checks this by hashing the source before and after.

### Apply

Apply MUST use a staged target transaction or equivalent write journal:

1. verify the exact bundle and policy selected by the dry-run;
2. stage mappings and transformed records under a run ID;
3. validate referential integrity and conflict policy again;
4. commit atomically, or leave the target at its pre-run state;
5. persist the manifest, reports, and commit receipt with checksums.

The run MUST refuse apply when the source bundle, policy, mapping, or target
precondition differs from the dry-run unless a new dry-run is completed.

### Rollback

Rollback MUST identify the migration run and restore the target to the recorded
pre-run state using its journal or a verified backup. Rollback MUST be refused
when the journal/backup checksum is missing or corrupt. Rollback MUST NOT mutate
the source. It MUST report records that cannot be restored and leave the run in
`rollback-incomplete` rather than claiming success.

Rollback of external workflow side effects, notifications, or source-side
changes is **UNKNOWN** and is outside this contract until an adapter defines and
tests compensation. Therefore apply MUST keep those side effects disabled for
this contract's synthetic acceptance.

## 9. Synthetic fixture acceptance

The fixture contains projects, tasks, a parent/child relation, an exact
duplicate, a same-key payload conflict, a dangling relation, a target identity
collision, and an unsupported field. The fixture is deliberately not a claim
about any incumbent source.

A conforming implementation or test harness MUST prove:

| ID | Given | When | Then |
|---|---|---|---|
| PORT-001 | The fixture bundle and manifest are unchanged | Verify the bundle | Every member and payload checksum passes. |
| PORT-002 | Two source records have explicit mappings | Build the mapping | Mapping is keyed by the full source tuple; email/name matching is not used. |
| PORT-003 | A child points to a missing parent | Run preflight | Apply is rejected; the missing reference appears in the report. |
| PORT-004 | An exact duplicate is present | Normalize records | One logical record is retained and duplicate count is reported. |
| PORT-005 | Same source key has two payload hashes | Run conflict detection | The record is rejected or quarantined; no last-write-wins result is created. |
| PORT-006 | Two source keys claim one target ID | Run conflict detection | `identity_collision` blocks apply under the default policy. |
| PORT-007 | An unsupported field is present | Build the loss report | The field is listed with path, reason, severity, action, and original checksum. |
| PORT-008 | The fixture source is hashed before dry-run | Run dry-run | Plan/report are produced, target and source are unchanged, and no side effect occurs. |
| PORT-009 | Dry-run output is reused unchanged | Run apply with a valid fixture policy | Counts, mappings, relations, and checksums reconcile; receipt is persisted. |
| PORT-010 | The applied target has a valid journal | Run rollback | Target returns to its pre-run snapshot; source remains unchanged. |
| PORT-011 | The journal checksum is corrupted | Run rollback | Rollback fails closed and reports `rollback-incomplete` or refused; no guessed restore occurs. |
| PORT-012 | Workflow or source version is `UNKNOWN` | Attempt apply | Apply is refused; planning/dry-run remains allowed and compatibility stays UNKNOWN. |

The fixture acceptance is a contract test target, not evidence that the current
CLI implements migration. Current implementation status is **UNKNOWN** until a
source-specific adapter and executable harness pass these scenarios.

The current Rust boundary exposes only a report-only synthetic analyzer at
`plaesy_domain_workflow::migration::analyze_synthetic_fixture`. It parses the
checked-in fixture and proves duplicate, identity, referential-integrity, and
unsupported-field reporting without writing a target or mutating a source. It
is contract evidence, not a source adapter, apply path, rollback implementation,
or production enablement. Real source/version/workflow selection and owner
approval remain required before extending this boundary.

## 10. Error categories and run receipt

Minimum typed outcomes are:

```text
InvalidManifest
ChecksumMismatch
UnknownScope
IdentityMappingConflict
DuplicateConflict
ReferentialIntegrityFailure
LossThresholdExceeded
DryRunWouldWrite
TargetPreconditionChanged
RollbackUnavailable
RollbackIncomplete
UnsupportedSourceVersion
UnsupportedWorkflowVersion
```

A receipt MUST include contract version, run ID, mode, source/workflow scope,
policy hashes, input/output checksums, counts, loss/conflict summaries, source
mutation status, target mutation status, and final outcome. Human-readable text
is diagnostic; callers branch on the typed outcome and status.

## 11. Scope decisions required before production use

The following are explicit blockers, not defaults for implementation:

- owner-approved first workflow and exact supported entity subset;
- named source product/version and reproducible export evidence;
- source-specific adapter and authentication/trust boundary;
- target storage transaction/journal and backup/restore contract;
- approved conflict, duplicate, retention, deletion, and loss thresholds;
- attachment/blob handling and checksum policy;
- production performance, downtime, retry, and support thresholds;
- compensation for any external workflow side effects.

Until these are ratified and exercised, this document authorizes synthetic
fixture tests and design review only. It does not authorize production import,
source mutation, incumbent cutover, or a parity/compatibility statement.
