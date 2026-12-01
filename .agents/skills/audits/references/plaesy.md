# Auditing Plaesy itself

This reference covers how to check what Plaesy does and does not have, so that a product's feature row can be marked `belum`, `sebagian`, or `ada` against Plaesy. It applies to the `plaesy/gaps/` folder and to every `Status di plaesy` cell. It does not cover how to read a competitor's source; that is in `features.md`.

## Pin the revision

Record the full SHA of Plaesy that the check ran against, in the header of every document the check feeds. A check against one revision cannot be reused for another without the steps in `revalidation.md`.

## Step 1: build the surface catalogue

The surface catalogue lists what Plaesy exposes: CLI commands and subcommands, MCP tools, HTTP routes, ACP methods, and crates with their test counts. The catalogue is `plaesy/gaps/plaesy-inventaris.md`.

- Read each enum, route table, or tool list in source and cite it as `file:line`.
- Count test functions per crate by searching `#[test]` and `#[tokio::test]`.
- Split the catalogue into sections:
  - **A to F: candidates.** Keyword matches and counts. A candidate is not a verified capability.
  - **G: verified mapping.** Only rows whose behaviour was read in source and in the test assertions. Only G may support a status claim.
  - **H: surface without a verified mapping.** Surface that exists but has no matching audit row.

## Step 2: search the identifiers of each leaf

For a product row that names identifiers in backticks (commands, flags, function names, route paths), search each identifier exactly in `crates/plaesy/**/*.rs`. Record whether each hit is in production code or in a test.

- Search the exact string. Do not search a stem and call it a match.
- Keep the hit count and the hit locations.
- Keep the search and the result in the TSV (see Step 4).

## Step 3: classify each hit

Assign one verdict per row. The verdicts below apply to the first pass, `verdict_cek`.

| Verdict | Meaning | Counts as evidence? |
|---|---|---|
| `identifier-absent` | No identifier of the row appears in `crates/`. | No. It is a negative result for the name only, not for the capability. |
| `generik` | Only common words or flags matched, such as `list`, `all`, or `--json`. | No. |
| `ditinjau` | A specific identifier matched. The hit context was read at the identifier level, not the full row. | Not yet. Needs a test read before any status is set. |
| `perlu-tinjau` | Matches exist, but the module or test is unclear. | Not yet. |
| `sebagian` | A module and a test cover part of the behaviour. The test assertions were read. | Yes, for `sebagian` only. |
| `ada` | A module and a test cover the full behaviour. The test assertions were read. | Yes, for `ada` only. |

A keyword match in `crates/` is not evidence on its own. It counts only when a module with tests covers the same behaviour (rule 3 in `SKILL.md`). Name the module and the test in the evidence note.

## Step 4: record the check in the TSV

Each row of the per-line check is one line in `plaesy/gaps/cek-belum-per-baris.tsv`. The columns, in order, are:

| Column | Content |
|---|---|
| `product` | Product folder name. |
| `id` | Feature ID from the product inventory. |
| `n_identifier` | Number of identifiers searched in the row. |
| `n_ditemukan` | Number of identifiers found in `crates/`. |
| `verdict_cek` | First-pass verdict from Step 3. |
| `verdict_akhir` | Final status after the test read. Equals `belum` unless a test read supports a higher status. |
| `keterangan` | Reason in one line: the identifiers searched, where they matched, and what was missing. |

Keep the TSV one row per checked feature. A row can be `belum` as the final verdict while its first-pass verdict is `ditinjau`. Do not change `verdict_akhir` without a test read recorded in `keterangan`.

## Step 5: promote only with a test read

A row moves to `sebagian` or `ada` only when all of these hold:

1. The module that implements the behaviour is named by path.
2. The test that exercises the behaviour is named by path and function.
3. The assertions in that test were read, and they check the behaviour the product row describes.
4. The notes say which part of the row is covered and which part is not.

Record the promotion in the TSV and in the evidence note of the product's gap file.

## Candidates are not findings

Items in sections A to F of the inventory, and keyword matches in `ditinjau` rows, are leads. They are not gaps, not capabilities, and not bugs. Before a lead becomes a finding in `gaps/`, verify it against the code in the same way as a status claim.

## Limits to state

- Identifier searches do not run the software. A `belum` from an identifier search means no matching name with a test was found, not that the behaviour is absent at runtime.
- The check covers `crates/plaesy/`. Code in `vendor/` and in `.plaesy/spec/` or `.plaesy/plan/` is not evidence of shipped behaviour.
- Target designs in `.plaesy/spec/` and `.plaesy/plan/` describe intent, not implementation.
