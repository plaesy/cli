use super::*;
use plaesy_domain_portfolio::{Role, Status, WorkPackage};

fn sample() -> Portfolio {
    let mut portfolio = Portfolio::default();
    portfolio
        .add_project(Role::Manager, "web", "Web")
        .expect("project");
    portfolio
        .add_package(
            Role::Member,
            WorkPackage {
                id: "p1".to_owned(),
                project: "web".to_owned(),
                title: "Rilis".to_owned(),
                status: Status::Todo,
                start: None,
                due: None,
                depends_on: Vec::new(),
            },
        )
        .expect("package");
    portfolio
}

#[test]
fn save_then_load_returns_the_same_portfolio() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    let path = dir.path().join("nested").join("portfolio.json");
    save(&path, &sample()).expect("save");
    assert!(!dir
        .path()
        .join("nested")
        .join("portfolio.json.tmp")
        .exists());
    assert_eq!(load(&path).expect("load"), sample());
}

#[test]
fn missing_file_loads_as_empty_portfolio() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    let loaded = load(&dir.path().join("tidak-ada.json")).expect("load");
    assert_eq!(loaded, Portfolio::default());
}

#[test]
fn other_schema_versions_are_refused() {
    let text = r#"{"schema": 2, "projects": [], "packages": [], "entries": []}"#;
    assert!(matches!(
        decode(text),
        Err(StoreError::Schema {
            found: 2,
            expected: 1
        })
    ));
}

#[test]
fn file_without_schema_is_refused() {
    assert!(matches!(
        decode(r#"{"projects": []}"#),
        Err(StoreError::Json(_))
    ));
}
