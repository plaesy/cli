# `plaesy skills`

List and sync skills across agent providers (`claude`, `codex`, `agents`, and `hermes`), and manage bundles loaded in interactive chat with `/bundle <name>`.

- `list` lists skills by provider.
- `sync` copies skills that exist in one provider but not another.
- `bundle list` lists stored bundles.
- `bundle create <name> <skill>... [--description TEXT] [--instruction TEXT] [--overwrite]` saves a bundle.
- `bundle delete <name>` removes a bundle.

Bundles live in `<skills-dir>/skill-bundles/<name>.yaml`. The skills directory follows `--dir`, `PLAESY_SKILLS_DIR`, configured `skills.dir`, then `~/.plaesy/skills`. Bundle names and member names may contain ASCII letters, digits, `-`, and `_`. Create requires at least one unique member; each member must exist in the skills directory. Existing bundles need `--overwrite`. Duplicate member names in stored YAML are rejected. Bundle YAML symlinks are rejected for read, write, and delete. During chat, `/bundle <name>` adds available member skill text and optional instruction to the session's system messages. Missing members are skipped and reported; invocation fails if no listed skill loads. `/bundle` without a name shows an error.

Sync changes local provider skill files. Review source and destination before running it. Run `plaesy skills <command> --help` for exact provider and path options.
