# Filesystem TOCTOU and capability-based access

Use this workflow whenever filesystem paths may be replaced concurrently or are influenced by untrusted input.

1. Define the attacker model and assets: who can rename ancestors, create symlinks, or mutate files, and which locations must never be touched.
2. Read the relevant OS/API documentation and inspect the repository abstraction plus every affected call site before proposing a mitigation. `canonicalize` and `symlink_metadata` are observations, not synchronization; the pathname can resolve differently at use time.
3. Anchor traversal at a trusted directory handle. Resolve descendants relative to that handle with no-follow/beneath constraints; on Linux, `openat2` with `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS` (and where useful `RESOLVE_NO_MAGICLINKS`) can constrain resolution. Keep the resulting directory/file handles through the final operation; do not validate via a handle and then reopen by pathname.
4. Remember the boundary: pinning a leaf directory prevents later pathname redirection, but does not prove that leaf was beneath the intended root when acquired. Root acquisition and every descendant step need their own anchored guarantee. Audit lock-file identity, rename, cleanup, rollback, and metadata writers—not only the obvious read/write call.
5. Prefer a vetted capability abstraction for portability. State weaker platform/kernel fallback behavior explicitly; fail closed when the required guarantee is unavailable rather than silently falling back to a check-then-use pathname sequence.
6. Add deterministic adversarial tests at the acquisition/use seam: replace a component with a symlink or rename it after acquiring a handle; assert the pinned object receives the operation and an outside sentinel remains unchanged. A test where the symlink exists before the call tests rejection, not a race.
7. Report exactly what is protected, what remains pathname-based, which platforms were tested, and whether external/cooperating writers or network filesystems are outside the guarantee. Never claim TOCTOU is fixed based only on static checks or canonicalization.

Plain-language explanation: TOCTOU means “time of check to time of use.” A program checks that a directory is safe, an attacker replaces it before the write, and the program writes somewhere else. Explain the acronym and one concrete example before implementation jargon.
