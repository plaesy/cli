# Canonical inventory validation evidence

Date: 2026-12-10
Inventory: [`canonical-cross-incumbent-capability-inventory.tsv`](canonical-cross-incumbent-capability-inventory.tsv)
Validator: `scripts/validate_canonical_inventory.py`

## Structural validation

Command:

```text
uv run --no-project python scripts/validate_canonical_inventory.py
```

Observed result:

```text
PASS: canonical inventory structural validation
rows=20
unique_ids=20
products=11/11
evidence=documented:2,documented+source-reviewed:6,documented+source-reviewed+test-read:3,source-reviewed:1,source-reviewed+test-read:1,test-read:5,unknown:2
disposition=deferred:6,in-scope:12,unresolved:2
unknown_baselines=20
```

This validates structure, identifiers, product coverage, pinned SHA syntax, allowed evidence/disposition vocabulary, requirement references, and explicit uncertainty. It is not source, runtime, parity, or owner-approval evidence.

## Focused documentation checks

| Check | Command | Result |
|---|---|---|
| Markdown lint | `target/debug/plaesy.exe --plain validate markdown docs/platform/canonical-cross-incumbent-capability-inventory.md --no-baseline` | PASS; 1 file, 0 violations |
| Whitespace | `git diff --check` | PASS; no output |

## Deliberate limitations

- The inventory is bounded to 20 reconciled shared/product-specific leaves supported by existing ledgers, the recovery index, and historical pinned-source evidence. It does not claim to replace the missing 4,992-row comparative inventories or the task-named canonical registers.
- All 20 rows retain `UNKNOWN` Plaesy baseline evidence because the task-named feature register and intended Studio/deployment paths are unavailable in the current checkout scope.
- No incumbent build, test, or runtime reproduction was run. `test-read` records assertions read in existing artifacts only.
- The current task remains `backlog`; no task status command or mutating validation was run.
