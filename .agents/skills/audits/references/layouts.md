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
- Status values: `belum` (no matching code with tests), `sebagian` (partial code with tests, with an evidence note), and `ada` (full behaviour covered by a test that has been read; the test is named in the evidence note). `ada` is in use: three rows, AOR-153 (agent-orchestrator), OPN-012 (openproject), and HRM-172 (hermes-agent).
- Feature rules are in `features.md`. Gap-finding rules are in `gaps.md`. Method and coverage rules for Plaesy are in `plaesy.md` and `coverage.md`.
- Language: the skill and its references are in English, and new audit documents are in English. Existing product `features/README.md` files stay in Indonesian unless asked to translate them.
