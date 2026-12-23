# Document Model

This domain models a deliberately limited text-document structure. Import and export formats are handled outside this model.

**Document**:
An ordered sequence of top-level blocks.
_Avoid_: file format

**Block**:
A top-level document element, either a paragraph or a table.
_Avoid_: text run

**Paragraph**:
A document block with a paragraph style and an ordered sequence of text runs.
_Avoid_: slide

**Text run**:
A text segment with uniform bold, italic, and underline formatting. A text run cannot contain a newline.
_Avoid_: Run (reserved for workflow executions); workflow run

**Table**:
A rectangular block whose rows have equal cell counts. Each cell contains plain text runs.
_Avoid_: spreadsheet

**Document loss**:
A reported omission or unsupported construct encountered while converting a document. The model intentionally excludes constructs without a clear supported representation.
_Avoid_: validation error
