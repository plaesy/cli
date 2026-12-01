use super::*;
use std::fs;
use tempfile::tempdir;

/// A repository folder with its own `.plaesy/tasks`, as in a project without a vault.
fn repo_with_own_plaesy() -> tempfile::TempDir {
    let repo = tempdir().unwrap();
    fs::create_dir_all(repo.path().join(".plaesy").join("tasks")).unwrap();
    repo
}

/// A vault folder holding `projects/<key>/tasks`.
fn vault_with_project(key: &str) -> tempfile::TempDir {
    let vault = tempdir().unwrap();
    fs::create_dir_all(vault.path().join("projects").join(key).join("tasks")).unwrap();
    vault
}

#[test]
fn default_without_keys_uses_the_repository_plaesy_folder() {
    let repo = repo_with_own_plaesy();

    let loc = resolve(repo.path(), None, None).unwrap();

    assert_eq!(loc.repo_root, repo.path());
    assert_eq!(loc.plaesy_dir, repo.path().join(".plaesy"));
    assert_eq!(loc.tasks_dir, repo.path().join(".plaesy").join("tasks"));
}

#[test]
fn vault_without_project_key_keeps_the_repository_folder() {
    let repo = repo_with_own_plaesy();
    let vault = vault_with_project("plaesy-cli");
    let configured = vault.path().to_str().unwrap();

    let loc = resolve(repo.path(), Some((configured, VaultSource::Env)), None).unwrap();

    assert_eq!(loc.plaesy_dir, repo.path().join(".plaesy"));
}

#[test]
fn project_key_without_vault_keeps_the_repository_folder() {
    let repo = repo_with_own_plaesy();

    let loc = resolve(repo.path(), None, Some("plaesy-cli")).unwrap();

    assert_eq!(loc.plaesy_dir, repo.path().join(".plaesy"));
}

#[test]
fn both_keys_use_the_vault_project_folder() {
    let repo = repo_with_own_plaesy();
    let vault = vault_with_project("plaesy-cli");
    let configured = vault.path().to_str().unwrap();

    let loc = resolve(
        repo.path(),
        Some((configured, VaultSource::UserConfig)),
        Some("plaesy-cli"),
    )
    .unwrap();

    let expected = vault.path().join("projects").join("plaesy-cli");
    assert_eq!(loc.plaesy_dir, expected);
    assert_eq!(loc.tasks_dir, expected.join("tasks"));
    assert_eq!(loc.repo_root, repo.path());
}

#[test]
fn both_keys_do_not_need_a_plaesy_folder_in_the_repository() {
    let repo = tempdir().unwrap();
    fs::create_dir(repo.path().join(".git")).unwrap();
    let vault = vault_with_project("plaesy-cli");
    let configured = vault.path().to_str().unwrap();

    let loc = resolve(
        repo.path(),
        Some((configured, VaultSource::Env)),
        Some("plaesy-cli"),
    )
    .unwrap();

    assert_eq!(
        loc.tasks_dir,
        vault
            .path()
            .join("projects")
            .join("plaesy-cli")
            .join("tasks")
    );
}

#[test]
fn both_keys_with_a_missing_vault_folder_stop_with_the_path() {
    let repo = repo_with_own_plaesy();
    let vault = tempdir().unwrap();
    let configured = vault.path().to_str().unwrap();

    let err = resolve(
        repo.path(),
        Some((configured, VaultSource::Env)),
        Some("plaesy-cli"),
    )
    .unwrap_err();
    let text = err.to_string();

    assert!(matches!(err, TasksError::VaultFolderMissing { .. }));
    assert!(text.contains("plaesy-cli"), "{text}");
    assert!(text.contains("projects"), "{text}");
    assert!(text.contains(VAULT_KEY), "{text}");
    assert!(
        text.contains(
            &vault
                .path()
                .join("projects")
                .join("plaesy-cli")
                .display()
                .to_string()
        ),
        "{text}"
    );
}

#[test]
fn relative_vault_is_rejected() {
    let repo = repo_with_own_plaesy();

    let err = resolve(
        repo.path(),
        Some(("vault", VaultSource::UserConfig)),
        Some("plaesy-cli"),
    )
    .unwrap_err();

    assert!(matches!(err, TasksError::VaultNotAbsolute { .. }));
    assert!(err.to_string().contains("absolute"), "{err}");
}

#[test]
fn project_key_must_be_one_folder_name() {
    let repo = repo_with_own_plaesy();
    let vault = vault_with_project("plaesy-cli");
    let configured = vault.path().to_str().unwrap();

    for key in ["../escape", "a/b", "a\\b", "..", ".", "c:d"] {
        let err =
            resolve(repo.path(), Some((configured, VaultSource::Env)), Some(key)).unwrap_err();
        assert!(matches!(err, TasksError::InvalidProjectKey { .. }), "{key}");
    }
}

#[test]
fn environment_wins_over_user_config() {
    assert_eq!(
        choose_vault(Some("/env"), Some("/config")),
        Some(("/env".to_owned(), VaultSource::Env))
    );
}

#[test]
fn user_config_is_used_when_the_environment_is_unset() {
    assert_eq!(
        choose_vault(None, Some("/config")),
        Some(("/config".to_owned(), VaultSource::UserConfig))
    );
}

#[test]
fn empty_values_count_as_unset() {
    assert_eq!(choose_vault(Some(""), None), None);
    assert_eq!(choose_vault(None, Some("")), None);
    assert_eq!(
        choose_vault(Some(""), Some("/config")),
        Some(("/config".to_owned(), VaultSource::UserConfig))
    );
}

#[test]
fn vault_key_is_read_from_the_top_level_of_the_user_config() {
    let folder = tempdir().unwrap();
    fs::write(
        folder.path().join("config.toml"),
        "PLAESY_VAULT_ROOT = \"/vault\"\n\n[search]\nrerank = true\n",
    )
    .unwrap();
    let value = plaesy_common::config::project::read_config_dir(folder.path()).unwrap();

    assert_eq!(
        vault_from_user_value(&value).unwrap(),
        Some("/vault".to_owned())
    );
}

#[test]
fn absent_vault_key_is_unset() {
    let value = serde_json::json!({ "tasks": { "other_key": "/old" } });

    assert_eq!(vault_from_user_value(&value).unwrap(), None);
    assert_eq!(
        vault_from_user_value(&serde_json::Value::Null).unwrap(),
        None
    );
}

#[test]
fn project_key_is_read_from_the_repository_config() {
    let repo = repo_with_own_plaesy();
    fs::write(
        repo.path().join(".plaesy").join("config.toml"),
        "PLAESY_PROJECT_KEY = \"plaesy-cli\"\n",
    )
    .unwrap();
    let value = read_project_value(repo.path()).unwrap();

    assert_eq!(
        project_key_from_value(&value).unwrap(),
        Some("plaesy-cli".to_owned())
    );
}

#[test]
fn empty_or_absent_project_key_is_unset() {
    let empty = serde_json::json!({ "PLAESY_PROJECT_KEY": "" });

    assert_eq!(project_key_from_value(&empty).unwrap(), None);
    assert_eq!(
        project_key_from_value(&serde_json::json!({})).unwrap(),
        None
    );
}

#[test]
fn project_key_that_is_not_a_string_is_an_error() {
    let value = serde_json::json!({ "PLAESY_PROJECT_KEY": 5 });

    let err = project_key_from_value(&value).unwrap_err();

    assert!(matches!(err, TasksError::ProjectKeyNotString));
}
