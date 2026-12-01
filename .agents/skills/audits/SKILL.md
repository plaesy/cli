---
name: audits
description: Write and maintain evidence-backed capability audits of incumbent products under .plaesy/audits: per-product capability ledgers (README.md), feature inventories (features/README.md) with Plaesy status, cross-product analysis, and Plaesy's own gap findings (bugs, missing features, UX) under plaesy/gaps/. Use when auditing an external product's features, adding or updating a product folder, classifying a feature as belum or sebagian against crates/, recording or revising a gap finding (BUG-, FTR-, UX- IDs), or reviewing the audits index.
---

# Audits

Audits record what an incumbent product does, backed by evidence, and how Plaesy compares. They are discovery evidence. They are not parity claims, approved scope, or implementation tasks.

## Layout

Follow `references/layouts.md`. Start a new product from the skeletons: `references/ledger-skeleton.md` (for `README.md`) and `references/features-skeleton.md` (for `features/README.md`). Each product gets one folder:

- `<product>/README.md`: the capability ledger.
- `<product>/features/README.md`: the feature inventory table, an index of the product's features.
- `<product>/features/<feature>.md`: a detail file for one feature.
- `cross-product/`: analysis across products.
- `plaesy/gaps/`: Plaesy's own gap findings and the gap analysis. Follow `references/gaps.md`.
- `.plaesy/audits.md`: the index, beside the `audits/` folder. Update it when a product is added or its files change.

## Rules

1. Pin the source. Record the commit SHA. Cite lines with immutable permalinks (`.../blob/<sha>/path#L10-L20`). Never cite a branch name.
2. Separate evidence from claims. Label each statement with the highest state reached: `documented` (README or docs), `source-reviewed` (code read), `test-read` (assertions read, not run), `test-executed`, or `runtime-verified`. Mark anything unverified as `UNKNOWN`. Do not guess.
3. Do not infer Plaesy status from names. A keyword match in `crates/` counts only if a module with tests covers the same behavior. A keyword that matches by accident (`pty` inside `empty`) does not count.
4. Use the status vocabulary as follows. `belum` means no matching code with tests. `sebagian` means matching code and tests cover part of the behavior; name the module and the test in the notes. `ada` means the full behavior is covered; use it only when verified.
5. Keep one row per testable behavior. Keep a command list together only when the source presents it as one item, and say so.
6. Do not create tasks from an audit. Map each leaf to an existing RP or backlog row. Any new implementation need goes to the owner as a question.
7. Build and test only when the user authorizes it. Audits read source; they do not run upstream builds or tests otherwise.
8. Language. This skill and every file in `references/` are in English. New audit documents (ledgers, feature inventories, gap files) are written in English. Existing audit files keep their current language, including the Indonesian `features/README.md` files, until the owner asks for a translation. Column names, status values, and ID formats stay exactly as the reference files define them, even when they are Indonesian words.

## Ledger (`<product>/README.md`)

Sections, in order: identity and revision; evidence boundary (what was inspected and what was not); leaf capabilities with stable IDs (`<PREFIX>-<AREA>-<NNN>`); Plaesy crosswalk and disposition; unknowns and decisions required.

## Feature inventory (`<product>/features/README.md`)

Follow `references/features.md`. It covers the header fields, the table columns, ID rules, permalinks in the Sumber column, status meanings, evidence notes, and when to create a detail file.

## Cross-product (`cross-product/`)

Ranking, scoring, or search across products. State the method (counting rule, scoring formula) and its limits. Name the inventories it reads by their current path.

## Gap findings (`plaesy/gaps/`)

Findings about Plaesy itself: `bugs.md` (BUG), `missing-features.md` (FTR), and `ux.md` (UX), indexed by `plaesy/gaps/README.md`. The rules for IDs, columns, severity, evidence labels, status, and observations are in `references/gaps.md`. Column names and severity wording stay as the existing files use them.

## References

- `references/layouts.md`: the folder tree and status values.
- `references/ledger-skeleton.md`: starting copy for a product `README.md`.
- `references/features.md`: rules for `features/README.md` and detail files.
- `references/features-skeleton.md`: starting copy for a product `features/README.md`.
- `references/gaps.md`: rules for gap findings under `plaesy/gaps/`.
- `references/gaps-skeleton.md`: starting copies for the gap README and the three finding files.
- `references/plaesy.md`: how to check what Plaesy has, including identifier search, verdicts, and the TSV.
- `references/coverage.md`: how to count and report coverage, per line and per category.
- `references/revalidation.md`: when to recheck claims after a Plaesy revision changes, and how to record it.

## Checks before finishing

- **Files.** List the product folder. The expected files exist, and no stray `features.md` remains.
- **Revision.** Every document names its pinned revision as a full 40-character SHA. Permalinks point to that SHA, never to a branch.
- **IDs.** IDs are unique within each file. No ID is reused. Retired IDs are in the retired-ID map.
- **Columns.** Every table has the columns its reference file defines, with the names as written there.
- **Counts.** `belum + sebagian + ada` equals the unique row count for each product. The index matches the product files.
- **Severity.** Every gap row has a severity from 0 to 4, computed from impact and frequency. Where assessors differ, the higher value is used unless a reason is written in the row.
- **Evidence.** Every `sebagian` and `ada` feature row has an evidence note naming the module path and the test. Every gap row has an evidence label and a path or test in its `Bukti` or `Lokasi` cell.
- **Links.** Links resolve from the file's own location. The gap README links to `bugs.md`, `missing-features.md`, and `ux.md`, and each link resolves. Links from this skill to its references resolve. Relative links that point outside the audits folder are noted, not silently changed.
- **Lint.** Markdown in every changed file passes `plaesy validate markdown <files> --no-baseline`. Check the exit code, not only the last line of output.
- **Index.** `.plaesy/audits.md` lists the product and its files.
