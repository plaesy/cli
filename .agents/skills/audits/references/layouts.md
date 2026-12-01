# Layout

```text
<audits-root>.md          index of all audits (beside the folder, not inside it)
<audits-root>/
  <product>/
    README.md            capability ledger: identity, evidence boundary, leaves, subject crosswalk
    features/
      README.md          feature inventory: one row per testable behavior, with status against the subject
      <feature>.md       optional detail file for one feature
  <subject>/gaps/        the subject's own findings: README.md index, bugs.md, missing-features.md, ux.md (see gaps.md)
  cross-product/         analysis across products, not tied to one product
```

Example: if the project sets `<audits-root>` to `docs/audits/`, its index is `docs/audits.md` and `<subject>` is the project's folder name. The project decides where `<audits-root>` is; see "Where audits live" in `SKILL.md`.

- A product folder may hold only one of the two main files when that is all the audit has so far. Ledger-only and inventory-only products are both valid.
- New files start from `ledger-skeleton.md` and `features-skeleton.md` in this folder. The skeletons are copies, not templates to keep in sync; edit the copy in the product folder.
- `features/README.md` uses the table `ID | Feature (testable behavior) | Source | Category | Status in <subject>`. Existing Indonesian files keep their column names (see `features.md`).
- Status values: `belum` (no matching code with tests), `sebagian` (partial code with tests, with an evidence note), and `ada` (full behavior covered by a test that has been read; the test is named in the evidence note).
- Feature rules are in `features.md`. Gap-finding rules are in `gaps.md`. Coverage counting and reporting rules are in `coverage.md`.
- Language: the skill and its references are in English, and new audit documents are in English. Existing feature files keep their Indonesian text and column names until the owner asks for a translation.
