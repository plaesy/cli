//! Teks antarmuka editor flow sebagai fungsi dan konstanta murni.
//!
//! Semua teks yang tampil di permukaan editor (palet, tombol, judul, pesan status, dan panel
//! masalah) diambil dari modul ini, sehingga renderer web dan tes memakai sumber yang sama.

use super::layout::LayoutError;
use super::model::LocalIssue;
use super::reducer::{Action, ActionError};

pub const PALETTE_HEADING: &str = "PALET NODE";
pub const INSPECTOR_HEADING: &str = "Inspektor";
pub const ZOOM_OUT_LABEL: &str = "Perkecil";
pub const ZOOM_IN_LABEL: &str = "Perbesar";
pub const UNDO_LABEL: &str = "Batalkan";
pub const REDO_LABEL: &str = "Ulangi";
pub const VALIDATE_LABEL: &str = "Validasi";
pub const SAVE_DRAFT_LABEL: &str = "Simpan draf";
pub const SELECTED_HEADING: &str = "MODUL TERPILIH";
/// Atribut ARIA untuk baris status. Nilainya dipakai renderer agar pesan aksi diumumkan ke
/// teknologi bantu (UX-UI-003).
pub const STATUS_LINE_ROLE: &str = "status";
pub const STATUS_LINE_LIVE: &str = "polite";

/// Pesan status awal editor. Menyebut tombol simpan dengan labelnya, dan menyatakan tempat
/// penyimpanan yang aktif.
#[must_use]
pub fn initial_status(server_available: bool) -> String {
    let storage = if server_available {
        SAVED_TO_SERVER
    } else {
        "Tersimpan ke sesi (server tidak tersedia)"
    };
    format!("Perubahan baru tersimpan setelah {SAVE_DRAFT_LABEL} · {storage}")
}

/// Pesan setelah draf tersimpan di server HTTP.
pub const SAVED_TO_SERVER: &str = "Tersimpan ke server HTTP";
/// Pesan setelah server menolak atau tidak menjawab simpan. Draf tetap ada di penyimpanan sesi.
pub const SAVE_TO_SERVER_FAILED: &str = "Gagal menyimpan ke server; draf tetap ada di sesi ini";

/// Apakah editor memakai server HTTP sebagai penyimpanan. Itu hanya bila API dikonfigurasi dan
/// server menjawab probe saat aplikasi dimuat. Tanpa salah satunya, penyimpanan sesi dipakai.
#[must_use]
pub fn use_http_store(api_configured: bool, server_answered: bool) -> bool {
    api_configured && server_answered
}

/// Label palet untuk jenis modul `kind`. Jenis yang tidak dikenal memakai `kind` apa adanya.
#[must_use]
pub fn palette_label(kind: &str) -> &str {
    match kind {
        "action" => "Aksi",
        "branch_one" => "Cabang",
        "approval" => "Persetujuan",
        "for_each" => "Untuk setiap",
        "subflow" => "Subflow",
        _ => kind,
    }
}

/// Pesan untuk satu masalah validasi lokal.
#[must_use]
pub fn describe(issue: &LocalIssue) -> String {
    match issue {
        LocalIssue::EmptyId => "Modul belum punya id".to_owned(),
        LocalIssue::DuplicateId(id) => format!("Id ganda: {id}"),
        LocalIssue::UnknownSource { module, source } => {
            format!("{module} merujuk ke {source} yang tidak dikenal")
        }
        LocalIssue::Cycle(ids) => format!(
            "Tata letak tidak bisa dihitung untuk modul {}: ada siklus, atau modul ini bergantung pada siklus",
            ids.join(", ")
        ),
    }
}

/// Baris jumlah di header daftar flow. Flow yang tidak bisa dibaca disebut terpisah.
#[must_use]
pub fn flow_count_line(readable: usize, unreadable: usize) -> String {
    if unreadable == 0 {
        format!("{readable} flow tersimpan di sesi ini")
    } else {
        format!("{readable} flow tersimpan di sesi ini · {unreadable} tidak bisa dibaca")
    }
}

/// Keterangan untuk flow yang ada di daftar tetapi tidak bisa dibaca.
pub const UNREADABLE_FLOW_NOTE: &str = "Tidak bisa dibaca: dokumen rusak atau tidak bisa dimuat";

