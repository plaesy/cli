//! Pilihan model di composer: favorit dan model yang terakhir dipakai. Disimpan di server (`/v1/chat/models`),
//! bukan di browser, supaya tetap ada saat browser atau perangkat berganti. Murni tanpa I/O.

/// Jumlah model terakhir yang diingat. Sama dengan batas di server.
pub const RECENT_LIMIT: usize = 6;

/// Favorit dan model terakhir dipakai, sesuai bentuk JSON `GET /v1/chat/models`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelPrefs {
    pub favorites: Vec<String>,
    pub recent: Vec<String>,
}

/// Membaca `{"favorites": [...], "recent": [...]}`. Kunci yang hilang berarti daftar kosong, dan
/// entri yang bukan nama model yang valid dibuang.
#[must_use]
pub fn prefs_from_json(body: &serde_json::Value) -> ModelPrefs {
    let list = |key: &str| -> Vec<String> {
        body.get(key)
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .filter(|name| is_valid_name(name))
                    .map(|name| name.trim().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    ModelPrefs {
        favorites: list("favorites"),
        recent: list("recent"),
    }
}

/// Bentuk JSON untuk `PUT /v1/chat/models`.
#[must_use]
pub fn prefs_to_json(prefs: &ModelPrefs) -> serde_json::Value {
    serde_json::json!({ "favorites": prefs.favorites, "recent": prefs.recent })
}

/// Menambah model ke favorit, atau menghapusnya bila sudah ada.
pub fn toggle_favorite(favorites: &mut Vec<String>, model: &str) {
    match favorites.iter().position(|m| m == model) {
        Some(index) => {
            favorites.remove(index);
        }
        None => favorites.push(model.to_owned()),
    }
}

/// Menaruh model di depan daftar terakhir dipakai. Tanpa duplikat, dibatasi `RECENT_LIMIT`.
pub fn remember_recent(recent: &mut Vec<String>, model: &str) {
    recent.retain(|m| m != model);
    recent.insert(0, model.to_owned());
    recent.truncate(RECENT_LIMIT);
}

/// Cocok bila pencarian kosong, atau bila nama model mengandung teks pencarian (tanpa peduli huruf besar).
#[must_use]
pub fn matches(model: &str, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    needle.is_empty() || model.to_lowercase().contains(&needle)
}

/// Nama model yang boleh dipilih: 1–128 karakter, tanpa karakter kontrol.
#[must_use]
pub fn is_valid_name(model: &str) -> bool {
    let trimmed = model.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= 128 && !trimmed.chars().any(char::is_control)
}

#[cfg(test)]
#[path = "model_prefs_test.rs"]
mod model_prefs_test;
