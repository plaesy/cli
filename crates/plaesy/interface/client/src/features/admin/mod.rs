//! Logika murni halaman admin (ADR 0011): teks status, alasan tombol nonaktif, dan keadaan form.
//! Modul ini tanpa renderer, sehingga tesnya berjalan tanpa fitur `web`. `platform/web_admin`
//! memakai nilai dari sini untuk tampilan.

/// Status daftar organisasi sebelum dimuat. Tidak boleh menyebut langkah login, karena halaman
/// ini tidak menawarkan login (UX-ADMIN-002).
pub const ORGS_NOT_LOADED: &str = "Not loaded. The list loads once an admin session is configured.";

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
}
