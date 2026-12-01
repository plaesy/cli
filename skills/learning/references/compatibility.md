# Agent Skills Compatibility

Checked 2026-11-10. This describes documented filesystem-based agent runtimes, not every AI model API or hosted chat product.

## Portable source

The shared `SKILL.md` follows the open Agent Skills specification: a skill directory with `SKILL.md`, required `name` and `description` metadata, and optional supporting files. Keep the shared workflow in plain Markdown; avoid vendor-specific frontmatter, commands, tools, and assumptions about automatic selection.

The personal `~/.agents/skills/` and project `.agents/skills/` locations are recognized by several current runtimes, including Codex, Gemini CLI, Cursor, OpenCode, Junie, GitHub Copilot, and VS Code's Local harness. Exact support varies by product surface, especially for remote and cloud sessions.

| Runtime | Documented skill location | Notes |
| --- | --- | --- |
| OpenAI Codex | Personal `~/.agents/skills/`; project `.agents/skills/` | Also supports direct skill invocation and a skill picker. |
| GitHub Copilot | Personal `~/.agents/skills/` or `~/.copilot/skills/`; project `.agents/skills/`, `.github/skills/`, or `.claude/skills/` | Copilot decides whether to use a skill based on the prompt and description. Cloud surfaces may need skills in a repository or dotfiles configuration. |
| Gemini CLI | Personal `~/.agents/skills/`; project `.agents/skills/` | These are aliases alongside Gemini's native directories. `/skills` manages discovered skills; activation and consent behavior are Gemini-specific. |
| Cursor | Personal `~/.agents/skills/`; project `.agents/skills/` | Cursor also reads its native and Claude/Codex skill directories. Cloud Agents require their own skill sync or project setup. |
| OpenCode | Global `~/.agents/skills/`; project `.agents/skills/` | These are compatibility locations alongside OpenCode's native directories. |
| JetBrains Junie | Personal `~/.agents/skills/`; project `.agents/skills/` | Also has native `.junie/skills/` and `~/.junie/skills/` locations. |
| Anthropic Claude Code | Personal `~/.claude/skills/`; project `.claude/skills/` | Claude Code documents symlinked skill folders, so a link can expose the shared source without maintaining another copy. Claude cloud/Cowork sessions use account-synced skills rather than local personal files. |

## Setup and invocation

1. Keep one canonical copy directly under `~/.agents/skills/learning-loop/` for runtimes that scan the shared location. Put the skill folder directly beneath the skills root to avoid relying on recursive category discovery.
2. For a runtime that does not scan `~/.agents/skills/`, use its documented native location. Prefer a symlink when the runtime supports it; otherwise copy the skill and keep that copy synchronized with the canonical source.
3. Use the host's own skill picker or invocation syntax. The open format does not standardize `/skill-name`, `$skill-name`, or automatic activation. If the host lacks filesystem-based Agent Skills, its caller must load these instructions through that host's supported skill, plugin, or prompt mechanism.
4. Verify discovery in a fresh session for each target runtime. Discovery only makes a skill available; it does not guarantee automatic selection for every relevant request.

### Manual invocation

Use the current host's documented syntax; there is no cross-agent command shared by the format:

| Runtime | Manual invocation |
| --- | --- |
| OpenAI Codex | `$learning-loop` or select it from `/skills`. |
| Claude Code | `/learning-loop`. |
| GitHub Copilot | Mention `/learning-loop` in the prompt where supported; `/skills` lists and manages skills in the CLI. |
| Cursor | `/learning-loop` or `@learning-loop`. |
| Gemini CLI | Ask explicitly to use the `learning-loop` skill; `/skills` manages discovered skills, but is not a portable per-skill command. |
| OpenCode | Ask explicitly to use the `learning-loop` skill; otherwise OpenCode selects skills by relevance. |
| JetBrains Junie | `/learning-loop` or `$learning-loop`. |

## Limits

“All providers” cannot be guaranteed by a single local folder. A model provider API does not necessarily read local files; the agent runtime must discover and load the skill. Cloud agents may not have access to local personal directories. For a workflow that must run at task closeout, add a persistent instruction or lifecycle hook for each host that supports it; skill compatibility alone does not guarantee a post-task trigger.

## Official references

- [Agent Skills specification](https://agentskills.io/specification)
- [OpenAI: Build skills](https://developers.openai.com/plugins/build/skills)
- [VS Code: Use Agent Skills](https://code.visualstudio.com/docs/agent-customization/agent-skills)
- [Anthropic: Claude Code skills](https://code.claude.com/docs/en/skills)
- [Google: Gemini CLI Agent Skills](https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/using-agent-skills.md)
- [GitHub: Agent skills for Copilot](https://docs.github.com/en/copilot/concepts/customizations/agent-skills)
- [Cursor: Skills](https://prod.cursor.com/help/customization/skills)
- [OpenCode: Skills](https://opencode.ai/docs/skills/)
- [JetBrains: Agent Skills](https://junie.jetbrains.com/docs/agent-skills.html)
