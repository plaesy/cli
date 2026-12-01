# Gap audit rules

Gap audits record findings about the subject project itself, in `<audit-root>/<subject>/gaps/`. They are not product inventories (`<product>/README.md`, `<product>/features/README.md`). Use these rules for any change in that folder. The column names are Indonesian in the existing files and are read by name, so keep them exactly as written. Each level of the severity scale below is given in English; the existing files write the same meaning in Indonesian.

## Layout

- `gaps/README.md`: the index. It holds scope, evidence boundary, owner decisions, the severity rule, the retired-ID map, and links to the three finding files.
- `gaps/bugs.md` (`BUG-`): violations of a contract, invariant, or convention.
- `gaps/missing-features.md` (`FTR-`): capabilities the subject should have because a related module or command already exists.
- `gaps/ux.md` (`UX-`): usability gaps in command-line and protocol flows, error messages, and unhandled states.
- Product gap files (`gaps/<product>.md`) are separate and follow the product rules in `SKILL.md`.

## Rules

1. **Location and index.** Gap files live in `<audit-root>/<subject>/gaps/`. `README.md` is the index. It states scope, evidence boundary, owner decisions, the severity scale rule, and links to the three files. It does not repeat the row content.
2. **Three files per finding type, stable IDs.** The ID is `<JENIS>-<AREA>-<NNN>`. JENIS is `BUG`, `FTR`, or `UX`. AREA is one of the module areas of the subject, listed in the README header. NNN is three digits, starting at 001 for each area. An ID is never reused. An ID that is retired (renamed, reclassified, or dropped) goes into the retired-ID map in `README.md`, with its replacement or the reason it has none.
3. **Table columns.** Use exactly these columns, in this order: `ID | Lokasi | Kondisi pemicu | Prinsip atau aturan yang dilanggar | Severitas | Bukti | Status | Rekomendasi`. `Lokasi` is `file:line` or a test name. Cite the line range of the code path, not only the file.
4. **Severity, 0 to 4.** Compute the value from impact and frequency. If two assessors disagree, use the higher value unless there is a strong reason; write that reason in the row. The levels:
   - 0: no problem.
   - 1: small. An inconvenience or a rare case, and there is a workaround.
   - 2: moderate. A flow is wrong or blocked, or the data impact can be recovered and the workaround is unclear.
   - 3: serious. Wrong results or a security exposure under a normal condition, or data loss on a normal flow.
   - 4: catastrophic. Data loss or a security compromise under the default configuration, without user action.
   The rule itself is stated in `README.md`. Copy the wording of the file header when writing a new file, and keep its meaning.
5. **Violation or observation.** A table row is a violation: the `Prinsip atau aturan yang dilanggar` cell must name the principle, contract, or rule it breaks. Something that breaks no principle is an observation. Observations go in the `Observasi` section below the table, never in the table. A check that found nothing goes in `Pemeriksaan tanpa temuan`.
6. **Evidence labels.** Label each claim with the highest state reached, in this order: `documented` < `source-reviewed` < `test-read` < `test-executed` < `runtime-verified`. Use `UNKNOWN` when nothing above was reached. Do not guess and do not round up. Each file header defines the labels.
7. **Status.** One of `open`, `fixed`, or `won't-fix`. Do not mark a row `fixed` without a passing test. The `Bukti` cell must then name the test and carry `test-executed` or `runtime-verified`.
8. **Checks.** Build and test only the package or module the finding touches, with scoped commands. In this repository that is for example `cargo test -p <crate> --locked <name>`. Do not run workspace builds or workspace tests. Markdown edits must pass the project's Markdown lint (in this repository, `plaesy validate markdown <changed files> --no-baseline`). If a changed file is not Markdown, say which check ran for it.

## Before finishing a gap change

- The README links resolve to the three finding files.
- The retired-ID map covers every ID that was renamed, reclassified, or dropped in the change.
- Every row has a severity from the scale, an evidence label, and a status.
- Observations are not in the table.
- Existing rows changed only where a rule required it, and the commit message says which rule.
