# Manual learning candidates

Use `plaesy learn` for explicitly curated rules stored in the project-local `.plaesy/memory/learnings.md`. This is a manual candidate workflow: never infer that rules are learned automatically or applied by a runtime. Check `plaesy learn --help` and each subcommand's help before use because the binary is authoritative.

## Workflow

1. Inspect `plaesy learn --help` and `plaesy learn <subcommand> --help` for supported commands and required fields.
2. Use `plaesy learn propose` only when the user or task explicitly asks to record a rule. Include concise action/evidence/source provenance; keep source explicit where possible.
3. Use `plaesy learn list` to inspect candidates and their stable identifiers before any state change.
4. Handle duplicates deterministically: normalized-equivalent signatures should resolve to one existing entry, not a second rule. If a selector is ambiguous, use the full stable ID; never pick the first matching entry.
5. Approve or reject only on explicit authorization. A state transition should affect one candidate and should not imply that approved rules are active in the agent runtime.
6. Verify by listing again and, where relevant, inspect `.plaesy/memory/learnings.md` to confirm provenance and status persisted.

## Storage and concurrency cautions

- Preserve the established Markdown candidate format because the existing candidate reader consumes its signature/status fields; parser state must reset at section headings so fields cannot bleed across entries.
- Serialize the complete read-modify-write, not only the final rename: atomic rename alone cannot prevent lost updates between concurrent proposals and transitions.
- For atomic replacement, use a unique same-directory temp created exclusively, sync the file before rename, preserve existing permissions, and sync the parent directory where supported. Remove a temp on a failed write; clean crash residue only under the same lock and only after a conservative age threshold.
- Use a bounded cross-process lock. Document platform and filesystem limits; persistent advisory lock files are not stale-lock indicators on Unix, while exclusive lockfile fallbacks can be abandoned after a crash.
- Use a full cryptographic digest for stable content-derived identifiers, and still detect ambiguous selectors rather than assuming collisions are impossible.

Keep this feature opt-in and separate from observation hooks, agent runtime behavior, and identity/authorization policy unless those contracts are separately approved.