/// Keterangan ketika tata letak otomatis gagal dan kanvas memakai kisi sementara (UX-UI-005).
#[must_use]
pub fn layout_fallback_notice(error: &LayoutError) -> String {
    format!("Tata letak otomatis tidak tersedia ({error}); modul ditampilkan dalam kisi sementara.")
}

/// Pesan status setelah aksi editor berhasil.
#[must_use]
pub fn action_message(action: &Action) -> String {
    match action {
        Action::AddModule(module) => format!("Modul {} ditambahkan", module.id),
        Action::RemoveModule(id) => format!("Modul {id} dihapus"),
        Action::RenameModule { from, to } => format!("Modul {from} diganti menjadi {to}"),
        Action::Connect { to, input, .. } => format!("Input {input} di {to} diubah"),
    }
}

/// Pesan status ketika aksi editor ditolak.
#[must_use]
pub fn error_message(error: &ActionError) -> String {
    match error {
        ActionError::NotFound(id) => format!("Modul {id} tidak ditemukan"),
        ActionError::AlreadyExists(id) => format!("Id {id} sudah dipakai"),
        ActionError::SelfReference(id) => {
            format!("Modul {id} tidak bisa disambung ke dirinya sendiri")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_ux_ui_005_pemakaian_kisi_sementara_diberi_tahu() {
        let notice = layout_fallback_notice(&LayoutError::Cycle(vec!["m2".into(), "m3".into()]));
        assert!(notice.contains("kisi sementara"), "{notice}");
        assert!(
            notice.contains("siklus dependensi pada modul: m2, m3"),
            "{notice}"
        );
    }

    #[test]
    fn gap_ux_ui_003_baris_status_diumumkan_ke_teknologi_bantu() {
        assert_eq!(STATUS_LINE_ROLE, "status");
        assert_eq!(STATUS_LINE_LIVE, "polite");
    }

    #[test]
    fn gap_ux_ui_001_teks_editor_satu_bahasa_indonesia() {
        assert_eq!(PALETTE_HEADING, "PALET NODE");
        assert_eq!(INSPECTOR_HEADING, "Inspektor");
        assert_eq!(ZOOM_OUT_LABEL, "Perkecil");
        assert_eq!(ZOOM_IN_LABEL, "Perbesar");
        assert_eq!(UNDO_LABEL, "Batalkan");
        assert_eq!(REDO_LABEL, "Ulangi");
        assert_eq!(VALIDATE_LABEL, "Validasi");
        assert_eq!(SAVE_DRAFT_LABEL, "Simpan draf");
        assert_eq!(SELECTED_HEADING, "MODUL TERPILIH");
        assert_eq!(
            flow_count_line(1, 1),
            "1 flow tersimpan di sesi ini · 1 tidak bisa dibaca"
        );
        assert_eq!(
            initial_status(false),
            "Perubahan baru tersimpan setelah Simpan draf · Tersimpan ke sesi (server tidak tersedia)"
        );
        assert_eq!(palette_label("action"), "Aksi");
        assert_eq!(palette_label("branch_one"), "Cabang");
        assert_eq!(palette_label("approval"), "Persetujuan");
        assert_eq!(palette_label("for_each"), "Untuk setiap");
        assert_eq!(palette_label("subflow"), "Subflow");
        assert_eq!(describe(&LocalIssue::EmptyId), "Modul belum punya id");
        assert_eq!(
            describe(&LocalIssue::DuplicateId("m1".into())),
            "Id ganda: m1"
        );
        assert_eq!(
            error_message(&ActionError::NotFound("m9".into())),
            "Modul m9 tidak ditemukan"
        );
        assert_eq!(
            describe(&LocalIssue::UnknownSource {
                module: "m2".into(),
                source: "m9".into()
            }),
            "m2 merujuk ke m9 yang tidak dikenal"
        );
    }

    #[test]
    fn gap_bug_ui_001_editor_uses_http_store_when_the_probe_answers() {
        assert!(use_http_store(true, true));
        assert!(!use_http_store(true, false), "no server answered the probe");
        assert!(!use_http_store(false, true), "no API URL is configured");
        let status = initial_status(use_http_store(true, true));
        assert!(status.ends_with(SAVED_TO_SERVER), "{status}");
        assert!(!status.contains("tidak tersedia"), "{status}");
        let fallback = initial_status(use_http_store(true, false));
        assert!(fallback.contains("server tidak tersedia"), "{fallback}");
    }
}
