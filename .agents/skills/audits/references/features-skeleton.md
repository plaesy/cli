# Feature inventory skeleton (`<product>/features/README.md`)

Copy this into `<audit-root>/<product>/features/README.md` and fill every section. Rules are in `features.md`. Keep the column names as written, because existing files use them. Replace `<subject>` in the last column with the subject's folder name.

```markdown
# <Product>: feature inventory

**Product:** <product name> (`<owner/repo>`).
**Pinned commit:** `<full 40-character sha>` (<commit date>).
**Inventory date:** <YYYY-MM-DD>.
**Scope:** <areas covered; areas not covered>.
**Method:** <docs and source read; test names and assertions read; nothing built or run unless authorised>.

**Status meanings:**

- `belum`: no code with a matching test covers the behavior.
- `sebagian`: matching code and tests cover part of the behavior; the evidence note below the table names the module and the test.
- `ada`: the full behavior is covered by a test; use only after the test is read and confirmed.

ID prefix: `<PREFIX>`, three digits. IDs are never reused.

| ID | Fitur (perilaku yang bisa diuji) | Sumber | Kategori | Status di <subject> |
|---|---|---|---|---|
| <PREFIX>-001 | <one testable behavior: input, action, result> | <label>: <permalink to the pinned commit> | <category> | belum |

## Evidence notes for `sebagian` and `ada`

- **<PREFIX>-001**: module `<source>/<path>` and test `<test name>` cover <part of the behavior>. Not covered: <...>.

## Notes

- <rows removed, duplicates merged, and anything else the reader needs to know>.
```
