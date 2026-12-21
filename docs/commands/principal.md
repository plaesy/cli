# `plaesy principal`

Register principals in the current project and assign roles. Roles are `owner`, `operator`, or `none` (`none` means no role).

```sh
plaesy principal add <ID> --role <ROLE> [--principal <CALLER>]
plaesy principal set-role <ID> --role <ROLE> [--principal <CALLER>]
```

Both commands require a caller principal through `--principal <CALLER>` or `PLAESY_PRINCIPAL`; omitting both returns an error. `add` registers the ID and role. If the project has no owner, adding its first owner is the bootstrap and does not require an existing owner to authorize it, but caller identity is still required. Other role changes require an owner caller. `set-role` changes the role of an already registered principal.

Principal IDs are self-declared, not authenticated; do not treat this registry alone as proof of identity. Run `plaesy principal <command> --help` for exact options.
