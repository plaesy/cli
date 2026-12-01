# Headroom: gap analysis

- **Revisi upstream:** `3fc26bae0e49a135eb09870c383af44c6caeba4f`.
- **Ledger:** [README](../../headroom/README.md). Satu-satunya ledger dengan tabel leaf (`HDR-LIB-001` sampai `HDR-TEL-001`).
- **Baris:** 48. belum 43, sebagian 5. Tidak ada `ada`.
- **Disposisi:** kompresi konteks LLM dan agen (sebagian besar), cache, CCR, proxy, dan memori dalam domain. SDK TypeScript dan telemetri beacon sebagian.

## Sebagian terverifikasi

Bukti dibaca dari catatan di [inventori](../../headroom/features/README.md). Path relatif terhadap `crates/plaesy/`.

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| HDR-007 | Kompresor log: baris berulang dihitung, error dipertahankan, head dan tail dipertahankan | `support/common/src/trimmer/layer1.rs` (`compress_lines`, `dedupe_runs`, `compress_test_results`), `layer1_test.rs` | Tidak ada kompresor JSON, kode, atau gambar |
| HDR-027 | `GET /health` mengembalikan status | `interface/cli/src/cli/remote.rs:217` (`Routed::Health`), `remote_test.rs:82` | Tidak ada liveness dan readiness terpisah |
| HDR-038 | Tool memori: simpan, cari, perbarui, hapus, daftar | `adapter/memory/src/mcp/mod.rs:49,140,205` (`memory_search`, `memory_remember`, `memory_update`), `mcp_test.rs`; `memory_archive` (`:220`) | Hapus berupa arsip, bukan hapus permanen; daftar belum ada sebagai tool MCP |
| HDR-041 | Relevansi hibrida BM25 dan embedding dengan alpha adaptif | `adapter/memory/src/search/ranking.rs:50-51` (`vector_weight: 0.7`, `keyword_weight: 0.3`), `search_test.rs:63-64,95` | Bobot tetap, tanpa alpha adaptif untuk query berisi ID |
| HDR-043 | Penghematan token per eksekusi dan total kumulatif | `support/common/src/trimmer/stats.rs` (`add_record`, `report`), `stats_test.rs:20` (`records_accumulate_and_report_totals`) | Estimasi `ceil(len/4)`; tidak ada biaya dolar |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| Kompresi konten | 13 | dalam, parsial | `trimmer/layer1.rs` hanya log dan output tes; JSON, kode, gambar, HTML, dedup lintas giliran belum |
| Operasional | 7 | dalam, parsial | `/health` (sebagian); `/stats`, `/metrics`, `/dashboard`, rate limit, biaya, output shaper belum. `analysis/src/reach/ratelimit.rs` adalah pembatas keluar, bukan masuk (catatan ledger) |
| Library | 4 | dalam | Tidak ada saklar offline (`HEADROOM_OFFLINE`) |
| Agen dan MCP | 4 | dalam | Tool `headroom_compress`, `headroom_retrieve`, `headroom_stats` belum; `wrap` dan `unwrap` belum |
| Memori | 3 | dalam, parsial | Sinkronisasi ke backend eksternal belum |
| Cache | 3 | dalam | Tidak ada cache semantik atau cache prefix |
| CCR | 3 | dalam | Tidak ada penyimpanan asli dengan kunci hash dan tool `retrieve` |
| Proxy | 2 | dalam | Tidak ada rute `chat/completions`, `v1/messages`, atau `/v1/compress` di `interface/http/src` (dicek) |
| Telemetri | 1 | dalam, parsial | `interface/cli/src/cli/telemetry.rs` (opt-in lokal, tanpa jaringan) |
| SDK | 1 | luar | SDK TypeScript |
| Penghematan | 1 | dalam, parsial | `stats.rs`; tanpa biaya dolar |
| Konteks bersama | 1 | dalam | `relay` bukan konteks terkompresi |

## Diskrepansi

- **Metode ledger:** ledger menyatakan HDR-010, HDR-036, HDR-046, dan HDR-047 hanya didasarkan pada nama tes atau dokumen. Perlu dibaca isinya.
- **Padanan tanpa tes:** `plaesy trim` (Layer 1) hanya untuk log dan output tes. Ledger mencatatnya terpisah, sesuai keputusan pemilik yang belum diambil.
- **Ledger tidak punya RP:** kolom RP `UNKNOWN` karena tabel RP-001..046 tidak ada di checkout.
