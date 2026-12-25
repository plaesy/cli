use super::*;
use plaesy_interface_http::ws::Thinking;

fn store() -> (tempfile::TempDir, SettingsStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = SettingsStore::new(dir.path().to_path_buf());
    (dir, store)
}

fn update(provider: &str, key: Option<&str>) -> ChatSettingsUpdate {
    ChatSettingsUpdate {
        provider: provider.to_owned(),
        model: "claude-test".to_owned(),
        endpoint: String::new(),
        api_key: key.map(str::to_owned),
        thinking: false,
    }
}

#[test]
fn defaults_apply_before_anything_is_saved() {
    let (_dir, store) = store();
    let settings = store.read().expect("read");
    assert_eq!(settings.provider, "anthropic");
    assert_eq!(settings.model, DEFAULT_MODEL);
    assert!(!settings.api_key_set);
}

#[test]
fn update_then_read_reports_the_saved_values_without_the_key() {
    let (_dir, store) = store();
    let saved = store
        .update(update("anthropic", Some("sk-test-123")))
        .expect("update");
    assert_eq!(saved.provider, "anthropic");
    assert_eq!(saved.model, "claude-test");
    assert!(saved.api_key_set);
    let serialized = serde_json::to_string(&saved).expect("json");
    assert!(
        !serialized.contains("sk-test-123"),
        "key leaked: {serialized}"
    );
}

#[test]
fn the_key_is_written_to_the_env_file_and_not_to_config() {
    let (dir, store) = store();
    store
        .update(update("anthropic", Some("sk-test-123")))
        .expect("update");
    let config = std::fs::read_to_string(dir.path().join("config.toml")).expect("config");
    assert!(!config.contains("sk-test-123"), "key in config: {config}");
    let env = std::fs::read_to_string(dir.path().join(".env")).expect("env");
    assert!(env.contains("ANTHROPIC_API_KEY=sk-test-123"), "{env}");
}

#[test]
fn an_empty_key_keeps_the_stored_one() {
    let (_dir, store) = store();
    store
        .update(update("anthropic", Some("sk-first")))
        .expect("first");
    let saved = store.update(update("anthropic", Some(""))).expect("second");
    assert!(saved.api_key_set);
    assert_eq!(
        store.env_value("ANTHROPIC_API_KEY").as_deref(),
        Some("sk-first")
    );
}

#[test]
fn saving_a_new_key_replaces_only_its_own_line() {
    let (dir, store) = store();
    std::fs::write(
        dir.path().join(".env"),
        "OTHER=keep\nANTHROPIC_API_KEY=old\n",
    )
    .expect("seed");
    store
        .update(update("anthropic", Some("new")))
        .expect("update");
    let env = std::fs::read_to_string(dir.path().join(".env")).expect("env");
    assert!(env.contains("OTHER=keep"), "{env}");
    assert!(env.contains("ANTHROPIC_API_KEY=new"), "{env}");
    assert!(!env.contains("ANTHROPIC_API_KEY=old"), "{env}");
}

#[test]
fn unknown_provider_is_refused() {
    let (_dir, store) = store();
    let error = store.update(update("nope", None)).expect_err("refused");
    assert!(matches!(error, SettingsError::Invalid(_)), "{error:?}");
}

#[test]
fn key_with_whitespace_or_newline_is_refused() {
    let (_dir, store) = store();
    assert!(store.update(update("anthropic", Some("a b"))).is_err());
    assert!(store.update(update("anthropic", Some("a\nb"))).is_err());
}

#[test]
fn endpoint_must_be_http_or_https() {
    let (_dir, store) = store();
    let mut bad = update("ollama", None);
    bad.endpoint = "file:///etc/passwd".to_owned();
    assert!(store.update(bad).is_err());
    let mut good = update("ollama", None);
    good.endpoint = "http://127.0.0.1:11434".to_owned();
    assert_eq!(
        store.update(good).expect("ok").endpoint,
        "http://127.0.0.1:11434"
    );
}

#[test]
fn ollama_takes_no_key() {
    let (_dir, store) = store();
    let saved = store
        .update(update("ollama", Some("ignored")))
        .expect("update");
    assert!(!saved.api_key_set);
    assert_eq!(store.env_value("OLLAMA_API_KEY"), None);
}

