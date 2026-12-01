# Headroom: gap analysis

- **Upstream revision:** `3fc26bae0e49a135eb09870c383af44c6caeba4f`.
- **Ledger:** [README](../../headroom/README.md). The only ledger with a leaf table (`HDR-LIB-001` to `HDR-TEL-001`).
- **Rows:** 48. belum 43, sebagian 5. No `ada`.
- **Disposition:** LLM and agent context compression (most of it), cache, CCR, proxy, and memory are in domain. The TypeScript SDK and the telemetry beacon are partly in domain.

## Verified sebagian

Evidence read from the notes in the [inventory](../../headroom/features/README.md). Paths are relative to `crates/plaesy/`.

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| HDR-007 | Log compressor: repeated lines counted, errors kept, head and tail kept | `support/common/src/trimmer/layer1.rs` (`compress_lines`, `dedupe_runs`, `compress_test_results`), `layer1_test.rs` | No JSON, code, or image compressor |
| HDR-027 | `GET /health` returns the status | `interface/cli/src/cli/remote.rs:217` (`Routed::Health`), `remote_test.rs:82` | No separate liveness and readiness |
| HDR-038 | Memory tools: save, search, update, delete, list | `adapter/memory/src/mcp/mod.rs:49,140,205` (`memory_search`, `memory_remember`, `memory_update`), `mcp_test.rs`; `memory_archive` (`:220`) | Delete is an archive, not a permanent delete; list does not exist yet as an MCP tool |
| HDR-041 | Hybrid relevance of BM25 and embeddings with adaptive alpha | `adapter/memory/src/search/ranking.rs:50-51` (`vector_weight: 0.7`, `keyword_weight: 0.3`), `search_test.rs:63-64,95` | Fixed weights; no adaptive alpha for queries containing IDs |
| HDR-043 | Token savings per run and cumulative total | `support/common/src/trimmer/stats.rs` (`add_record`, `report`), `stats_test.rs:20` (`records_accumulate_and_report_totals`) | Estimate `ceil(len/4)`; no dollar cost |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| Content compression | 13 | in domain, partial | `trimmer/layer1.rs` covers only logs and test output; JSON, code, images, HTML, and cross-turn dedup do not exist |
| Operations | 7 | in domain, partial | `/health` (sebagian); `/stats`, `/metrics`, `/dashboard`, rate limit, cost, and output shaper do not exist. `analysis/src/reach/ratelimit.rs` is an outbound limiter, not an inbound one (ledger note) |
| Library | 4 | in domain | No offline switch (`HEADROOM_OFFLINE`) |
| Agents and MCP | 4 | in domain | `headroom_compress`, `headroom_retrieve`, `headroom_stats` tools do not exist; `wrap` and `unwrap` do not exist |
| Memory | 3 | in domain, partial | Sync to an external backend does not exist |
| Cache | 3 | in domain | No semantic cache or prefix cache |
| CCR | 3 | in domain | No original-content store with hash keys and a `retrieve` tool |
| Proxy | 2 | in domain | No `chat/completions`, `v1/messages`, or `/v1/compress` routes in `interface/http/src` (checked) |
| Telemetry | 1 | in domain, partial | `interface/cli/src/cli/telemetry.rs` (local opt-in, no network) |
| SDK | 1 | out of domain | TypeScript SDK |
| Savings | 1 | in domain, partial | `stats.rs`; no dollar cost |
| Shared context | 1 | in domain | `relay` is not compressed context |

## Discrepancies

- **Ledger method:** the ledger states that HDR-010, HDR-036, HDR-046, and HDR-047 are based only on test names or documents. Their contents need reading.
- **Match without a test:** `plaesy trim` (Layer 1) is for logs and test output only. The ledger records it separately, pending an owner decision.
- **No RP in the ledger:** the RP column is `UNKNOWN` because the RP-001..046 table is not in the checkout.
