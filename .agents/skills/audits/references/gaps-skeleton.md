# Gap skeleton (`<subject>/gaps/`)

Copy these templates into `<audits-root>/<subject>/gaps/` and fill every section. The rules are in `gaps.md`. Column names are fixed. Keep them exactly as written, because the tables are read by name.

Four files are needed: `README.md` (the index) and one file for each finding type: `bugs.md` (BUG), `missing-features.md` (FTR), and `ux.md` (UX).

## 1. `README.md`

````markdown
# Gap analysis: <subject> against audited products

**Source:** <inventory and ledger files read, with counts>.
**<Subject> revision:** `<full 40-character sha>` (the HEAD when the analysis was made).
**Date:** <YYYY-MM-DD>.
**Status used:** `belum`, `sebagian`, `ada`, as defined in the audits skill.

## Scope

- <what this gap analysis covers: the subject's capabilities against each product, and the subject's own findings>.
- <what it does not cover, and why (for example, areas outside the subject's domain)>.
- Not a parity claim, not approved scope, not an implementation task.

## Evidence boundary

- <what was read, and at what label (`documented`, `source-reviewed`, `test-read`, `test-executed`, `runtime-verified`, `UNKNOWN`)>.
- <what was not run: builds, workspace tests, runtime sessions>.
- <exceptions, each with its scope and label>.

## Owner decisions

1. <question the owner must answer, with the rows it affects>.

## Severity scale

Each gap row has a severity from 0 to 4. The value is computed from impact and frequency.

- **0:** no problem.
- **1:** small. An inconvenience or a rare case, with a workaround.
- **2:** moderate. A flow is wrong or blocked, or data is affected in a way that can be recovered, and the workaround is unclear.
- **3:** serious. Wrong results or a security exposure under normal conditions, or data loss on a normal flow.
- **4:** catastrophic. Data loss or a security compromise under the default configuration, without user action.

If two assessors disagree, use the higher value unless a strong reason is written in the row.

## Module areas

The areas used in `<KIND>-<AREA>-NNN` IDs: <list the subject's module areas here>.

## Findings in <subject>

- [`bugs.md`](bugs.md) (BUG): <count> violations, <count> observations.
- [`missing-features.md`](missing-features.md) (FTR): <count> violations, <count> observations.
- [`ux.md`](ux.md) (UX): <count> violations, <count> observations.

## Retired IDs

Old IDs are listed here and are never used again.

| Retired ID | Current ID | Note |
|---|---|---|
| <old ID> | <new ID, or `(none)`> | <why it changed or was dropped> |

## Revision history

- <date>: <what changed, and the old and new subject revision>.
````

## 2. `bugs.md`, `missing-features.md`, `ux.md`

Use the same layout for all three. Change only the title and the kind of finding.

````markdown
# <Title>: <what this file records>

<One sentence on what counts as a row in this file.>

**Revision reviewed:** `<full 40-character sha>`. **Date:** <YYYY-MM-DD>.

**ID.** `<KIND>-<AREA>-NNN`. NNN is three digits, starting at 001 for each area. An ID is never reused. AREA is one of the module areas listed in `README.md`.

**Violations and observations.** Every table row breaks a named principle, contract, or rule. A finding that breaks nothing is an observation and goes under the Observations heading, not in the table.

**Severity scale, 0 to 4.** See the scale in `README.md`.

**Evidence labels.** The highest label reached, in this order: `documented`, `source-reviewed`, `test-read`, `test-executed`, `runtime-verified`. Use `UNKNOWN` when none was reached.

**Status.** `open`, `fixed`, or `won't-fix`. Mark `fixed` only when a passing test is named in the `Evidence` cell.

| ID | Location | Trigger condition | Principle or rule violated | Severity | Evidence | Status | Recommendation |
|---|---|---|---|---|---|---|---|
| <KIND>-<AREA>-001 | `<path>:<line>` (`<function>`), or the test name | <condition that triggers the behaviour> | <the principle, contract, or rule broken, with its source> | <0-4> | <label>: <what was read or run> | open | <one concrete change> |

## Observations (not violations, not in the table)

- **<short title>.** <what was seen, where, and why it breaks no principle>.

## Checks with no findings

- <what was checked, and what was found clean>.
````

## Notes for the author

- A row needs all eight cells. If a cell does not apply, write `none` and explain it in the row's `Evidence` cell.
- `Location` gives a path with a line number, or a test name. A bare file name is not enough.
- Cite each line range with the revision named in the header. Re-check ranges during revalidation (see `revalidation.md`).
