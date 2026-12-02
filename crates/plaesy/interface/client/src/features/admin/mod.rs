//! Logika murni halaman admin (ADR 0011): teks status, alasan tombol nonaktif, dan keadaan form.
//! Modul ini tanpa renderer, sehingga tesnya berjalan tanpa fitur `web`. `platform/web_admin`
//! memakai nilai dari sini untuk tampilan.

/// Status daftar organisasi sebelum dimuat. Tidak boleh menyebut langkah login, karena halaman
/// ini tidak menawarkan login (UX-ADMIN-002).
pub const ORGS_NOT_LOADED: &str = "Not loaded. The list loads once an admin session is configured.";

/// Pesan status saat URL API admin belum diset saat build (UX-ADMIN-003).
pub const API_URL_MISSING: &str =
    "Admin API URL is not configured. Set PLAESY_ADMIN_API_BASE_URL at build time.";

/// Alasan yang tampil di samping tombol aksi yang nonaktif (UX-ADMIN-001).
pub const NO_SESSION_REASON: &str =
    "No admin session is available yet, so these actions stay disabled.";

/// Gaya form admin (UX-ADMIN-006). Label bertumpuk di atas field, dengan jarak antar field.
/// Ditambahkan ke gaya halaman admin, bukan dipakai sebagai pengganti.
pub const FORM_STYLE: &str = r#"
.admin-form{display:grid;gap:12px;margin:18px 0 0;padding:18px;border:1px solid #e2e8e3;border-radius:12px;background:#fff}
.admin-form h3{margin:0;font-size:15px}
.admin-form label{display:grid;gap:6px;font-size:13px;color:#3d4a43}
.admin-form input,.admin-form select{padding:9px 11px;border:1px solid #c9d3cc;border-radius:8px;font:inherit;background:#fff;color:#17211d}
.admin-form button,.admin-actions button{justify-self:start;padding:9px 16px;border:0;border-radius:8px;background:#177758;color:#fff;font:inherit;font-weight:600;cursor:pointer}
.admin-form button:disabled,.admin-actions button:disabled{background:#b9c4bd;cursor:not-allowed}
.action-reason{font-size:13px;color:#695d43;margin:8px 0 0}
"#;

/// Pesan untuk area status bila URL API belum diset. `None` bila API sudah diset.
#[must_use]
pub fn api_missing_notice(api_configured: bool) -> Option<&'static str> {
    if api_configured {
        None
    } else {
        Some(API_URL_MISSING)
    }
}

/// Alasan tombol aksi nonaktif. `None` bila aksi aktif.
#[must_use]
pub fn action_block_reason(auth_ready: bool, api_configured: bool) -> Option<&'static str> {
    if !auth_ready {
        Some(NO_SESSION_REASON)
    } else if !api_configured {
        Some(API_URL_MISSING)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_ux_admin_002_not_loaded_copy_names_no_sign_in_step() {
        assert!(
            !ORGS_NOT_LOADED.contains("Sign in"),
            "copy names a sign-in step: {ORGS_NOT_LOADED}"
        );
        assert!(ORGS_NOT_LOADED.contains("session"));
    }

    #[test]
    fn gap_ux_admin_003_missing_api_url_is_named_in_status() {
        assert_eq!(api_missing_notice(false), Some(API_URL_MISSING));
        assert_eq!(api_missing_notice(true), None);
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
    fn gap_ux_admin_001_disabled_actions_say_why() {
        assert_eq!(action_block_reason(false, true), Some(NO_SESSION_REASON));
        assert_eq!(action_block_reason(false, false), Some(NO_SESSION_REASON));
        assert_eq!(action_block_reason(true, false), Some(API_URL_MISSING));
        assert_eq!(action_block_reason(true, true), None);
    }
}
