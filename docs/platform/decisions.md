# Platform Decisions

This record is the bounded, proposed decision for spec R15. It does not record owner approval and does not authorize implementation. The current repository contains an existing `design-ir/1` slice; that implementation is evidence of the current shape, not approval of the target contract.

## Design-code IR schema and target (R15)

- **Status:** proposed; owner approval is `UNKNOWN`.
- **Decision owner:** product/repository owner.
- **Approver:** `UNKNOWN`.
- **Approval date:** `UNKNOWN`.
- **Review trigger:** before any importer, exporter, codegen, or round-trip implementation is started or extended.
- **Evidence reviewed:** `crates/plaesy/adapter/design-ir/tests/fixtures/irvalidate/schemas/design-ir-1.schema.json`, `crates/plaesy/adapter/design-ir/src/designir/{convert.rs,validate.rs,codegen.rs,dioxus_managed.rs}`, `crates/plaesy/adapter/design-ir/src/designir/design_code_ir_test.rs`, `crates/plaesy/support/designlint/src/designlint/{tokens.rs,colour.rs,fonts.rs,images.rs}`, and `docs/commands/design-and-doc.md`.

### Context and decision drivers

Design-to-code and code-to-design need one canonical contract rather than a separate, silently-drifting converter for every pair. The existing designlint code already identifies colour tokens, font metrics, image references, and token conflicts, while the existing design IR fixtures add frames, layout, components, variants, text, vectors, images, and opaque nodes. The contract must preserve intent and stable identity, be forward-compatible, and report every unsupported construct as structured loss.

The proposal is to use a Plaesy-owned, versioned JSON IR and to keep the contract closed and machine-validated. This is a proposal only: the owner has not approved the first design source, first code target, edit policy, fidelity threshold, or acceptance date.

### Options considered

1. **Direct pairwise converters** — lowest initial abstraction cost, but converter count grows with every source/target pair and loss rules diverge. **Not preferred** because it cannot provide one canonical identity and loss contract.
2. **Code as the IR** — reuses source code as the interchange form, but code does not carry design intent such as frames, variants, tokens, or layout constraints. **Rejected for this proposal.**
3. **A design-tool file format as the IR** — may preserve one vendor's details, but couples Plaesy to a vendor storage model and does not define a code-neutral contract. **Rejected for this proposal; no third-party interoperability is claimed.**
4. **Plaesy-owned versioned IR** — adds a schema and adapters, but gives every direction the same IDs, source maps, versioning, and loss semantics. **Proposed option.**

### Proposed schema contract (`design-ir/1`)

**IR schema version:** `design-ir/1` (proposal; owner approval is `UNKNOWN`).

The versioned schema artifact is the existing JSON Schema at `crates/plaesy/adapter/design-ir/tests/fixtures/irvalidate/schemas/design-ir-1.schema.json`. It uses JSON Schema draft 2020-12, `ir: "design-ir/1"`, integer `version: 1`, and a closed root object. The validator below checks the contract section in this ADR as well as the document structure; it does not replace the JSON Schema validator.

#### Document and identity invariants

- Required document fields: `ir`, `id`, `version`, `name`, `tokens`, `components`, `pages`.
- Document IDs match `dsg_...`; page IDs match `pg_...`; component IDs match `cp_...`; node IDs match `nd_...`.
- Node IDs and component IDs are unique within a document and are never reused after deletion. Existing IDs are preserved by import, export, and edit. A newly created node gets a fresh ID from the allocator; an importer must retain a source ID when one exists and record a deterministic mapping when it does not.
- Child order is semantic. A node has at most one parent in the component/page tree. `instance.component` must resolve to a component, and each instance variant value must be declared by that component.
- An edit is atomic: invalid edits produce no partial document. Unknown future fields are retained under `extensions` by the lenient reader and are not interpreted by an older consumer.

#### Node model

The canonical node set is the set already present in the schema: `frame`, `rect`, `text`, `image`, `vector`, `instance`, and `opaque`. Every node has `id` and `type`; nodes may also have `name`, `x`, `y`, `width`, `height`, `layout`, `style`, `children`, and `extensions` subject to the schema and semantic rules.

- `frame`: ordered container; may have `children` and `layout`.
- `rect`: basic rectangular visual node; style and dimensions are optional.
- `text`: requires `text`; typography is represented through `style` and token references.
- `image`: requires non-empty `src`; `src` is an asset reference, not an implicit network fetch.
- `vector`: carries `path` data when available; unsupported vector semantics remain loss-bearing.
- `instance`: requires `component`; `variant` is a map of declared property/value pairs.
- `opaque`: requires `construct` and a `source` object with `location`; it preserves an unsupported source construct rather than dropping it.

