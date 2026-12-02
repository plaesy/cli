//! Logika murni halaman admin (ADR 0011): teks status, alasan tombol nonaktif, dan keadaan form.
//! Modul ini tanpa renderer, sehingga tesnya berjalan tanpa fitur `web`. `platform/web_admin`
//! memakai nilai dari sini untuk tampilan.

/// Status daftar organisasi sebelum dimuat. Tidak boleh menyebut langkah login, karena halaman
/// ini tidak menawarkan login (UX-ADMIN-002).
pub const ORGS_NOT_LOADED: &str = "Not loaded. The list loads once an admin session is configured.";

/// Pesan status saat URL API admin belum diset saat build (UX-ADMIN-003).
pub const API_URL_MISSING: &str =
    "Admin API URL is not configured. Set PLAESY_ADMIN_API_BASE_URL at build time.";

/// Pesan untuk area status bila URL API belum diset. `None` bila API sudah diset.
#[must_use]
pub fn api_missing_notice(api_configured: bool) -> Option<&'static str> {
    if api_configured {
        None
    } else {
        Some(API_URL_MISSING)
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
}
