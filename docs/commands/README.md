# CLI command reference

Command behavior and options are described in the pages below. The executable is authoritative for the command tree: run `plaesy --help` and `plaesy <command> --help` for the installed version.

| Command | Documentation |
|---|---|
| `acp` | [Agent Client Protocol server](acp.md) |
| `advisor` | [Advisor](advisor.md) |
| `agent serve` | [Agent relay server](agent.md) |
| `analyze` | [Analyze a project](analyze.md) |
| `approvals` | [Approvals for external actions](approvals.md) |
| `audit` | [Authorization audit trail](audit.md) |
| `automation` | [Scheduled agent prompts](automation.md) |
| `codegen` | [Generate code from flow IR](codegen.md) |
| `chat` | [Interactive chat and session goals](chat.md) |
| `chat-history` | [Saved chat history](chat.md) |
| `chat-schedule` | [Scheduled chat sessions](schedules.md) |
| `dashboard` | [Offline project dashboard](dashboard.md) |
| `decisions` | [Decisions](decisions.md) |
| `delegate` | [Delegate to a configured model provider](delegate.md) |
| `subagent` | [Background, batch, and resumable subagents](subagent.md) |
| `design`, `doc` | [Design and document workflows](design-and-doc.md) |
| `doctor` | [Check provider/platform health](doctor.md) |
| `export` | [Task and run exports](export.md) |
| `files` | [Advisory file claims](files.md) |
| Evaluation note (not a CLI command) | [Search evaluation](eval.md) |
| `gateway` | [Local relay message gateway](agent.md) |
| `governance` | [Task assignment and run governance](governance.md) |
| `harness` | [Agent harness discovery](harness.md) |
| `images` | [Image generation](images.md) |
| `import` | [Import schemas and source into IR](import.md) |
| `init` | [Initialize project metadata](init.md) |
| `install`, `uninstall`, `repair`, `upgrade`, `version`, `update` | [Lifecycle verification](install-lifecycle.md); [install](install.md), [uninstall](uninstall.md), [repair](repair.md), [upgrade](upgrade.md) |
| `loop` | [Run an iteration loop](loop.md) |
| `logs` | [Read local diagnostic trace events](logs.md) |
| `mcp` | [MCP server](mcp.md) |
| `memory` | [Memory subsystem CLI](memory.md) |
| `notify` | [Local durable notifications](notify.md) |
| `onboard` | [First-run memory setup](memory.md) |
| `openapi` | [Generate OpenAPI from API IR](openapi.md) |
| `operator` | [Operator](operator.md) |
| `os-automation` | [Permission-gated OS automation](os-automation.md) |
| `portfolio` | [Project portfolio workflows](portfolio.md) |
| `presentation` | [Presentation workflows](presentation.md) |
| `principal` | [Register project principals and roles](principal.md) |
| `projects` | [Local project registry](projects.md) |
| `reach` | [External data sources](reach.md) |
| `relay` | [Durable direct messaging between agents](relay.md) |
| `remote` | [Read-only HTTP status and task API](remote.md) |
| `run` | [Run lifecycle](run.md) |
| `security` | [Local configuration security scan](security.md) |
| `server` | [Document API server](server.md) |
| `sessions` | [Session status registry](sessions.md) |
| `skills` | [List and sync agent skills](skills.md) |
| `status` | [Status](status.md) |
| `tasks` | [Task lifecycle](tasks.md) |
| `telemetry` | [Local telemetry summary](telemetry.md) |
| `triage` | [Local redacted diagnostics bundle](triage.md) |
| `trim` | [Trim context and output](trim.md) |
| `validate` | [Validation](validate.md) |
| `voice` | [Parse voice text into task command](voice.md) |
| `web` | [Build and serve the web client](web.md) |
| `work` | [External tracker links and status](work.md) |
| `workflow` | [Evidence-backed workflow runner](workflow.md) |
| `workspace` | [Project workspaces](workspace.md) |
| `worktree` | [Git worktree sessions](worktree.md) |

The index intentionally groups `agent serve` under `agent.md`, `design` and `doc` under `design-and-doc.md`, and install lifecycle commands under `install-lifecycle.md`. `help` is built-in CLI help and has no separate reference page.

Commands may have nested subcommands; see the individual reference and the command's `--help` output. For setup and navigation across the complete documentation tree, see the [documentation index](../README.md).
