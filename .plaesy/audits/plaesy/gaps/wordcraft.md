# WordCraft: gap analysis

- **Upstream revision:** `29d862fabca05ba1e273a60041905c5ee8a7fb52`.
- **Ledger:** [README](../../wordcraft/README.md).
- **Rows:** 488. belum 487, sebagian 1. No `ada`.
- **Disposition:** out of domain. WordCraft is a word processor (character formatting, tables, paragraphs, references, mail merge, comments, revisions, ink, equations). Only document inspection touches Plaesy.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| WRD-377 | CLI `inspect`: reads paragraphs and tables as JSON | `support/analysis/src/validate/docx.rs`, `docx_test.rs` | Structure validation only; no editing or WordCraft format |

## Belum by category

Largest distribution: Character formatting 38, Tables 37, Display 27, Paragraphs 27, References 25, Search and proofing 22, Images 22, Mail merge 21, Page layout 20, Styles 20, Insert 18, Macros and agents 18, Version history 16, Fields and content 16, Revisions 14, Export 14, Files 14, Import 13, Shapes and text 13, Miscellaneous 12, Lists 12, Diagrams and SmartArt 12, Comparison and restrictions 11, Comments 11, Header and footer 11, Ink 7, Equations 6, Accessibility 6, Print 4.

All of them are out of domain. The categories "Macros and agents" (18) and "Version history" (16) have a conceptual overlap with Plaesy, but no match was found in `crates/`.

## Discrepancies

- No discrepancies were recorded in this check.
