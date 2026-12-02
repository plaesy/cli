use super::*;
use crate::rules::{Role, Status};

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("valid test date")
}

fn package(id: &str, project: &str) -> WorkPackage {
    WorkPackage {
        id: id.to_owned(),
        project: project.to_owned(),
        title: format!("Paket {id}"),
        status: Status::Todo,
        start: None,
        due: None,
        depends_on: Vec::new(),
    }
}

fn entry(id: &str, package: &str, minutes: u32) -> TimeEntry {
    TimeEntry {
        id: id.to_owned(),
        package: package.to_owned(),
        date: date("2026-01-02"),
        minutes,
        author: "ani".to_owned(),
    }
}

fn with_project() -> Portfolio {
    let mut portfolio = Portfolio::default();
    portfolio
        .add_project(Role::Manager, "web", "Web")
        .expect("manager creates project");
    portfolio
}

#[test]
fn only_managers_create_projects() {
    let mut portfolio = Portfolio::default();
    assert!(matches!(
        portfolio.add_project(Role::Member, "web", "Web"),
        Err(PortfolioError::Forbidden { .. })
    ));
    assert!(portfolio.projects.is_empty());
}

#[test]
fn duplicate_and_empty_ids_are_refused() {
    let mut portfolio = with_project();
    assert!(matches!(
        portfolio.add_project(Role::Manager, "web", "Lagi"),
        Err(PortfolioError::Duplicate { .. })
    ));
    assert_eq!(
        portfolio.add_project(Role::Manager, "  ", "Kosong"),
        Err(PortfolioError::EmptyId)
    );
}

#[test]
fn package_needs_an_existing_project_and_ordered_dates() {
    let mut portfolio = with_project();
    assert_eq!(
        portfolio.add_package(Role::Member, package("p1", "tidak-ada")),
        Err(PortfolioError::UnknownProject("tidak-ada".to_owned()))
    );
    let mut bad = package("p1", "web");
    bad.start = Some(date("2026-02-10"));
    bad.due = Some(date("2026-02-01"));
    assert!(matches!(
        portfolio.add_package(Role::Member, bad),
        Err(PortfolioError::InvalidDates { .. })
    ));
}

#[test]
fn dependencies_must_stay_in_the_same_project() {
    let mut portfolio = with_project();
    portfolio
        .add_project(Role::Manager, "ops", "Ops")
        .expect("second project");
    portfolio
        .add_package(Role::Member, package("ops-1", "ops"))
        .expect("package in ops");
    let mut cross = package("web-1", "web");
    cross.depends_on = vec!["ops-1".to_owned()];
    assert!(matches!(
        portfolio.add_package(Role::Member, cross),
        Err(PortfolioError::UnknownDependency { .. })
    ));
    let mut itself = package("web-2", "web");
    itself.depends_on = vec!["web-2".to_owned()];
    assert!(matches!(
        portfolio.add_package(Role::Member, itself),
        Err(PortfolioError::Cycle(_))
    ));
}

#[test]
fn viewers_cannot_change_packages_or_status() {
    let mut portfolio = with_project();
    assert!(matches!(
        portfolio.add_package(Role::Viewer, package("p1", "web")),
        Err(PortfolioError::Forbidden { .. })
    ));
    portfolio
        .add_package(Role::Member, package("p1", "web"))
        .expect("member adds package");
    assert!(matches!(
        portfolio.set_status(Role::Viewer, "p1", Status::InProgress),
        Err(PortfolioError::Forbidden { .. })
    ));
}

#[test]
fn status_changes_follow_the_transition_rules() {
    let mut portfolio = with_project();
    portfolio
        .add_package(Role::Member, package("p1", "web"))
        .expect("add");
    assert!(matches!(
        portfolio.set_status(Role::Member, "p1", Status::Done),
        Err(PortfolioError::InvalidTransition { .. })
    ));
    portfolio
        .set_status(Role::Member, "p1", Status::InProgress)
        .expect("todo to in-progress");
    portfolio
        .set_status(Role::Member, "p1", Status::Done)
        .expect("in-progress to done");
    assert_eq!(
        portfolio.package("p1").map(|p| p.status),
        Some(Status::Done)
    );
    assert_eq!(
        portfolio.set_status(Role::Member, "tidak-ada", Status::Todo),
        Err(PortfolioError::UnknownPackage("tidak-ada".to_owned()))
    );
}

#[test]
fn time_entries_need_a_known_package_and_a_sane_duration() {
    let mut portfolio = with_project();
    portfolio
        .add_package(Role::Member, package("p1", "web"))
        .expect("add");
    assert_eq!(
        portfolio.log_time(Role::Member, entry("e0", "p1", 0)),
        Err(PortfolioError::InvalidMinutes(0))
    );
    assert_eq!(
        portfolio.log_time(Role::Member, entry("e1", "p1", MAX_MINUTES_PER_ENTRY + 1)),
        Err(PortfolioError::InvalidMinutes(MAX_MINUTES_PER_ENTRY + 1))
    );
    assert!(matches!(
        portfolio.log_time(Role::Viewer, entry("e2", "p1", 30)),
        Err(PortfolioError::Forbidden { .. })
    ));
    assert_eq!(
        portfolio.log_time(Role::Member, entry("e3", "tidak-ada", 30)),
        Err(PortfolioError::UnknownPackage("tidak-ada".to_owned()))
    );
    portfolio
        .log_time(Role::Member, entry("e4", "p1", MAX_MINUTES_PER_ENTRY))
        .expect("full day is allowed");
    assert!(matches!(
        portfolio.log_time(Role::Member, entry("e4", "p1", 10)),
        Err(PortfolioError::Duplicate { .. })
    ));
}
