# DeckCraft: gap analysis

- **Upstream revision:** `5c698493bc1f7ec36f90deb29df247b93330e654`.
- **Ledger:** [README](../../deckcraft/README.md).
- **Rows:** 366. belum 365, sebagian 1. No `ada`.
- **Disposition:** out of domain. The product is a presentation editor (text, slides, animation, transitions, themes, masters, diagrams, SmartArt, presenter).

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| DCK-005 | Reading the `.pptx` package structure (OPC, content types, relationships, `presentation.xml`) and the slide count | `support/analysis/src/validate/pptx.rs`, `pptx_test.rs` | Reads structure for validation only; no editing |

## Belum by category

Categories are not broken down per row. Distribution: Text 44, Presenter 43, Files 33, Arrange 23, Animation 21, Display 19, Transitions 18, Images 18, Format 18, Slides 16, Export 16, Tables 12, Media 12, Shapes 12, Themes 11, Platform 10, Masters 10, Diagrams 10, Automation 9, Review 6, SmartArt 3, Layout 1.

All of them are out of domain. Plaesy has no presentation editor, and the Plaesy inventory has no plan for one.

## Discrepancies

- **Inconsistent tag:** the text of DCK-005 contains "[DeckCraft: ada]", although its status is `sebagian`. That tag should be removed from the inventory text.
