# `plaesy workspace`

Group registered Plaesy projects into named workspaces.

- `create` creates an empty workspace group.
- `delete` deletes a group; registered projects remain registered.
- `add` adds a project root to a group, registering it first. The current project is the default.
- `remove` removes a project by ID or path.
- `list` lists groups or one group's projects; missing roots are marked `missing`.

```sh
plaesy workspace create <NAME>
plaesy workspace add <NAME> [PATH]
plaesy workspace remove <NAME> <ID_OR_PATH>
plaesy workspace list [NAME]
plaesy workspace delete <NAME>
```

Omitting `PATH` for `add` uses the current project root; `list` without a name lists groups. `delete` removes group membership only, not project data. Run `plaesy workspace <command> --help` for exact arguments.
