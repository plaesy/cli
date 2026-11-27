# `mcp`

```bash

plaesy mcp [--root <project>]
```

Run a [Model Context Protocol](https://modelcontextprotocol.io) server over stdio for the project's `.plaesy/` folder. It exposes scoped list, read, and write tools for project state without the files being pasted into the chat.

Tools exposed:

- `plaesy_list` — list files under `.plaesy/` (relative path and size in bytes). Optional `path` argument.
- `plaesy_read` — read one text file under `.plaesy/` (`md`, `json`, `yaml`, `yml`, `txt`, `csv`, `toml`). Results are capped at 512 KB.
- `plaesy_write` — create or overwrite one text file under `.plaesy/` with `path` and `content`. Missing folders are created. Content is capped at 512 KB and written atomically.

Guarantees:

- Writes only through `plaesy_write`, and only text types listed above. Nothing is deleted.
- `analysis/` is refused for writes because `plaesy analyze` generates it.
- Paths are confined to `.plaesy/`. Absolute paths, `..` escapes and symlinks that point outside the folder are refused. A write never follows a symlink.
- stdout carries only protocol messages.

Register the MCP server as a local stdio command. Use an absolute project root so
each client sees the same `.plaesy/` folder regardless of its working directory:

```bash
codex mcp add plaesy-project -- plaesy mcp --root /absolute/path/to/project
claude mcp add plaesy-project -- plaesy mcp --root /absolute/path/to/project
```

For Hermes, add this to `~/.hermes/config.yaml` under `mcp_servers`:

```yaml
mcp_servers:
  plaesy-project:
    command: plaesy
    args: ["mcp", "--root", "/absolute/path/to/project"]
```

Use the installed binary's absolute path if `plaesy` is not on the client's `PATH`.
`plaesy mcp` serves project files; shared vault tools use `plaesy memory serve --mcp`
as described in [the memory MCP guide](../memory/mcp.md), or the HTTP wrapper below.

## Shared memory over HTTP

```bash
plaesy mcp memory serve --vault /absolute/path/to/vault [--port 9123]
```

This runs the shared memory vault (not a project's `.plaesy/` folder) as a Streamable HTTP
MCP server. It is a thin wrapper over `plaesy memory serve --mcp --transport http --port <n>`,
so the tools and client snippets are those of [the memory MCP guide](../memory/mcp.md).

- `--vault` is required. The server takes the vault's daemon lock. A second live writer for the
  same vault is refused with "memory daemon owns this vault".
- `--port` defaults to `9123`. Transport is always HTTP here; use `plaesy memory serve` for stdio.
- The endpoint is `http://127.0.0.1:<port>/mcp`. The `/mcp` path is required.
- The process runs in the foreground until it is terminated.

### Binding

The listener is fixed to `127.0.0.1`. No flag, config key, or environment variable selects
another address. Do not expose the port on a LAN, VPN, or WireGuard interface. For another
machine, use a tunnel or reverse proxy that runs on the same host as the server and forwards to
`127.0.0.1:<port>/mcp`, and terminate TLS there.

### Authentication

- Bearer authentication is optional. The token comes from the environment variable named by
  `[mcp] auth_token_env` in `config.toml`, which defaults to `PLAESY_MCP_TOKEN`. The
  `plaesy memory serve` command also accepts `--auth-token`; `plaesy mcp memory serve` does not.
- A token must be at least 32 bytes with no surrounding whitespace, or the server refuses to start.
- With no token, the server starts and logs a warning. Any local process can then call it, so set
  a token on any shared machine.
- When a token is set, every request needs `Authorization: Bearer <token>`. The comparison is
  constant-time. A missing or wrong token returns HTTP 401 before the MCP route runs.
- Origin: a request that carries an `Origin` header must come from `localhost`, `127.0.0.1`, or
  `[::1]`; other origins are rejected. A request without `Origin` (a CLI or a tunnel client) is not
  subject to this check.

### Differences from the project stdio server

| | `plaesy mcp [--root]` (project) | `plaesy mcp memory serve` (shared) |
|---|---|---|
| Scope | one project's `.plaesy/` folder | the shared vault |
| Transport | stdio; the client starts one process per project | HTTP; one long-running process serves all clients |
| Tools | `plaesy_list`, `plaesy_read`, `plaesy_write` | `memory_*` tools (search, remember, update, archive, and others) |
| Authentication | none; the client's process is the boundary | optional bearer token; loopback only |
| Lifecycle | the client starts and stops it | you start and stop it |

### Lifecycle commands

`plaesy mcp memory` also declares `start`, `stop`, `status`, and `uninstall`. In this build they
return the error "background memory MCP service is not available in this build". Run
`plaesy mcp memory serve` in the foreground, or supervise it with a user service or logon task as
described in [the memory MCP guide](../memory/mcp.md#process-lifecycle). `plaesy memory schedule`
runs periodic maintenance and does not keep the HTTP server alive.

## Protocol

- Transport: stdio, one JSON-RPC 2.0 message per line.
- Protocol version: negotiated. A supported version requested by the client is echoed back. Supported: `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`. For any other version the server answers with `2025-11-25` and the client decides whether to disconnect.
- Advertised capability: `tools` only (no resources, prompts or sampling).
- Errors: malformed requests (unknown tool, missing or mistyped argument, bad params) return a JSON-RPC error with code `-32602`. Unknown methods return `-32601`. Failures while running a valid tool call (file missing, path refused, size limit) return a normal result with `isError: true`.
- Tool annotations: `plaesy_list` and `plaesy_read` are `readOnlyHint: true`. `plaesy_write` is `destructiveHint: true` because it replaces existing content.
- Server info: name `plaesy`, version as reported by `plaesy --version`.
- Methods: `initialize`, `notifications/initialized`, `tools/list`, `tools/call`.

### Tool arguments

| Tool | Arguments | Required |
|------|-----------|----------|
| `plaesy_list` | `path`: folder relative to `.plaesy/` (empty = root) | none |
| `plaesy_read` | `path`: file relative to `.plaesy/`, e.g. `memory.md` | `path` |
| `plaesy_write` | `path`: file relative to `.plaesy/`, e.g. `memory/overview.md`; `content`: full new file content | `path`, `content` |

## Smoke test

Check the server responds without starting a client:

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | plaesy mcp
```

A healthy server replies to `initialize` with `serverInfo` and to `tools/list` with the three tools above.

## Troubleshooting

- **`plaesy install` fails with "Access is denied" on Windows.** A running `plaesy mcp` process holds the installed `plaesy.exe` open. Close the MCP client session (or stop the process) and run the install again.
- **Client shows no `plaesy` server.** Check that `plaesy` is on `PATH` and that `.mcp.json` contains the `plaesy` entry.
- **A tool returns an error for a path.** Paths must be relative and stay inside `.plaesy/`; `analysis/` is read-only for MCP writes.

See [command index](README.md).
