# Plaesy CLI documentation

Use this index to find documentation for the **currently implemented CLI**. The platform design is a separate, proposed target and must not be read as a description of shipped features.

## Get started

- Install and build: follow the repository's top-level `README.md`.
- Verify the installation with `plaesy status` and `plaesy --help`.
- [CLI command index](commands/README.md)
- [Memory subsystem guide](features/memory/overview.md)

## Command references

Each page documents one command and its supported options. For the authoritative current command tree, run `plaesy --help` or `plaesy <command> --help`.

- [Commands index](commands/README.md)
- [Memory command reference](commands/memory.md)
- [Task commands](commands/tasks.md)
- [Portfolio workflows](commands/portfolio.md)
- [External work-management integration](commands/work.md) — opt-in; see provider and credential constraints.

## Memory subsystem

- [Overview](features/memory/overview.md)
- [Setup and vault selection](features/memory/setup.md)
- [Command reference](features/memory/reference.md)
- [Operations](features/memory/operations.md)
- [API and protocols](features/memory/api.md)
- [Graph guide](features/memory/graph.md)
- [MCP integration](features/memory/mcp.md)
- [Architecture](features/memory/architecture.md)

Other memory documents include design assessments and evaluation artifacts; they are not substitutes for the current command help.

## Platform design (proposed)

See [platform design index](platform/README.md). These documents describe goals and open design decisions, not implemented CLI behavior.

- [PostgreSQL runtime and production baseline](platform/decisions/postgresql-runtime-and-production-baseline.md) — approved persistence and deployment-direction baseline; production enablement still requires evidence gates.

## Security and release evidence

- [Rust security and release gates](rust-security-release-gates.md) — separates enforced CI configuration from proposed policy and outstanding approval/evidence gaps.

## Local capacity evidence

- [Hardware capacity baseline (2026-12-10)](hardware-capacity-baseline-2026-12-10.md) — measured local development/test capacity only; deployment capacity remains `UNKNOWN`.

## Local development and PostgreSQL operations

- [PostgreSQL via FlyEnv](development/postgresql-flyenv.md) — local setup and integration-test workflow.
- [PostgreSQL backup, restore, and migration recovery](development/postgresql-backup-restore-recovery.md) — disposable-database drills; does not claim production backup or RPO/RTO.
- [PostgreSQL production readiness gate](development/postgresql-production-readiness-gate.md) — evidence requirements; does not authorize deployment or external effects.

## Documentation status

This documentation is under active reconciliation with the CLI. If a page and `plaesy --help` disagree, treat the executable's help as the current command-surface authority and report the discrepancy for correction. Do not infer that an undocumented capability exists.
