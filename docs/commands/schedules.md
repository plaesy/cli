# Scheduled work

Plaesy has three schedulers. Each one runs a different kind of job, so pick by what you want to run.

| Command | Runs | Stored in | Started by |
|---|---|---|---|
| `automation` | A saved agent prompt, on a cron expression or an interval such as `30m` | `.plaesy/automations/` | `automation run-due`, called by an OS timer or by hand |
| `chat-schedule` | A saved `/goal` chat session, resumed with `plaesy chat --resume` | The chat session file | An OS timer that `chat-schedule install` registers |
| `memory schedule` | Memory maintenance: `index`, `hygiene`, `missing`, `curate` | The memory config and the memory database | `memory schedule once` (for example from Task Scheduler) or `memory schedule run` |

- Use `automation` for a prompt that should run again on its own schedule.
- Use `chat-schedule` to keep one `/goal` chat session moving between runs.
- Use `memory schedule` only for vault upkeep. It never sends a prompt to an agent.

Schedules in `automation` are evaluated in UTC. Each scheduler records its last run before it starts, so an overlapping timer does not run the same job twice.

Run `plaesy automation --help`, `plaesy chat-schedule --help`, or `plaesy memory schedule --help` for the options of each command.
