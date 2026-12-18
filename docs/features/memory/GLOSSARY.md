# Project Knowledge

This context defines the source notes and retrieval language used by Plaesy's memory engine.

## Notes and retrieval

**Vault**:
The directory that holds the user's source notes. Plaesy indexes notes from the vault; the notes remain the source of truth.
_Avoid_: index

**Index**:
Search data derived from notes in a **Vault**. It can be rebuilt from the source notes.
_Avoid_: vault

**Memory note**:
A Markdown source item stored in the vault and indexed for retrieval. The source note remains authoritative over derived index data.
_Avoid_: index record

**Retrieval**:
Search across indexed notes using semantic and keyword signals; results retain source citations.
_Avoid_: citation

**Citation**:
A reference from a search result to its source note, including the path and exact line range.
_Avoid_: source (the citation points to the source)
