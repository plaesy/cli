# plaesy work

`plaesy work` links a Plaesy task to one item in an external work-management system (ClickUp, Jira Cloud, or OpenProject), reads that system's items, and pushes a task's status to it. Plaesy stays the source of truth. The design is in [ADR 0014](../../.plaesy/decisions/0014-work-management-adapter.md).

Nothing is sent by default. The integration runs only when the config sets `enabled = true`. With `enabled = false` (the default) every command stops before any network request.

## Config

The default file is `.plaesy/work.toml`. Pass another with `--config <FILE>`.

```toml
enabled = true
provider = "clickup"
base_url = "https://api.clickup.com"
container = "901"
token_env = "PLAESY_CLICKUP_TOKEN"
status_map = [
  { plaesy = "doing", external = "in progress" },
  { plaesy = "done", external = "complete" },
]
```

| Field | Meaning |
|---|---|
| `enabled` | `true` to run. Defaults to `false`. |
| `provider` | `clickup`, `jira`, or `openproject`. |
| `base_url` | `https://` origin without a path. `http://` is accepted only for `127.0.0.1` and `localhost`. |
| `container` | ClickUp: list ID. Jira: project key. OpenProject: project ID. Letters, digits, `-`, and `_` only. |
| `token_env` | Name of the environment variable that holds the token. The token itself is never written to a file. |
| `email` | Jira only: account email for Basic authentication. Required for Jira. |
| `status_map` | Plaesy status to provider status. ClickUp and Jira use the status name. OpenProject uses the numeric status ID. |

Plaesy statuses in `status_map` are `backlog`, `doing`, `review`, and `done`. A status that is not in the map is refused before any request.

### Providers

| Provider | Auth | Read | Push status |
|---|---|---|---|
| ClickUp (API v2) | Personal token in `Authorization` (no `Bearer`) | `GET /api/v2/list/{id}/task` | `PUT /api/v2/task/{id}` |
| Jira Cloud (REST v3) | Basic `email:api-token` | `POST /rest/api/3/search/jql` | Finds the transition whose target is the mapped status name, then `POST .../transitions` |
| OpenProject (API v3) | Basic `apikey:<key>` | `GET /api/v3/projects/{id}/work_packages` | `GET` for `lockVersion`, then `PATCH /api/v3/work_packages/{id}` |

Limit: `list` reads one page, at most 100 items. A longer result is refused with an error. It is never cut off silently. Jira and OpenProject read the item's transitions or lock version before a push, so the push can fail with a conflict or a missing transition.

## Commands

```sh
plaesy work list                              # read the container's items
plaesy work link TASK-ID 86a1                 # link one task to one external item
plaesy work push TASK-ID                      # push the task's folder status
plaesy work push TASK-ID --status doing       # push an explicit status
plaesy work unlink TASK-ID                    # remove the link
```

- `TASK-ID` is the task folder name under `.plaesy/tasks/<status>/`. A task that does not exist is refused.
- `push` needs a link and a mapped status. Without `--status` it uses the task's folder status, which must be one of the four mapped statuses.
- `list` prints tab-separated columns: external ID, remote status, Plaesy status (`-` when unmapped), and title.

## Links and secrets

- Links are kept in `.plaesy/work-links.json` (override with `--links`). A task has at most one link. The file is local to the machine. Do not commit it unless you want the link shared.
- Set the token in the environment, for example `export PLAESY_CLICKUP_TOKEN=...`. Error messages name the variable, but never print its value.

## Not covered

- Creating, commenting on, or deleting items.
- Syncing fields other than status, or any automatic conflict resolution. A push overwrites the remote status.
- Pagination beyond one page (see Limit above).
- Automatic identity mapping. Assignee is shown for context only.