`layout` is `none` or `auto`; `auto` requires `direction` and may carry `gap`, `padding`, `align`, and `wrap`. `style` may carry `fill`, `stroke`, `stroke_width`, `radius`, `shadow`, `opacity`, `font`, and `text_color`; values are literals or token references. The token groups are `color`, `space`, `radius`, `font`, and `shadow`, using DTCG-shaped leaf objects with `$value` and optional `$type`/`$description`. The existing designlint token collector is evidence for colour-token reuse and conflict detection; font and image helpers remain source-side evidence, not a finalized import mapping.

#### Source-map schema and path semantics

A source map is a list of entries:

```text
{
  "node_id": "nd_...",
  "source": {"format": "...", "path": "...", "revision": "..."},
  "target": {"file": "...", "start_line": 1, "end_line": 1}
}
```

`node_id` is the stable semantic key. `source.path` is a source-format path or locator, not an OS path unless `format` says so; `revision` identifies the source snapshot when available. `target.file` is a target-relative file identifier. Line numbers are one-based and inclusive. For the existing managed Dioxus evidence, `target.file` is the generated block, the `BEGIN` marker is block line 1, and each node span covers its opening element line through its matching closing-brace line. A source-map entry without a node ID, source locator, or valid inclusive span is invalid. Moving code changes target spans but not the semantic node ID.

### Lowering contracts and structured loss

Every direction below is mandatory in the contract. An adapter must return either a valid output or a typed failure; it may not silently omit an input construct.

- **Design source → IR:** input is the owner-selected design source; output is `design-ir/1`. Supported constructs must map to the node/token model above. Unsupported constructs become `opaque` with original construct name, source locator, and preserved payload where available; a loss entry has `direction`, `node_id` or source locator, `construct`, `reason_code`, `severity`, and `action`.
- **IR → design source:** input is valid `design-ir/1`; output is the same owner-selected design source. Supported constructs map back with IDs and child order preserved. Unrepresentable fields remain in the loss report with `action: "preserve-in-ir"` or `"reject"`; they must not disappear.
- **IR → code target:** input is valid `design-ir/1`; output is the owner-selected code target plus a source map. Supported nodes, tokens, components, variants, text, image references, and mapped styles are emitted. Unsupported layout, vector, position, style, or opaque constructs produce loss entries tied to node IDs and retain the IR as the source of truth.
- **Code target → IR:** input is code produced under the selected managed-region contract; output is `design-ir/1`. Managed nodes are read by stable IDs and source-map spans. Code outside managed regions is preserved but is not inferred as design; unsupported or edited managed content produces a typed conflict/loss report rather than an invented node.

Loss records are structured, not prose-only: `direction`, `node_id` (nullable only when a source locator exists), `source`, `construct`, `reason_code`, `severity` (`warning` or `error`), `action` (`preserve-in-ir`, `opaque`, `reject`, or `not-parsed`), and `detail`. A conversion is unsuccessful when a required loss record cannot be emitted.

### Edit-policy options (owner decision required)

- **A — one-way regeneration:** generated code is authoritative for output, and manual changes are not read back. Simple, but does not satisfy a two-way round trip.
- **B — guarded merge:** only managed regions are read back through IDs/source maps; edits outside them are preserved but not parsed; changed managed lines cause a typed conflict and no write. This matches the current `dioxus_managed::merge` evidence, but is not owner-approved here.
- **C — full bidirectional parsing:** parse all target code and merge arbitrary manual edits. Highest apparent flexibility, but highest ambiguity and silent-loss risk.

**Open owner decision:** choose A, B, or C for each supported direction. Owner: product/repository owner. Review trigger: before implementation authorization and whenever a second source or target is added.

### First source, first code target, and fidelity gate

- **First design source:** `UNKNOWN`; owner must name the format and pinned revision/corpus basis. No Figma or other third-party interoperability is claimed.
- **First code target:** `UNKNOWN`; owner must name the language/framework and pinned version. Existing Rust/Dioxus code is evidence only, not approval.
- **Representative corpus version:** `UNKNOWN`; owner and QA must name a versioned corpus manifest and pin every fixture/source revision.
- **Fidelity metric:** proposed structural equality of stable IDs, hierarchy/order, node types, component/variant references, token values, and source-map identity after the selected round trip. Pixel fidelity is explicitly not claimed.
- **Aggregation rule:** report each fixture separately and aggregate matched required fields divided by total required fields; any missing required mapping or loss record fails the run.
- **Fidelity threshold:** `UNKNOWN` and owner-approved gate required. No implementation or pass claim is authorized until the owner approves the threshold and corpus.