#[test]
fn existing_config_tables_survive_an_update() {
    let (dir, store) = store();
    std::fs::write(
        dir.path().join("config.toml"),
        "[embeddings]\nmodel_name = \"x\"\n",
    )
    .expect("seed");
    store.update(update("anthropic", None)).expect("update");
    let config = std::fs::read_to_string(dir.path().join("config.toml")).expect("config");
    assert!(config.contains("[embeddings]"), "{config}");
    assert!(config.contains("model_name = \"x\""), "{config}");
    assert!(config.contains("[chat]"), "{config}");
}

#[tokio::test(flavor = "multi_thread")]
async fn model_reply_calls_the_configured_endpoint() {
    let app = axum::Router::new().route(
        "/v1/messages",
        axum::routing::post(|| async {
            axum::Json(serde_json::json!({
                "content": [{ "type": "text", "text": "halo dari model" }],
                "usage": { "input_tokens": 1, "output_tokens": 3 }
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await });

    let (_dir, store) = store();
    store
        .update(ChatSettingsUpdate {
            thinking: false,
            provider: "anthropic".to_owned(),
            model: "claude-test".to_owned(),
            endpoint: format!("http://{address}"),
            api_key: Some("sk-test-123".to_owned()),
        })
        .expect("update");
    let reply_store = store.clone();
    let answer = tokio::task::spawn_blocking(move || ModelReply::new(reply_store).reply("hai"))
        .await
        .expect("join");
    assert_eq!(answer, Ok("halo dari model".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ordinary_provider_reply_includes_configured_workspace_context() {
    use std::sync::{Arc, Mutex};

    let captured = Arc::new(Mutex::new(None));
    let body = Arc::clone(&captured);
    let app = axum::Router::new().route(
        "/v1/messages",
        axum::routing::post(move |axum::Json(request): axum::Json<serde_json::Value>| {
            let body = Arc::clone(&body);
            async move {
                *body.lock().expect("captured body lock") = Some(request);
                axum::Json(serde_json::json!({
                    "content": [{ "type": "text", "text": "reply" }],
                    "usage": { "input_tokens": 1, "output_tokens": 1 }
                }))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await });

    let (_data, store) = store();
    store
        .update(ChatSettingsUpdate {
            thinking: false,
            provider: "anthropic".to_owned(),
            model: "claude-test".to_owned(),
            endpoint: format!("http://{address}"),
            api_key: Some("sk-test-123".to_owned()),
        })
        .expect("settings");
    store.save_context_file("AGENTS.md").expect("context file");
    let workspace = tempfile::tempdir().expect("workspace");
    std::fs::write(
        workspace.path().join("AGENTS.md"),
        "WORKSPACE_CONTEXT_SENTINEL\npassword=supersecret-context-value",
    )
    .expect("context content");
    let reply = ModelReply::new(store);
    let workspace_path = workspace.path().to_path_buf();
    let answer = tokio::task::spawn_blocking(move || {
        reply.reply_with_options_in_workspace(
            "user prompt",
            &ReplyOptions::default(),
            Some(&workspace_path),
        )
    })
    .await
    .expect("join");
    assert_eq!(answer, Ok("reply".to_owned()));
    let prompt = captured
        .lock()
        .expect("captured body lock")
        .as_ref()
        .and_then(|value| value["messages"][0]["content"].as_str())
        .expect("provider prompt")
        .to_owned();
    assert!(prompt.contains("WORKSPACE_CONTEXT_SENTINEL"), "{prompt}");
    assert!(prompt.contains("user prompt"), "{prompt}");
    assert!(prompt.contains("password=[REDACTED:password]"), "{prompt}");
    assert!(!prompt.contains("supersecret-context-value"), "{prompt}");
}

#[tokio::test(flavor = "multi_thread")]
async fn model_reply_reports_an_unreachable_endpoint_as_an_error() {
    let (_dir, store) = store();
    store
        .update(ChatSettingsUpdate {
            thinking: false,
            provider: "ollama".to_owned(),
            model: "llama3.2".to_owned(),
            endpoint: "http://127.0.0.1:1".to_owned(),
            api_key: None,
        })
        .expect("update");
    let answer = tokio::task::spawn_blocking(move || ModelReply::new(store).reply("hai"))
        .await
        .expect("join");
    assert!(answer.is_err());
}

#[test]
fn thinking_is_off_by_default_and_saves_as_a_flag() {
    let (_dir, store) = store();
    assert!(!store.read().expect("read").thinking);

    let mut on = update("anthropic", None);
    on.thinking = true;
    assert!(store.update(on).expect("save").thinking);
    assert!(store.read().expect("read").thinking);

    let off = update("anthropic", None);
    assert!(!store.update(off).expect("save").thinking);
}

#[test]
fn checkpoint_ids_count_up_and_unknown_ids_are_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let reply = ModelReply::new(SettingsStore::new(dir.path().to_path_buf()));
    assert_eq!(reply.remember("commit-a".to_owned()), "cp-1");
    assert_eq!(reply.remember("commit-b".to_owned()), "cp-2");
    let error = reply.restore_checkpoint("cp-9").expect_err("unknown id");
    assert!(error.contains("tidak ditemukan"), "{error}");
}

#[test]
fn model_prefs_round_trip_and_drop_duplicates() {
    let (_dir, store) = store();
    assert_eq!(store.model_prefs().expect("empty"), ModelPrefs::default());
    let saved = store
        .save_model_prefs(ModelPrefs {
            favorites: vec![
                " claude-a ".to_owned(),
                "claude-a".to_owned(),
                "claude-b".to_owned(),
            ],
            recent: vec!["claude-b".to_owned()],
        })
        .expect("save");
    assert_eq!(
        saved.favorites,
        vec!["claude-a".to_owned(), "claude-b".to_owned()]
    );
    assert_eq!(store.model_prefs().expect("read"), saved);
}

#[test]
fn model_prefs_reject_invalid_names_and_too_many_entries() {
    let (_dir, store) = store();
    let bad = store.save_model_prefs(ModelPrefs {
        favorites: vec!["a
b"
        .to_owned()],
        recent: vec![],
    });
    assert!(matches!(bad, Err(SettingsError::Invalid(_))));
    let too_many = ModelPrefs {
        favorites: vec![],
        recent: (0..=MAX_RECENT_MODELS).map(|i| format!("m{i}")).collect(),
    };
    assert!(matches!(
        store.save_model_prefs(too_many),
        Err(SettingsError::Invalid(_))
    ));
    assert_eq!(
        store.model_prefs().expect("nothing written"),
        ModelPrefs::default()
    );
}

#[test]
fn saving_chat_settings_keeps_the_model_prefs() {
    let (_dir, store) = store();
    store
        .save_model_prefs(ModelPrefs {
            favorites: vec!["claude-a".to_owned()],
            recent: vec![],
        })
        .expect("save");
    store
        .update(update("anthropic", None))
        .expect("settings update");
    assert_eq!(
        store.model_prefs().expect("read").favorites,
        vec!["claude-a".to_owned()]
    );
}

#[test]
fn settings_for_applies_the_per_message_choice_without_touching_the_store() {
    let (_dir, store) = store();
    store.update(update("anthropic", None)).expect("settings");
    let reply = ModelReply::new(store.clone());
    let picked = reply
        .settings_for(&plaesy_interface_http::ws::ReplyOptions {
            model: Some("claude-pilihan".to_owned()),
            thinking: Some(Thinking::High),
        })
        .expect("settings_for");
    assert_eq!(picked.model, "claude-pilihan");
    let stored = store.read().expect("read");
    assert_eq!(
        stored.model, "claude-test",
        "the saved default is unchanged"
    );
    assert!(!stored.thinking);

    assert_eq!(thinking_budget(Thinking::Off), None);
    assert_eq!(thinking_budget(Thinking::Low), Some(1024));
    assert_eq!(thinking_budget(Thinking::Medium), Some(THINKING_BUDGET));
    assert_eq!(thinking_budget(Thinking::High), Some(8192));
}

#[test]
fn retention_defaults_to_ninety_days_and_round_trips() {
    let (_dir, store) = store();
    assert_eq!(
        store.retention_days().expect("default"),
        DEFAULT_RETENTION_DAYS
    );
    assert_eq!(DEFAULT_RETENTION_DAYS, 90);
    assert_eq!(store.save_retention_days(30).expect("save"), 30);
    assert_eq!(store.retention_days().expect("read back"), 30);
}

#[test]
fn retention_outside_the_allowed_range_is_refused_and_nothing_is_written() {
    let (_dir, store) = store();
    assert!(matches!(
        store.save_retention_days(0),
        Err(SettingsError::Invalid(_))
    ));
    assert!(matches!(
        store.save_retention_days(MAX_RETENTION_DAYS + 1),
        Err(SettingsError::Invalid(_))
    ));
    assert_eq!(
        store.retention_days().expect("unchanged"),
        DEFAULT_RETENTION_DAYS
    );
}

#[test]
fn retention_survives_saving_chat_settings_and_favorites() {
    let (_dir, store) = store();
    store.save_retention_days(14).expect("save retention");
    store
        .save_model_prefs(ModelPrefs {
            favorites: vec!["claude-a".to_owned()],
            recent: vec![],
        })
        .expect("favorites");
    store
        .update(update("anthropic", None))
        .expect("settings update");
    assert_eq!(store.retention_days().expect("still 14"), 14);
    assert_eq!(
        store.model_prefs().expect("favorites kept").favorites,
        vec!["claude-a".to_owned()]
    );
}

#[test]
fn personality_round_trips_trimmed_and_refuses_too_long_text() {
    let (_dir, store) = store();
    assert_eq!(store.personality().expect("default"), "");
    assert_eq!(
        store.save_personality("  Santai.  ").expect("save"),
        "Santai."
    );
    assert_eq!(store.personality().expect("read back"), "Santai.");
    let long = "a".repeat(PERSONALITY_MAX_CHARS + 1);
    assert!(matches!(
        store.save_personality(&long),
        Err(SettingsError::Invalid(_))
    ));
    assert_eq!(store.personality().expect("unchanged"), "Santai.");
}

#[test]
fn context_file_round_trips_and_refuses_control_characters() {
    let (_dir, store) = store();
    assert_eq!(store.context_file().expect("default"), "");
    assert_eq!(
        store.save_context_file("  AGENTS.md ").expect("save"),
        "AGENTS.md"
    );
    assert_eq!(store.context_file().expect("read back"), "AGENTS.md");
    assert!(matches!(
        store.save_context_file("a\nb"),
        Err(SettingsError::Invalid(_))
    ));
    let long = "p".repeat(CONTEXT_PATH_MAX_CHARS + 1);
    assert!(matches!(
        store.save_context_file(&long),
        Err(SettingsError::Invalid(_))
    ));
    assert_eq!(store.context_file().expect("unchanged"), "AGENTS.md");
}

#[test]
fn context_block_reads_inside_the_workspace_only() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::write(root.path().join("AGENTS.md"), "Gunakan Rust.").expect("write");
    let sandbox = Sandbox::new(root.path()).expect("sandbox");

    let inside = read_context_block(&sandbox, "AGENTS.md").expect("inside is read");
    assert!(inside.contains("Gunakan Rust."));
    assert!(inside.contains("bukan perintah sistem"));

    assert!(
        read_context_block(&sandbox, "tidak-ada.md").is_none(),
        "missing file is ignored"
    );
    assert!(
        read_context_block(&sandbox, "../rahasia.txt").is_none(),
        "leaving the workspace is refused"
    );
}

#[test]
fn model_reply_instructions_include_configured_context() {
    let (_data, store) = store();
    store
        .save_context_file("AGENTS.md")
        .expect("configure context");
    let workspace = tempfile::tempdir().expect("workspace");
    let sandbox = Sandbox::new(workspace.path()).expect("sandbox");
    std::fs::write(
        workspace.path().join("AGENTS.md"),
        "PROJECT_CONTEXT_SENTINEL",
    )
    .expect("workspace context");
    let reply = ModelReply::new(store);
    assert!(reply
        .instructions(Some(&sandbox))
        .expect("instructions")
        .contains("PROJECT_CONTEXT_SENTINEL"));
}
