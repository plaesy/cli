use super::*;

#[test]
fn decode_reads_the_settings_and_ignores_a_missing_endpoint() {
    let body = json!({ "provider": "anthropic", "model": "claude-test", "api_key_set": true });
    let view = decode(&body).expect("decode");
    assert_eq!(view.provider, "anthropic");
    assert_eq!(view.model, "claude-test");
    assert_eq!(view.endpoint, "");
    assert!(view.api_key_set);
}

#[test]
fn decode_refuses_a_response_without_the_provider() {
    let body = json!({ "model": "m" });
    assert!(decode(&body).is_err());
}

#[test]
fn update_body_omits_an_empty_key_so_the_stored_one_stays() {
    let body = update_body("openai", "gpt-test", "", "   ", false);
    assert_eq!(body["provider"], "openai");
    assert!(body.get("api_key").is_none(), "{body}");
}

#[test]
fn update_body_sends_a_typed_key_trimmed() {
    let body = update_body("anthropic", "m", "", " sk-123 ", false);
    assert_eq!(body["api_key"], "sk-123");
}

#[test]
fn key_status_matches_the_provider_and_the_stored_state() {
    assert_eq!(
        key_status("ollama", false),
        "Ollama lokal tidak memakai API key."
    );
    assert_eq!(
        key_status("anthropic", true),
        "API key sudah tersimpan. Kosongkan kolom ini untuk memakainya."
    );
    assert_eq!(key_status("openai", false), "API key belum tersimpan.");
}

#[test]
fn providers_match_the_server_list() {
    assert_eq!(PROVIDERS, ["anthropic", "openai", "ollama"]);
}

#[test]
fn thinking_flag_is_decoded_and_sent() {
    let body = json!({ "provider": "anthropic", "model": "m", "thinking": true });
    assert!(decode(&body).expect("decode").thinking);
    let missing = json!({ "provider": "anthropic", "model": "m" });
    assert!(!decode(&missing).expect("decode").thinking);
    assert_eq!(
        update_body("anthropic", "m", "", "", true)["thinking"],
        true
    );
}

#[test]
fn key_badge_is_short_and_matches_the_status() {
    assert_eq!(key_badge("anthropic", true), "Tersimpan");
    assert_eq!(key_badge("anthropic", false), "Belum tersimpan");
    assert_eq!(key_badge("ollama", false), "Lokal");
}
