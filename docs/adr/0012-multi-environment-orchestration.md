# ADR 0012: Orkestrasi multi-lingkungan (multi-VPS, multi-device)

- Status: diterima lewat delegasi owner (2026-11-27, dapat dicabut; lihat `docs/platform/decisions.md`). Bagian yang masih terbuka ada di Open items.
- Tanggal: 2026-11-27
- Pengambil keputusan: owner (belum ada persetujuan eksplisit untuk topologi ini)
- Berlaku untuk: `plaesy-interface-cli` (perintah `env`, `agent serve`), `plaesy-adapter-relay`
- Menggantikan: -
- Digantikan oleh: -
- Terkait: ADR 0003, `docs/platform/agent-protocol-design.md`, `docs/platform/agent-collaboration.md`, `docs/platform/cli.md`, `docs/platform/feature-inventory/agent-orchestrator.md`

## Ringkasan

- Orchestrator berjalan di satu server (hub). Worker berjalan di laptop atau VPS lain dan dial keluar ke orchestrator. Orchestrator tidak perlu bisa menjangkau worker, dan worker tidak perlu membuka port masuk. Ini karena laptop biasanya berada di belakang NAT.
- Irisan pertama hanya mencakup registri lingkungan, endpoint node, spawn sesi terdaftar, dan daftar agregat. Shared worktree, sinkronisasi berkas, TLS bawaan, dan HA tidak termasuk.

## Konteks

Agent Orchestrator (OrchestratorInc) menjalankan banyak worker di satu mesin dengan worktree git, lalu memantau CI dan review. Plaesy sudah punya relay SQLite lokal, protokol agen dengan token bearer (`plaesy agent serve`), dan Agent Card. Semuanya masih satu host. `docs/platform/agent-collaboration.md` dan `decisions.md` menahan implementasi shared/remote sampai owner memutuskan tenant model, identity, batas tulis bersama, dan namespace CLI. Keputusan di ADR ini adalah default yang didelegasikan supaya irisan pertama bisa dikerjakan. Gate itu belum dianggap selesai.

## Keputusan

1. **Topologi: orchestrator sebagai hub, worker dial keluar (pull).** Orchestrator menyimpan daftar worker, antrean tugas, dan status sesi sebagai sumber kebenaran. Worker memegang workspace dan proses agen lokalnya. Worker menghubungi orchestrator, mengambil tugas, lalu melaporkan status. Worker tidak pernah dipanggil langsung oleh orchestrator. Tidak ada mesh antar-worker.
2. **Instance tunggal, satu operator.** Satu control node dipakai satu pengguna. Tidak ada tenant atau organisasi. Ini bertentangan dengan gate tenant model di `decisions.md`, sehingga hanya berlaku untuk irisan ini dan harus diperiksa ulang sebelum multi-user.
3. **Transport: HTTP JSON, bearer token per worker.** Worker memakai long-poll keluar ke `/v1/...` orchestrator. Token berbeda untuk tiap worker, dan orchestrator menolak token yang sudah dicabut. Tidak memakai provisioning lewat SSH. Mode push (`plaesy agent serve` yang dipanggil orchestrator) tetap tersedia sebagai opsi untuk VPS yang bisa dijangkau langsung. Mode ini bukan jalur utama.
4. **TLS bukan tanggung jawab server.** Node yang diakses lintas jaringan harus berada di belakang reverse proxy dengan TLS atau tunnel. Dokumentasi deployment mencakup langkah itu. Server tidak mengimplementasikan TLS sendiri pada irisan ini.
5. **Kredensial disimpan sebagai referensi.** Profil lingkungan hanya menyimpan nama variabel environment yang berisi token (`token_env`). Token tidak pernah masuk ke file profil atau output. Penyimpanan keyring ditunda.
6. **Jaringan opt-in.** Control node tidak menghubungi lingkungan mana pun kecuali lingkungan itu ditambahkan lewat `env add` dan dipilih lewat `--env`. Ini mengikuti aturan jaringan 2026-11-23 di `CLAUDE.md`.
7. **Spawn pada irisan ini hanya mendaftarkan sesi.** Node menerima `POST` yang mencatat sesi dengan `harness`, `worktree`, dan `state = registered`. Menjalankan harness di PTY, termasuk ConPTY di Windows, belum termasuk. Output dan status sesi nyata menunggu adapter runtime.
8. **Kegagalan dilaporkan, tidak disembunyikan.** Daftar agregat menandai node yang tidak terjangkau sebagai `unreachable` dengan alasan. Node itu tidak dihapus dari hasil.

## Konsekuensi

- Control node dan node memakai protokol yang sama. Versi dan kapabilitas dicek lewat `GET /v1/capabilities` sebelum mutasi.
- Relay SQLite tetap lokal di tiap node. Tidak ada database yang diekspos ke jaringan.
- Pesan antar-lingkungan hanya lewat HTTP ke endpoint node yang sudah ada. Tidak ada antrean lintas-host. Delivery semantics tetap mengikuti `agent-protocol-design.md`: ack berarti diterima, bukan berhasil.

## Di luar cakupan

- Shared worktree dengan penulisan bersamaan (gate implementasi di `decisions.md`).
- Sinkronisasi berkas atau git antar-host.
- Failover, replikasi, dan HA.
- Spawn PTY nyata dan status aktivitas sesi.
- Keyring dan rotasi token otomatis.

## Open items

1. Owner belum menyetujui topologi, tenant model, dan transport. Semua keputusan di atas dapat dicabut.
2. Format profil lingkungan final (lokasi file, nama field) mengikuti `docs/platform/cli.md` dan belum dibekukan.
3. Pemilihan keyring dan TLS terminator per profil deployment.
