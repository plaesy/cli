# Ledger skeleton (`<product>/README.md`)

Copy this into `<audits-root>/<product>/README.md` and fill every section. Delete a placeholder only when the section truly does not apply, and say so in that section. Keep the file in English.

```markdown
# <Product> capability ledger

**Status:** <discovery scope in one sentence; state that this is not a parity claim, approved scope, or implementation task>. Pinned revision: `<full 40-char SHA>`. Inventory of features lives in `features/README.md`.

## Identity and revision

- Repository: `<owner/repo>` (<url>).
- Pinned commit: `<sha>` (<date of commit>). Version or tag, if any: `<version>`.
- Licence and edition: <licence>. Language and runtime: <language>.

## Evidence boundary

- Inspected: <docs, source paths, and tests read, with permalinks to the pinned SHA>.
- Not inspected: <modules, platforms, runtime behaviour, and anything else left out>.
- Runs: no upstream builds, tests, or runtime sessions unless the owner authorised them. State the actual result here.
- Labels used: `documented`, `source-reviewed`, `test-read`, `test-executed`, `runtime-verified`, `UNKNOWN`.

## Leaf capabilities

| Stable ID | Observable leaf | Evidence and state | Preconditions and outcome | Subject crosswalk and disposition |
|---|---|---|---|---|
| `<PREFIX>-<AREA>-<NNN>` | <one behaviour the product exposes> | <permalink>; <label> | <what must be true; what the product does on success, failure, and recovery> | <task or backlog record of the subject, or `UNKNOWN`>; <disposition> |

## Subject crosswalk and disposition

- Map each leaf to an existing task or backlog record of the subject, if one exists. Do not create tasks from this audit.
- Status vocabulary: `belum` (no matching code with tests), `sebagian` (matching code and tests cover part of the behaviour; name the module and test), `ada` (full behaviour covered; verified only).
- Name the subject's source modules checked and say why a keyword match does or does not count.

## Unknowns and decisions required

- <unknown, and what would settle it>.
- <decision the owner must make, phrased as a question>.
```
