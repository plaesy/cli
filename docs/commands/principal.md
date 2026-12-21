# `plaesy principal`

Register project principals and assign roles. Roles are `owner`, `operator`, or `none`.

- `add` registers a principal with a role.
- `set-role` changes the role of a registered principal.

Pass `--principal <id>` or set `PLAESY_PRINCIPAL` as the caller identity where required. Principal IDs are self-declared, not authenticated; do not treat this registry alone as proof of identity. Run `plaesy principal <command> --help` for exact options.
