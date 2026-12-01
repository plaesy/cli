# Coverage rules

Coverage states how much of a product's feature list was checked, and how. A coverage claim is only as good as its denominator and its method, so every coverage figure names both.

## Two modes, reported separately

**Per line.** Each row of the feature list was checked on its own. Use this mode when the row names identifiers that can be searched. Keep one record per checked row, with its verdict and the reason for it.

**Per category.** Rows were grouped by category, and the category was classified (in scope or out of scope) with its candidates recorded in the product file. Use this mode for rows that have no searchable identifier, or for categories outside the subject's domain.

Report the two numbers separately. Never add a per-category count into a per-line count to make a total look more complete.

For every product, the sum is:

```text
unique rows = per-line checked + per-category checked + not yet checked
```

Each term is stated. If a term is zero, write zero.

## Counting rows

- Count unique IDs in the feature inventory table only. Evidence tables, notes, and appendices can repeat an ID; they are not extra rows. For example, an index that counted 265 rows included 15 evidence-table rows that repeated inventory IDs, so the correct count was 250.
- Count `belum`, `sebagian`, and `ada` per product. The three must add up to the unique row count. `belum + sebagian + ada = unique rows` for every product.
- Parse table cells with a parser, not by counting lines or `|` characters. A cell can contain an escaped pipe (`\|`) inside backticks. Split a row on unescaped `|` only. A raw count of `|` in a row overstates the column count when the row has an escaped pipe.
- When a row has an unexpected number of cells after parsing, stop and read the row. Do not drop it or pad it.

## Corrections

When a count changes after a check, record the correction in the product file under a `Corrections` heading. Give the old value, the new value, and the reason. Also correct the audits index so it matches the product file. Do not silently replace a number. (Some existing files use the heading `Koreksi`; keep that heading in those files.)

## Reporting coverage honestly

- State the denominator with every percentage or count. "Checked 699 of 4,935 rows" is clear; "most rows were checked" is not.
- Say what a verdict means at its level. An identifier that is not found means the name was not found. A match on common words only is not evidence. Neither is evidence that a capability is missing or present.
- List what was not checked, by product and by category, with a reason.
- Say when a check was not run (for example, no test was executed), and do not imply that one was.
- An `ada` status needs a test read. A row can be counted as checked without being counted as covered.

## Cross-product totals

A total across products is a sum of the per-product numbers, with the same modes kept apart. Name the product list in the total, and say which products have a ledger and which only have an inventory. A product without a ledger is analysed from its inventory alone and must be marked that way.
