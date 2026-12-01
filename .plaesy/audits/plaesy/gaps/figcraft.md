# FigCraft: gap analysis

- **Upstream revision:** `e1883565479f3c763488fe0d7a149fafee33ebb9`.
- **Ledger:** [README](../../figcraft/README.md).
- **Rows:** 239. belum 233, sebagian 6. No `ada`.
- **Disposition:** out of domain. FigCraft is an interface design editor (canvas, auto layout, components, variables, prototyping, Dev Mode). The export and import categories, and platform and automation, partly overlap with `codegen-*` and `design-ir`.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| FGC-001 | Zoom keeps the point under the cursor | No canvas in `crates/`; inventory note | Out of domain |
| FGC-036 | Unlimited undo and redo | `interface/client/src/shared/canvas/history.rs` | Canvas history, not design documents |
| FGC-153 | Colour, number, string, and boolean variables in collections and modes | Not mapped to a path here (see the inventory note) | |
| FGC-155 | Aliases refer to existing tokens | Not mapped to a path here | |
| FGC-160 | Variable binding to properties only when the type matches | Not mapped to a path here | |
| FGC-178 | CSS, SwiftUI, Compose, and Flutter code for layers | `crates/plaesy/adapter/codegen-*` (HTML, React, Vue, and Leptos are not covered) | Different target languages |

## Belum by category

| Category | Count | Disposition |
|---|---:|---|
| Auto layout | 40 | out of domain |
| Components and variants | 29 | out of domain |
| Export and import | 26 | in domain, partial (`codegen-*`, `import-*`) |
| Selection and transformation | 20 | out of domain |
| Styles and variables | 15 | out of domain, partial (`design-ir`) |
| Text | 14 | out of domain |
| Platform and automation | 14 | out of domain |
| Canvas and navigation | 14 | out of domain |
| Prototyping | 13 | out of domain |
| Paint and effects | 11 | out of domain |
| Layers and structure | 10 | out of domain |
| Collaboration | 10 | in domain, partial (sync `adapter/sync`) |
| Dev Mode | 9 | out of domain |
| Vectors and shapes | 8 | out of domain |

## Discrepancies

- **Evidence notes without a mapped path:** five of the six sebagian rows have no path on the row itself. The inventory notes need reading to confirm the evidence.
