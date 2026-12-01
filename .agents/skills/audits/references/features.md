# Feature inventory rules (`<product>/features/README.md` and detail files)

A feature inventory is the index of one product's testable behaviors, with each behavior's status against the subject project. Start a new file from `features-skeleton.md`. Keep the column names listed below exactly as they are, because existing files and tools read them.

In the column names, `<subject>` is the subject's folder name. In this repository the column reads `Status di plaesy`.

## Header

Every `features/README.md` starts with these fields, in this order:

- **Product:** product name and source repository.
- **Pinned commit:** the full 40-character SHA that all permalinks point to.
- **Inventory date:** `YYYY-MM-DD`.
- **Scope:** the areas covered, and the areas left out.
- **Method:** what was read (docs, source, test names, test assertions), and what was not run. State the build and test result honestly.
- **Status meanings:** the three status values with their definitions (see below).

## Table

- Columns, in this order: `ID | Fitur (perilaku yang bisa diuji) | Sumber | Kategori | Status di <subject>`.
- One row per testable behavior. Split a row when it describes two behaviors. Merge rows that describe the same behavior.
- The Fitur cell states an observable behavior (input, action, and result), not a feature name.
- The Kategori cell is a short domain label that the product uses or that the ledger defines.

## IDs

- The ID is `<PREFIX>-<NNN>`. `<PREFIX>` is a three-letter product code (for example `CRA`, `FGC`, `DCK`, `ORC`, `AOR`, `HLD`, `HRM`, `DSH`), and `<NNN>` is three digits.
- Numbers start at 001 for each product and increase. The number is never reused, even when a row is removed. A removed row keeps its number and is noted in the Notes section.
- The product code is recorded in the ledger (`<product>/README.md`). Do not invent a new code for an existing product.

## Sumber (source)

- Use an immutable permalink to the pinned commit: `https://github.com/<owner>/<repo>/blob/<sha>/<path>#L<start>-L<end>`.
- Do not cite a branch name or a bare file name.
- Prefix the cell with the label that the claim reached (`documented`, `source-reviewed`, `test-read`, `test-executed`, or `runtime-verified`). Use `UNKNOWN` when the claim is not verified.

## Status (`Status di <subject>`)

- `belum`: no code with a matching test covers the behavior.
- `sebagian`: matching code and tests cover part of the behavior. Name the module and the test in the evidence note under the table.
- `ada`: the full behavior is covered by a test. Use it only after reading the test and confirming it covers the whole behavior. Name the test in the evidence note.

## Evidence notes

- Every `sebagian` row and every `ada` row has a note below the table. The note names the subject's module path (under `<source>`), the test name, and the part of the behavior that is not covered.
- A keyword match in the subject's source is not evidence on its own. It counts only when a module with tests covers the same behavior.

## Detail files (`<product>/features/<feature>.md`)

Create a detail file only when one feature needs more space than a table row can hold: a multi-step flow, several inputs with different results, or a list of edge cases. Otherwise keep the feature in the table.

- The file name is the feature in kebab-case, without the product prefix.
- The file starts with the same pinned commit and the feature's ID.
- It lists each behavior as its own numbered item, with the same evidence labels and permalinks as the table.
- The table row links to the detail file in the Sumber or Catatan cell. The row keeps the status.

## Before finishing

- The header fields are all filled, and the pinned commit is a full SHA.
- IDs are unique in the file. No number is reused.
- Every `sebagian` and `ada` row has an evidence note.
- Every Sumber cell is a permalink to the pinned commit.
