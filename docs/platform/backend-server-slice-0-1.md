# Backend server: slice 0–1 status

This note records the scope and implementation status of the proposed `/v1` backend server work. It is not an approval to expose a remote service or a claim that the feature is present in `main`.

## Branch status

The implementation and detailed slice plan are on the separate backend-server PR branch, not in `origin/main` as of the baseline used for this note. The existing `plaesy remote serve` command is a different task-board API and must not be confused with the proposed `plaesy server` command. Update this status when the implementation is integrated or superseded.

The detailed plan and threat model are maintained with the backend-server change under `.plaesy/plan/plaesy-backend-server/` on that branch. Slice 0 covers the plan and threat model; slice 1 covers the CLI server entry point and listener bind gate. Later slices remain planned work and must not be represented as implemented.

## Slice 1 behavior recorded on the PR branch

- `plaesy server` assembles the SQLite document store and HTTP router.
- The listener defaults to loopback. A non-loopback bind requires `allow_non_loopback` and `tls_terminated_upstream`, and is rejected while authentication is inactive. These opt-ins do not themselves provide authentication or authorization.
- CORS origins are syntax-validated from configuration, but no CORS middleware is installed in the router; configuration does not add CORS response headers or enforce an origin allowlist.
- Document routes do not yet have device authentication or tenant authorization. Those are later slices, not capabilities of slice 1.

Do not use this listener for remote access or treat its configuration as a security boundary. The exact current behavior must be rechecked against the implementation before deployment or before updating this note.

## Integration and release documentation

When the implementation is integrated into `main`, reconcile this status with the code and update `CHANGELOG.md` in the same change. Until then, the changelog should not present the unmerged server as an available `main` feature. Decisions about tenant ownership, identity, authorization, and deployment remain subject to the open decision gates in [`decisions.md`](decisions.md).
