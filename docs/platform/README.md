# Platform design and evidence

This directory contains proposed architecture, contracts, decisions, and audit evidence for Plaesy's replacement platform. It is not a catalog of shipped CLI behavior. Treat status and approval statements in each document as authoritative; proposals do not authorize implementation or deployment.

## Start here

- [Decision register](decisions.md) — proposal status and owner decisions.
- [First replacement vertical slice](decisions/first-replacement-vertical-slice.md) — scoped delivery direction.
- [Rust domain architecture and deployment boundaries](decisions/rust-domain-architecture-and-deployment-boundaries.md) — architectural boundaries.
- [PostgreSQL runtime and production baseline](decisions/postgresql-runtime-and-production-baseline.md) — persistence/deployment baseline and required gates.

## Contracts

- [Tenancy HTTP API v1](contracts/tenancy-http-api-v1.md)
- [Project/task/run contract v1](decisions/project-task-run-contract-v1.md)
- [Project/task/run artifact event contract v1](contracts/project-task-run-artifact-event-v1.md)
- [Session-store operation inventory v1](contracts/session-store-operation-inventory-v1.md)
- [Data portability and source migration v1](contracts/data-portability-source-migration-v1.md)
- [Data-portability decision](decisions/data-portability-source-migration-contract-v1.md)

## Architecture and validation evidence

- [Rust domain architecture and deployment approval boundary](decisions/adr-rust-domain-architecture-and-deployment-approval-boundary.md)
- [Rust domain architecture validation evidence](decisions/rust-domain-architecture-validation-evidence.md)
- [Realtime WebSocket RPC](realtime-ws-rpc.md)
- [Workflow acceptance crosswalk](workflow-acceptance-crosswalk.md)

## Capability audits and inventories

- [Canonical cross-incumbent capability inventory](canonical-cross-incumbent-capability-inventory.md)
- [Inventory validation notes](canonical-cross-incumbent-capability-inventory-validation.md)
- [Hermes agent parity inventory](hermes-agent-parity-inventory.md)
- [Creative-authoring product audit](audits/creative-authoring-products.md)
- [DeckCraft audit](audits/deckcraft.md)
- [WordCraft audit](audits/wordcraft.md)

## Status discipline

Distinguish implemented behavior from proposed contracts, source evidence, and tests. A passing scoped check does not establish production readiness, deployment approval, or complete product parity. Re-check each document's current status, evidence, and owner approvals before relying on it.
