# `plaesy design` and `plaesy doc`

Two workflow commands from the replacement program's selected design and document scope. Scope, unsupported constructs, and test thresholds are recorded in the vault decision note `decisions/0015-design-and-document-workflow-scope.md` (delegated, revocable, not owner-approved). Run `plaesy design --help` and `plaesy doc --help` for the installed version.

## `plaesy design`

Works on a `design-ir/1` JSON document (ADR 0010).

```text
plaesy design validate <file>
plaesy design render <file> [--page <id>] [-o <svg>]
plaesy design edit <file> --ops <ops.json> [-o <out>]
```

- `validate` checks the semantic rules and prints `valid: <file>`, or lists each error on stderr.
- `render` writes the page as deterministic SVG to stdout or `-o`. Shadows and images are not drawn; each skipped kind is printed once on stderr. Text width is an estimate (characters x 0.6 x font size).
- `edit` applies the JSON array of operations in order. Each operation is checked against the rules; if any fails, nothing is written. The result is written atomically to `-o`, or back to `<file>` when `-o` is omitted.

Operations: `add_node` (`parent`, `index`, `node`), `remove_node` (`id`), `move_node` (`id`, `parent`, `index`), and `set` (`id`, `path`, `value`; `null` removes the field). `id`, `type`, and `children` cannot be set.

## `plaesy doc`

Works on DOCX files through the `document/1` model.

```text
plaesy doc inspect <file.docx>
plaesy doc convert <input.docx> <output.docx>
plaesy doc edit <file.docx> --ops <ops.json> [-o <out.docx>]
```

- `inspect` prints block counts. Constructs that the model does not keep are listed on stderr as `kehilangan: <key> x<count>`, sorted by key.
- `convert` reads the file and writes it back in the normalized form. The same loss report is printed.
- `edit` applies the operations (`insert_block`, `remove_block`, `set_style`, `set_runs`, `set_cell`; see `plaesy_domain_document::edit::parse_ops`) and writes atomically. Without `-o`, the input file is replaced.

Supported: paragraphs (normal, headings 1 to 6, bulleted and numbered lists with levels 0 to 8), runs with bold, italic, and underline, tabs, and rectangular tables whose cells hold one paragraph. Unsupported content is not written and is reported in the loss list. Input limits: 64 MiB per part, 1,000 ZIP entries, XML depth 256, DTD rejected.
