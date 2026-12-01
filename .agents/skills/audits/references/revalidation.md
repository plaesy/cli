# Revalidation when the revision changes

Audit claims are true at one revision. When the subject project moves to a new commit, the claims that depend on its code may no longer hold. This reference sets when to recheck, what to recheck, and how to record the result.

## When to revalidate

Revalidate when any of these is true:

- The subject's revision pinned in a document header is older than the commit you are working from.
- `git diff <pinned>..HEAD -- <source>` shows changes. Use the diff to scope the work: if nothing under `<source>` changed, subject-side status claims still hold. Documentation-only changes do not trigger a code recheck, but they can change documentation links.
- A gap finding's `Location` cell cites a path or line that the diff touches.

A product audit's own pinned commit does not change when the subject changes. It changes only when the product is re-audited. Revalidation applies to the subject side: status claims (`belum`, `sebagian`, `ada`), evidence notes, and gap findings.

## Scope the work with the diff

```text
git diff --stat <pinned-sha>..HEAD -- <source>
git diff --name-only <pinned-sha>..HEAD -- <source> | sort -u
```

Only the files in the second list need a line-level recheck. The rest need an identifier recheck (step 2) and nothing else.

## Steps

1. **Record the new revision.** Write the full SHA in the header of every document that the check feeds (the index, the check record, the product file). Do not overwrite the old SHA silently; keep it in a `Corrections` entry with the date.
2. **Rerun the identifier search** for every `belum` row in the check record. An identifier can appear or disappear when code changes. Update the hit count, the verdict, and the reason. Keep the final verdict unchanged unless a test read supports a change.
3. **Recheck every `sebagian` and `ada` row.** For each row:
   - Confirm each cited path exists at the new revision.
   - Confirm each cited test function exists.
   - Read the test assertions again and confirm they still check the behaviour the row describes.
   - If the test or module moved, update the path. If the behaviour changed, change the status and say why.
4. **Recheck gap findings.** For each row in `bugs.md`, `missing-features.md`, and `ux.md`, confirm the `Location` lines still show the condition. Update line numbers when code moved. Mark `fixed` only when a test that passes at the new revision is named in the `Evidence` cell, with the label `test-executed` or `runtime-verified`.
5. **Record the outcome** for each changed row in the document's `Corrections` section: row ID, old value, new value, and reason. A row that is unchanged needs no entry.
6. **Update the audits index** so its counts and revision match the product or gap files.

## Stale claims

A claim is stale when its evidence no longer exists at the new revision: a path is gone, a test is removed, or the assertion no longer matches the row.

- Do not leave a stale citation in place. Either fix it with the new path, or downgrade the row and write the reason in `Corrections`.
- A downgraded `sebagian` row becomes `belum` only when no module with a test covers any part of the behaviour. Otherwise it stays `sebagian` with a corrected note.
- A removed `ada` row returns to `sebagian` or `belum` according to the same rule.

## What not to do

- Do not carry a `sebagian` or `ada` status forward on the basis of an old check.
- Do not use a branch name as the revision. Use the full SHA.
- Do not rerun the whole workspace build or the full test suite to revalidate. Use scoped test commands for the tests cited in the rows that changed, and only when the owner has authorised running tests.
- Do not change the pinned SHA of a product audit to make a recheck look current. Product revisions change only through re-audit.

## Record of the check

End the revalidation with a short entry in the document's `Corrections` section:

- Date.
- Old revision and new revision (both full SHAs).
- Scope: which `<source>` paths the diff touched, and how many rows were rechecked by each step (identifier, line, test).
- Rows changed, and rows left unchanged that depended on a touched path.
