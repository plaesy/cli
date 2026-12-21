# `plaesy notify`

Store and manage durable notifications locally. Supported kinds: `input-needed`, `ready-to-merge`, `merged`, and `closed`.

- `add` records a notification.
- `ls` lists notifications oldest first; `--unread` filters unread entries.
- `read` marks one notification (`--id`) or all (`--all`) as read. It does not delete them.
- `clear` deletes one notification (`--id`) or all (`--all`).

Run `plaesy notify <command> --help` for exact arguments. `clear` is destructive.
