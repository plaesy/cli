use super::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn default_uses_the_repository_plaesy_folder() {
    let repo = tempdir().unwrap();
    fs::create_dir_all(repo.path().join(".plaesy").join("tasks")).unwrap();

    let loc = resolve(repo.path(), None).unwrap();

    assert_eq!(loc.repo_root, repo.path());
    assert_eq!(loc.data_root, repo.path());
    assert_eq!(loc.tasks_dir, repo.path().join(".plaesy").join("tasks"));
}

#[test]
fn default_without_a_plaesy_folder_is_project_root_not_found() {
    let repo = tempdir().unwrap();
    fs::create_dir(repo.path().join(".git")).unwrap();

    let err = resolve(repo.path(), None).unwrap_err();

    assert!(matches!(err, TasksError::ProjectRootNotFound));
}

#[test]
fn custom_vault_replaces_the_tasks_folder_and_keeps_the_repository() {
    let repo = tempdir().unwrap();
    fs::create_dir(repo.path().join(".git")).unwrap();
    let vault = tempdir().unwrap();
    fs::create_dir_all(vault.path().join(".plaesy").join("tasks")).unwrap();
    let configured = vault.path().to_str().unwrap();

    let loc = resolve(repo.path(), Some((configured, RootSource::Env))).unwrap();

    assert_eq!(loc.tasks_dir, vault.path().join(".plaesy").join("tasks"));
    assert_eq!(loc.data_root, vault.path());
    assert_eq!(loc.repo_root, repo.path());
}

#[test]
fn custom_vault_ignores_a_repository_plaesy_folder_for_tasks() {
    let repo = tempdir().unwrap();
    fs::create_dir_all(repo.path().join(".plaesy").join("tasks")).unwrap();
    let vault = tempdir().unwrap();
    fs::create_dir_all(vault.path().join(".plaesy").join("tasks")).unwrap();
    let configured = vault.path().to_str().unwrap();

    let loc = resolve(repo.path(), Some((configured, RootSource::UserConfig))).unwrap();

    assert_eq!(loc.tasks_dir, vault.path().join(".plaesy").join("tasks"));
    assert_eq!(loc.repo_root, repo.path());
}

#[test]
fn missing_root_is_a_clear_error() {
    let repo = tempdir().unwrap();
    let gone = repo.path().join("no-such-vault");
    let configured = gone.to_str().unwrap();

    let err = resolve(repo.path(), Some((configured, RootSource::Env))).unwrap_err();
    let text = err.to_string();

    assert!(matches!(err, TasksError::PlaesyRootMissing { .. }));
    assert!(text.contains("no-such-vault"), "{text}");
    assert!(text.contains(ENV_VAR), "{text}");
    assert!(text.contains(".plaesy folder"), "{text}");
}

#[test]
fn existing_folder_without_plaesy_is_a_clear_error() {
    let repo = tempdir().unwrap();
    let plain = tempdir().unwrap();
    let configured = plain.path().to_str().unwrap();

    let err = resolve(repo.path(), Some((configured, RootSource::UserConfig))).unwrap_err();
    let text = err.to_string();

    assert!(matches!(err, TasksError::PlaesyRootMissing { .. }));
    assert!(text.contains("plaesy_root"), "{text}");
}

#[test]
fn relative_root_is_rejected() {
    let repo = tempdir().unwrap();

    let err = resolve(repo.path(), Some(("vault", RootSource::UserConfig))).unwrap_err();

    assert!(matches!(err, TasksError::PlaesyRootNotAbsolute { .. }));
    assert!(err.to_string().contains("absolute"), "{err}");
}

#[test]
fn user_config_key_is_read_from_the_tasks_table_of_toml() {
    let folder = tempdir().unwrap();
    fs::write(
        folder.path().join("config.toml"),
        "[tasks]\nplaesy_root = \"/vault\"\n",
    )
    .unwrap();
    let value = plaesy_common::config::project::read_config_dir(folder.path()).unwrap();

    assert_eq!(
        root_from_user_value(&value).unwrap(),
        Some("/vault".to_owned())
    );
}

#[test]
fn user_config_without_the_key_is_unset() {
    let folder = tempdir().unwrap();
    fs::write(
        folder.path().join("config.toml"),
        "[search]\nrerank = true\n",
    )
    .unwrap();
    let value = plaesy_common::config::project::read_config_dir(folder.path()).unwrap();

    assert_eq!(root_from_user_value(&value).unwrap(), None);
    assert_eq!(
        root_from_user_value(&serde_json::Value::Null).unwrap(),
        None
    );
}

#[test]
fn user_config_key_that_is_not_a_string_is_an_error() {
    let value = serde_json::json!({ "tasks": { "plaesy_root": 5 } });

    let err = root_from_user_value(&value).unwrap_err();

    assert!(matches!(err, TasksError::UserConfigNotString));
}

#[test]
fn environment_wins_over_user_config() {
    assert_eq!(
        choose(Some("/env"), Some("/config")),
        Some(("/env".to_owned(), RootSource::Env))
    );
}

#[test]
fn user_config_is_used_when_the_environment_is_unset() {
    assert_eq!(
        choose(None, Some("/config")),
        Some(("/config".to_owned(), RootSource::UserConfig))
    );
}

#[test]
fn empty_values_count_as_unset() {
    assert_eq!(choose(Some(""), None), None);
    assert_eq!(choose(None, Some("")), None);
    assert_eq!(
        choose(Some(""), Some("/config")),
        Some(("/config".to_owned(), RootSource::UserConfig))
    );
}
