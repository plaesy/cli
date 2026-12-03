---
name: context7
description: "Find version-matched library and API documentation."
metadata:
  applies-to: "**/*"
---

# Library Documentation Lookup

## Decide whether lookup is needed

Look up documentation when implementing or reviewing a version-sensitive API, choosing or upgrading
a dependency, checking support or deprecation, or answering a question about current library behavior.
First inspect the project's manifest and lockfile to identify the installed version. Stable language
fundamentals and code already present in the repository may not need external lookup.

## Use Context7 when available

1. Resolve the exact library or framework name. If several libraries matter, resolve each one.
2. Fetch only the documentation relevant to the question and the installed version. Include enough
   context to verify the answer; do not truncate away constraints or version notes.
3. Compare the docs with the project's installed version and actual code before recommending a
   change.
4. Cite the library ID and retrieved guidance near the claim. State the documentation version when
   the tool provides it.

If the Context7 connector or lookup fails, say so briefly and continue with the fallback below; do
not imply that Context7 was used.

## Official-source fallback

Use the library's official documentation first, then its official source repository or release notes.
Search the exact package and version when possible. Cite a direct URL, relevant section, and retrieval
date for claims that may change. Prefer current primary sources over search snippets or community
answers. For private or internal packages, inspect the checked-out source, types, tests, and project
documentation instead.

If no authoritative source resolves a version-dependent question, state what remains unknown and
what source or version information would answer it. Do not guess an API signature or label an
assumption as documented behavior.

## Keep project rules separate

Library docs explain the library; they do not replace the repository's `AGENTS.md`, architecture,
security, accessibility, testing, or release rules. Read the relevant project instructions and
inspect the installed code before applying a documented example.

For retrieval-date guidance, load `references/date.md` when the date materially affects the claim or
the required citation format.