### Consequences and boundaries

The proposed IR gives adapters one shared identity, version, source-map, and loss contract. It also constrains the first slice to constructs that can be represented without guessing. The current repository's 20 synthetic `design-ir/1` fixtures and managed Dioxus tests are useful evidence, but they do not establish real-design fidelity, pixel fidelity, owner approval, or a selected target. This ADR does not implement or authorize an importer, exporter, or code generator.

### Unresolved owner decisions

| Decision | Current value | Owner | Review trigger | Blocks |
| --- | --- | --- | --- | --- |
| ADR approver and approval date | `UNKNOWN` | product/repository owner | before implementation | all R15 implementation |
| First design source and pinned revision | `UNKNOWN` | product/repository owner | before first importer | design → IR and IR → design |
| First code target and pinned version | `UNKNOWN` | product/repository owner | before first codegen | IR → code and code → IR |
| Edit policy per direction | `UNKNOWN` (A/B/C above) | product/repository owner | before round-trip implementation | code ↔ IR edit behavior |
| Corpus manifest/version and source revisions | `UNKNOWN` | product owner + QA | before fidelity run | corpus acceptance |
| Fidelity metric aggregation details | proposed above, not approved | product owner + QA | before fidelity run | pass/fail claims |
| Fidelity threshold | `UNKNOWN` | product owner + QA | before any implementation pass claim | implementation authorization |

## Machine-readable contract

The following block is the structured input to `scripts/validate_design_code_ir_adr.py`. It is intentionally separate from prose so acceptance cannot be satisfied by keyword presence alone.

```json
<!-- ir-adr-contract
{
  "schema_version": "design-ir/1",
  "status": "proposed",
  "approval": {"approver": "UNKNOWN", "date": "UNKNOWN", "owner": "product/repository owner"},
  "nodes": {
    "frame": {"required": ["id", "type"], "invariants": ["children-ordered", "at-most-one-parent"]},
    "rect": {"required": ["id", "type"], "invariants": ["type-is-rect"]},
    "text": {"required": ["id", "type", "text"], "invariants": ["type-is-text"]},
    "image": {"required": ["id", "type", "src"], "invariants": ["type-is-image", "src-nonempty"]},
    "vector": {"required": ["id", "type"], "invariants": ["type-is-vector", "unsupported-path-is-loss"]},
    "instance": {"required": ["id", "type", "component"], "invariants": ["component-resolves", "variant-values-declared"]},
    "opaque": {"required": ["id", "type", "construct", "source"], "invariants": ["source-location", "payload-or-reason"]}
  },
  "identity": {"stable_key": "node_id", "preserve_across_edits": true, "retired_ids_reused": false, "new_id_required": true},
  "source_map": {"required": ["node_id", "source.format", "source.path", "target.file", "target.start_line", "target.end_line"], "coordinate_semantics": "one-based-inclusive", "path_semantics": "format-scoped source locator and target-relative file"},
  "loss": {"required": ["direction", "construct", "reason_code", "severity", "action", "detail"], "actions": ["preserve-in-ir", "opaque", "reject", "not-parsed"], "silent_drop": false},
  "directions": {
    "design-to-ir": {"input": "owner-selected design source", "output": "design-ir/1", "mapping": "supported constructs to nodes/tokens; unsupported to opaque", "loss": "structured-loss"},
    "ir-to-design": {"input": "design-ir/1", "output": "owner-selected design source", "mapping": "supported fields and IDs round-trip", "loss": "structured-loss"},
    "ir-to-code": {"input": "design-ir/1", "output": "owner-selected code target plus source map", "mapping": "nodes/tokens/components/variants to target constructs", "loss": "structured-loss"},
    "code-to-ir": {"input": "selected managed code target", "output": "design-ir/1", "mapping": "managed IDs and spans to nodes; outside regions not inferred", "loss": "structured-loss"}
  },
  "targets": {"design_source": "UNKNOWN", "code_target": "UNKNOWN", "owner": "product/repository owner", "review_trigger": "before implementation"},
  "fidelity": {"corpus_version": "UNKNOWN", "metric": "structural required-field equality", "aggregation": "per-fixture plus matched-required-fields divided by total-required-fields", "threshold": "UNKNOWN", "owner": "product owner + QA", "review_trigger": "before any pass claim"},
  "edit_policy": {"choice": "UNKNOWN", "options": ["A-one-way-regeneration", "B-guarded-merge", "C-full-bidirectional"], "owner": "product/repository owner", "review_trigger": "before round-trip implementation"}
}
-->
```

Validation command:

```sh
python3 scripts/validate_design_code_ir_adr.py docs/platform/decisions.md
```
