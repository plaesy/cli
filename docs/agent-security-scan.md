# Agent and harness configuration scan

Run `plaesy security scan [--root PATH] [--json]` to inspect recognized local agent configuration without executing hooks or MCP servers. With no root it scans the current directory. Discovery covers common instruction files (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.cursorrules`), MCP JSON files, and bounded files beneath `.claude`, `.cursor`, `.codex`, `.opencode`, `agents`, `.agents`, and `skills`. Symlinks are skipped, including recognized root-level files and configuration directories. Unreadable discovered files fail the scan rather than being silently skipped.

Findings include severity, stable rule ID, relative path, and line when available. `SEC001` detects secret-like values, which are never included in output. `PERM001` flags broad permission patterns; `HOOK001` detects selected shell/pipeline hazards; `MCP001` flags mutable package launchers or insecure remote patterns; `MCP002` flags plaintext HTTP endpoints; `CFG001` reports malformed JSON/JSONC/TOML; JSONC line/block comments and trailing commas are accepted. Finding paths redact sensitive-looking filename components. High and critical findings yield a nonzero exit status. `--json` emits a JSON array.

This deterministic scanner is a review aid, not a guarantee of safety. It is intentionally conservative and does not execute, resolve, or validate harness-specific semantics; findings may need human review and patterns can be missed.

The rule concepts were informed by ECC's AgentShield overview in the canonical [affaan-m/ECC](https://github.com/affaan-m/ECC) repository (checked 2026-11-30); this implementation is an independent Plaesy adaptation.
