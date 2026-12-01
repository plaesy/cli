"""Hermes bridge to the local Agent Orchestrator CLI.

The plugin intentionally uses only documented AO CLI commands. It does not
call AO's private HTTP API or run a background service. Destructive operations
(spawn/kill) are not exposed.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

try:
    from tools.registry import tool_error
except ImportError:  # pragma: no cover - exercised outside Hermes
    def tool_error(message: str, **extra: Any) -> str:
        return json.dumps({"error": str(message), **extra}, ensure_ascii=False)


def _ao_binary() -> str:
    """Resolve the AO executable without invoking a shell."""
    configured = os.environ.get("AO_CLI_BIN")
    if configured:
        path = Path(configured).expanduser()
        if path.is_file():
            return str(path)
        raise FileNotFoundError(f"AO_CLI_BIN does not exist: {path}")
    resolved = shutil.which("ao")
    if resolved:
        return resolved
    raise FileNotFoundError("Could not find ao; set AO_CLI_BIN or add ao to PATH")


def _run_ao(args: list[str], timeout: int = 30) -> str:
    """Run one bounded AO command and return its output."""
    try:
        result = subprocess.run(
            [_ao_binary(), *args],
            capture_output=True,
            check=False,
            text=True,
            timeout=timeout,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return tool_error(f"AO command failed: {error}")
    if result.returncode:
        message = result.stderr.strip() or result.stdout.strip()
        return tool_error(message or f"AO exited with status {result.returncode}")
    return result.stdout.strip()


def _register(ctx: Any, name: str, description: str, schema: dict, handler: Any) -> None:
    ctx.register_tool(
        name=name,
        toolset="ao-bridge",
        schema=schema,
        handler=handler,
        description=description,
    )


def register(ctx: Any) -> None:
    """Register the bounded local AO CLI tools."""
    empty = {"type": "object", "properties": {}, "required": []}
    _register(
        ctx,
        "ao_status",
        "Get local AO daemon readiness and port.",
        empty,
        lambda **_: _run_ao(["status", "--json"]),
    )
    _register(
        ctx,
        "ao_sessions",
        "List AO sessions, optionally filtered by project id.",
        {
            "type": "object",
            "properties": {"project": {"type": "string"}},
            "required": [],
        },
        lambda project=None, **_: _run_ao(
            ["session", "ls", "--json", *( ["--project", project] if project else [])]
        ),
    )
    _register(
        ctx,
        "ao_projects",
        "List projects registered in AO.",
        empty,
        lambda **_: _run_ao(["project", "ls", "--json"]),
    )
    _register(
        ctx,
        "ao_send",
        "Send a message to an explicitly identified AO session.",
        {
            "type": "object",
            "properties": {
                "session_id": {"type": "string", "minLength": 1},
                "message": {"type": "string", "minLength": 1},
                "steer": {"type": "boolean"},
            },
            "required": ["session_id", "message"],
        },
        lambda session_id, message, steer=False, **_: _run_ao(
            [
                "send",
                "--session",
                session_id,
                "--message",
                message,
                *( ["--steer"] if steer else []),
            ],
            timeout=60,
        ),
    )
    _register(
        ctx,
        "ao_doctor",
        "Run AO's diagnostic checks.",
        empty,
        lambda **_: _run_ao(["doctor"], timeout=90),
    )
