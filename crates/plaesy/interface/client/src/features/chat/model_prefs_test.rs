use super::*;

#[test]
fn toggle_adds_then_removes_a_favorite() {
    let mut favorites = Vec::new();
    toggle_favorite(&mut favorites, "claude-a");
    assert_eq!(favorites, vec!["claude-a".to_owned()]);
    toggle_favorite(&mut favorites, "claude-a");
    assert!(favorites.is_empty());
}

#[test]
fn recent_puts_the_latest_first_without_duplicates_and_is_capped() {
    let mut recent = Vec::new();
    for name in ["m1", "m2", "m3", "m1"] {
        remember_recent(&mut recent, name);
    }
    assert_eq!(
        recent,
        vec!["m1".to_owned(), "m3".to_owned(), "m2".to_owned()]
    );

    for index in 0..10 {
        remember_recent(&mut recent, &format!("x{index}"));
    }
    assert_eq!(recent.len(), RECENT_LIMIT);
    assert_eq!(recent[0], "x9");
}

#[test]
fn search_ignores_case_and_surrounding_spaces() {
    assert!(matches("claude-sonnet-5", "SONNET"));
    assert!(matches("claude-sonnet-5", "  sonnet "));
    assert!(matches("claude-sonnet-5", ""));
    assert!(!matches("claude-sonnet-5", "haiku"));
}

#[test]
fn model_names_are_checked_before_use() {
    assert!(is_valid_name("claude-uji"));
    assert!(!is_valid_name("   "));
    assert!(!is_valid_name("a\nb"));
    assert!(!is_valid_name(&"x".repeat(129)));
}

#[test]
fn prefs_read_and_write_the_server_json_shape() {
    let body = serde_json::json!({ "favorites": ["claude-a", "", "a
b"], "recent": ["claude-b"] });
    let prefs = prefs_from_json(&body);
    assert_eq!(
        prefs.favorites,
        vec!["claude-a".to_owned()],
        "invalid names are dropped"
    );
    assert_eq!(prefs.recent, vec!["claude-b".to_owned()]);
    assert_eq!(
        prefs_from_json(&serde_json::json!({})),
        ModelPrefs::default()
    );
    assert_eq!(prefs_from_json(&prefs_to_json(&prefs)), prefs);
}
