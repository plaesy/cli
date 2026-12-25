//! Palet warna aplikasi web. Satu-satunya tempat nilai hex untuk warna navy/teks/aksen; semua CSS
//! lain (`STYLE`, `EXTRA_STYLE`, `FORM_STYLE`, token shadcn) merujuk ke variabel di sini lewat
//! `var(--…)`. Dengan begitu mengubah satu warna cukup di satu baris.

/// Variabel CSS palet, disuntikkan sekali per halaman (lihat `platform/web/mod.rs` dan
/// `platform/web_admin.rs`).
pub const PALETTE: &str = ":root{\
--bg:#111B2B;\
--surface:#172438;\
--surface-2:#202E43;\
--surface-3:#293A4C;\
--line:#344254;\
--line-strong:#2C3B4E;\
--text:#E9EEF7;\
--text-soft:#CFDBEA;\
--text-muted:#9EB0C1;\
--text-strong:#D3E7FC;\
--accent:#69D9BA;\
--brand:#69D9BA;\
--blue:#7BA7FF}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variable_the_css_uses_is_defined_in_the_palette() {
        for name in [
            "--bg",
            "--surface",
            "--surface-2",
            "--surface-3",
            "--line",
            "--line-strong",
            "--text",
            "--text-soft",
            "--text-muted",
            "--text-strong",
            "--accent",
            "--blue",
        ] {
            assert!(
                PALETTE.contains(&format!("{name}:")),
                "{name} tidak didefinisikan"
            );
        }
    }
}
