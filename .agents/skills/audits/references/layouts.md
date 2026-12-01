# Layout

```text
.plaesy/audits.md        index of all audits (beside the folder, not inside it)
.plaesy/audits/
  <product>/
    README.md            capability ledger: identity, evidence boundary, leaves, Plaesy crosswalk
    features/
      README.md          feature inventory: one row per testable behavior, with Plaesy status
      <feature>.md       optional detail file for one feature
  cross-product/         analysis across products, not tied to one product
  plaesy/gaps/           Plaesy's own findings: README.md index, bugs.md, missing-features.md, ux.md (see gaps.md)
```

- A product folder may hold only one of the two main files when that is all the audit has so far. Ledger-only and inventory-only products are both valid.
- New files start from `ledger-skeleton.md` and `features-skeleton.md` in this folder. The skeletons are copies, not templates to keep in sync; edit the copy in the product folder.
- `features/README.md` uses the table `ID | Fitur | Sumber | Kategori | Status di plaesy`.
- Status values: `belum` (no matching code with tests), `sebagian` (partial code with tests), and `ada` (full; not used so far).
- Each file keeps its existing language. `features/README.md` files are in Indonesian; most ledgers are in English.
