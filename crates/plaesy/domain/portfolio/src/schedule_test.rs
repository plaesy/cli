use super::*;
use crate::model::Portfolio;
use crate::rules::{Role, Status};

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("valid test date")
}

fn package(id: &str, start: Option<&str>, due: Option<&str>, deps: &[&str]) -> WorkPackage {
    WorkPackage {
        id: id.to_owned(),
        project: "web".to_owned(),
        title: id.to_owned(),
        status: Status::Todo,
        start: start.map(date),
        due: due.map(date),
        depends_on: deps.iter().map(|d| (*d).to_owned()).collect(),
    }
}

fn portfolio(packages: Vec<WorkPackage>) -> Portfolio {
    let mut portfolio = Portfolio::default();
    portfolio
        .add_project(Role::Manager, "web", "Web")
        .expect("project");
    portfolio.packages = packages;
    portfolio
}

#[test]
fn chain_shifts_the_dependent_start_and_keeps_its_duration() {
    // P1: 01-01 sampai 01-05 (4 hari). P2 bergantung pada P1: mulai paling cepat 01-06,
    // durasi 4 hari, jadi selesai 01-10 dan terlambat 4 hari dari jatuh tempo 01-06.
    let p = portfolio(vec![
        package("p1", Some("2026-01-01"), Some("2026-01-05"), &[]),
        package("p2", Some("2026-01-02"), Some("2026-01-06"), &["p1"]),
    ]);
    let result = schedule(&p, "web").expect("schedule");
    assert_eq!(result[0].start, Some(date("2026-01-01")));
    assert_eq!(result[0].finish, Some(date("2026-01-05")));
    assert_eq!((result[0].shifted_days, result[0].late_days), (0, 0));
    assert_eq!(result[1].start, Some(date("2026-01-06")));
    assert_eq!(result[1].finish, Some(date("2026-01-10")));
    assert_eq!((result[1].shifted_days, result[1].late_days), (4, 4));
}

#[test]
fn dependent_without_dates_starts_the_day_after_its_dependency() {
    let p = portfolio(vec![
        package("p1", Some("2026-01-01"), Some("2026-01-05"), &[]),
        package("p2", None, None, &["p1"]),
    ]);
    let result = schedule(&p, "web").expect("schedule");
    assert_eq!(result[1].start, Some(date("2026-01-06")));
    assert_eq!(result[1].finish, Some(date("2026-01-06")));
    assert_eq!((result[1].shifted_days, result[1].late_days), (0, 0));
}

#[test]
fn package_without_dates_or_dependencies_is_unscheduled() {
    let p = portfolio(vec![package("p1", None, None, &[])]);
    let result = schedule(&p, "web").expect("schedule");
    assert_eq!(result[0].start, None);
    assert_eq!(result[0].finish, None);
}

#[test]
fn cycle_is_reported_with_its_members() {
    let p = portfolio(vec![
        package("a", None, None, &["b"]),
        package("b", None, None, &["a"]),
        package("c", None, None, &[]),
    ]);
    assert_eq!(
        schedule(&p, "web"),
        Err(PortfolioError::Cycle(vec!["a".to_owned(), "b".to_owned()]))
    );
}

#[test]
fn unknown_dependency_in_loaded_data_is_reported() {
    let p = portfolio(vec![package("a", None, None, &["hilang"])]);
    assert!(matches!(
        schedule(&p, "web"),
        Err(PortfolioError::UnknownDependency { .. })
    ));
}
