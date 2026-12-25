# `plaesy chat`

Interactive chat with a configured provider. Chat supports persistent session goals, completion criteria, automatic goal assessment after each provider response, and repository instruction files.

## MCP servers

`/mcp` lists configured servers; `/mcp call <server> <tool> <json>` calls a tool allowed by the active role and server policy. `/reload-mcp` rereads repository and user MCP configuration during the session. Reload is atomic: if either configuration fails to read or parse, the current server list stays active. Add the command after editing `.plaesy/config.toml` or `~/.plaesy/config.toml`.

## Repository context

Chat loads the user's `~/.plaesy/SOUL.md` as an untrusted identity section at the start of the system prompt. It also loads `AGENTS.md` and `.cursorrules` files from the Git repository root through the configured project directory as untrusted project guidance. Each file is read with a 20,000-byte cap; oversized files are truncated at a valid UTF-8 boundary. Combined context is capped at 39,000 bytes. Context is treated as untrusted project guidance and cannot override system or user instructions. `/context` checks loaded identity and repository instruction text for common prompt-injection phrases and reports matching phrases as heuristic warnings; it does not block or modify context files. User messages may include whitespace-delimited `@path` or `@file:path` references to attach UTF-8 files under the Git repository. Add `:N` or `:N-M` to select an inclusive, 1-indexed line range. Canonical paths must remain inside the repository; credential-like files are rejected, and each file is capped at 20,000 bytes. `@diff` and `@staged` attach unstaged or staged Git diffs, capped at 39,000 bytes. All attached contents are marked untrusted and count toward a 39,000-byte combined limit. Binary files and `@url` are not supported.

## Agent tools

The agent can use workspace-bounded file read/list/write, approval-gated terminal commands, plan/queue updates, and opt-in web fetch/search. `web_fetch` reads at most 16 KiB plus one byte to detect truncation. `web_search` reads at most 16 KiB plus one byte from each subprocess output stream before truncating. Terminal commands are not workspace-confined and receive no provider API keys.

## Context window

The context limit defaults to 32,000 tokens. Set `PLAESY_CONTEXT_WINDOW_TOKENS` to a positive integer when using a model with a different context window. `/context` labels a valid override as `pinned` and the default as `fallback`; automatic compaction uses the same effective limit. Invalid or zero values fall back to 32,000. This is an operator-provided limit; Plaesy does not discover each provider/model's actual window automatically.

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

`/subagent <task>` runs a bounded child session in a detached worktree under
`.plaesy/subagents/`. The child needs chat tools with `--allow-writes`; its
worktree is not merged automatically. `/subagent list` reads the durable
`.plaesy/subagents/runs.jsonl` ledger and prints the recorded lifecycle entries.

Configured gates run directly, without a shell, before the completion judge. Every command must exit with code 0. Gates require chat tools enabled with `--allow-writes`; each command has a maximum 5-minute timeout. A failed gate skips the judge and asks the agent to address the failure, subject to the bounded goal continuation limit. Gate configuration persists with saved sessions.

A subgoal requires an active goal. The command refuses to run otherwise. Adding or clearing criteria resets the completion judge state, so it reassesses the updated goal rather than reusing a previous completion result. Saved chat sessions persist goal text with their session metadata.

## Hooks

Lifecycle hooks may observe `pre_tool_call`, `post_tool_call`, `pre_llm_call`, and `post_llm_call`. `pre_tool_call` and `pre_llm_call` can block their action with `on_failure: "block"`; post hooks only report warnings. `pre_tool_call` may replace a tool call by returning a JSON object on stdout; the replacement is validated before execution. `post_tool_call` observes the outcome without changing it. `transform_tool_result` may replace successful tool output; tool errors remain unchanged. The `transform_llm_output` event can replace a completed, non-tool response by returning replacement text on stdout. Empty output or hook failure preserves original response. Hook input JSON is also written to stdin; transformation output is capped at 1 MB. Repository hooks require explicit approval; user hooks run as configured. Streaming responses are buffered until completion when a transform hook is configured; without transform hooks, streaming remains immediate. Goal-judge output is not transformed.

For all commands and provider options, run `plaesy chat --help`.
