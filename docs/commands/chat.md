# `plaesy chat`

Interactive chat with a configured provider. Chat supports persistent session goals, completion criteria, and automatic goal assessment after each provider response.

## Session goal

`/version` prints the Plaesy package version and host OS/architecture. Build revision is not included because this build does not embed one.

`/goal pause` stops automatic continuation without clearing goal. `/goal resume` resets continuation budget and resumes it. Ordinary user message also resumes a paused goal; slash commands remain control actions. At configured continuation limit, chat pauses instead of continuing automatically.

```text
/goal <objective>
/subgoal <criteria>
/subgoal clear
/goal
/goal clear
```

- `/goal <objective>` sets the session goal and starts work on it.
- `/subgoal <criteria>` appends a completion criterion to the active goal. The goal and criteria appear in subsequent prompts and are checked by the goal-completion judge.
- `/subgoal clear` removes all completion criteria while keeping the main objective. It reports when there are no criteria to clear.
- `/goal` shows the active goal, or reports that none is set.
- `/goal clear` removes the objective and its criteria.
- `/goal gate add <command> [args...]` adds a deterministic check, `/goal gate list` displays checks, `/goal gate remove <number>` removes one, and `/goal gate clear` removes all.

Configured gates run directly, without a shell, before the completion judge. Every command must exit with code 0. Gates require chat tools enabled with `--allow-writes`; each command has a maximum 5-minute timeout. A failed gate skips the judge and asks the agent to address the failure, subject to the bounded goal continuation limit. Gate configuration persists with saved sessions.

A subgoal requires an active goal. The command refuses to run otherwise. Adding or clearing criteria resets the completion judge state, so it reassesses the updated goal rather than reusing a previous completion result. Saved chat sessions persist goal text with their session metadata.

## Hooks

Lifecycle hooks may observe `pre_tool_call`, `post_tool_call`, `pre_llm_call`, and `post_llm_call`. `pre_tool_call` and `pre_llm_call` can block their action with `on_failure: "block"`; post hooks only report warnings. The `transform_llm_output` event can replace a completed, non-tool response by returning replacement text on stdout. Empty output or hook failure preserves original response. Hook input JSON is also written to stdin; transformation output is capped at 1 MB. Repository hooks require explicit approval; user hooks run as configured. Streaming responses are buffered until completion when a transform hook is configured; without transform hooks, streaming remains immediate. Goal-judge output is not transformed.

For all commands and provider options, run `plaesy chat --help`.
