//! Logika murni halaman admin (ADR 0011): teks status, alasan tombol nonaktif, dan keadaan form.
//! Modul ini tanpa renderer, sehingga tesnya berjalan tanpa fitur `web`. `platform/web_admin`
//! memakai nilai dari sini untuk tampilan.

/// Status daftar organisasi sebelum sesi dimuat. Halaman ini memakai sign-in lewat BFF
/// (`/auth/login`), sehingga daftar baru terisi setelah sesi aktif (UX-ADMIN-002).
pub const ORGS_NOT_LOADED: &str =
    "Not loaded. Sign in to load the organizations this account can see.";

/// Alasan yang tampil di samping tombol aksi yang nonaktif (UX-ADMIN-001).
pub const NO_SESSION_REASON: &str =
    "You are not signed in, so these actions stay disabled. Sign in to continue.";

/// Gaya form admin (UX-ADMIN-006). Label bertumpuk di atas field, dengan jarak antar field.
/// Ditambahkan ke gaya halaman admin, bukan dipakai sebagai pengganti.
pub const FORM_STYLE: &str = r#"
.admin-form{display:grid;gap:10px;margin:12px 0 0;padding:14px;border:1px solid #dfe5e1;border-radius:10px;background:#fbfcfb}
.admin-form h3{margin:0;font-size:14px}
.admin-form label{display:grid;gap:4px;font-size:13px;color:#33413a}
.admin-form input,.admin-form select{min-height:44px;padding:8px 10px;border:1px solid #8a9a90;border-radius:8px;font:inherit;background:#fff;color:#1f2a24}
.admin-form button,.admin-actions button{justify-self:start;min-height:44px;padding:0 16px;border:0;border-radius:8px;background:#14694f;color:#fff;font:inherit;font-weight:600;cursor:pointer}
.admin-form button:disabled,.admin-actions button:disabled{background:#6b7770;color:#fff;cursor:not-allowed}
.action-reason{font-size:13px;color:#5c4a14;margin:0 0 8px}
"#;

/// Keadaan satu form atau satu daftar: sedang berjalan, hasil, dan galat. Setiap form punya
/// nilainya sendiri, sehingga satu permintaan tidak mengubah tombol atau hasil form lain
/// (UX-ADMIN-005).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormStatus {
    pub busy: bool,
    pub result: Option<String>,
    pub error: Option<String>,
}

impl FormStatus {
    /// Permintaan dimulai: tandai sibuk dan hapus hasil atau galat lama.
    pub fn start(&mut self) {
        self.busy = true;
        self.result = None;
        self.error = None;
    }

    /// Permintaan berhasil dengan pesan untuk form ini.
    pub fn succeed(&mut self, message: impl Into<String>) {
        self.busy = false;
        self.result = Some(message.into());
        self.error = None;
    }

    /// Permintaan gagal dengan galat untuk form ini.
    pub fn fail(&mut self, message: impl Into<String>) {
        self.busy = false;
        self.result = None;
        self.error = Some(message.into());
    }

    /// Selesai tanpa pesan, misalnya muat daftar. Galat yang sudah ada tidak dihapus.
    pub fn done(&mut self) {
        self.busy = false;
    }
}

/// Alasan tombol aksi nonaktif. `None` bila sesi aktif dan aksi boleh dijalankan.
#[must_use]
pub fn action_block_reason(signed_in: bool) -> Option<&'static str> {
    if signed_in {
        None
    } else {
        Some(NO_SESSION_REASON)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_ux_admin_002_not_loaded_copy_points_to_sign_in() {
        assert!(
            ORGS_NOT_LOADED.contains("Sign in"),
            "copy does not explain how to load: {ORGS_NOT_LOADED}"
        );
    }

    #[test]
    fn gap_ux_admin_006_forms_have_stacked_labels_and_field_styles() {
        assert!(FORM_STYLE.contains(".admin-form{"), "no form block rule");
        assert!(
            FORM_STYLE.contains(".admin-form label{display:grid"),
            "label not stacked"
        );
        assert!(FORM_STYLE.contains(".admin-form input"), "no input rule");
        assert!(FORM_STYLE.contains(".admin-form button"), "no button rule");
    }

    #[test]
    fn gap_bug_admin_001_role_form_has_its_own_workspace_field() {
        // Signal dibaca dari sumber halaman: membutuhkan runtime Dioxus untuk diuji langsung.
        // Setiap input menulis ke satu signal saja. Form buat workspace memakai `workspace`,
        // form role memakai `role_workspace`.
        let source = include_str!("../../platform/web_admin.rs");
        assert_eq!(
            source
                .matches("|event| workspace.set(event.value())")
                .count(),
            1,
            "more than one input writes the shared workspace signal"
        );
        assert_eq!(
            source
                .matches("|event| role_workspace.set(event.value())")
                .count(),
            1,
            "role form has no workspace field of its own"
        );
    }

    #[test]
    fn form_status_keeps_busy_and_result_to_one_form() {
        let mut create = FormStatus::default();
        let other = FormStatus::default();
        create.start();
        assert!(create.busy);
        assert!(!other.busy, "another form became busy");
        create.succeed("Organization created.");
        assert!(!create.busy);
        assert_eq!(create.result.as_deref(), Some("Organization created."));
        assert_eq!(other.result, None);
        create.start();
        create.fail("Request failed.");
        assert!(!create.busy);
        assert_eq!(create.result, None);
        assert_eq!(create.error.as_deref(), Some("Request failed."));
    }

    #[test]
    fn gap_ux_admin_005_forms_do_not_share_busy_or_result() {
        // Diperiksa dari sumber: satu signal busy/result/error untuk semua form adalah sumber gap.
        let source = include_str!("../../platform/web_admin.rs");
        for shared in ["let mut busy =", "let mut result =", "let mut error ="] {
            assert!(
                !source.contains(shared),
                "one shared signal remains: {shared}"
            );
        }
    }

    #[test]
    fn gap_ux_admin_001_disabled_actions_say_why() {
        assert_eq!(action_block_reason(false), Some(NO_SESSION_REASON));
        assert_eq!(action_block_reason(true), None);
    }
}
