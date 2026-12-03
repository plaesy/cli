use super::*;
use crate::model::{Portfolio, TimeEntry, WorkPackage};
use crate::rules::{Role, Status};

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("valid test date")
}

fn package(id: &str, due: Option<&str>, status: Status) -> WorkPackage {
    WorkPackage {
        id: id.to_owned(),
        project: "web".to_owned(),
        title: id.to_owned(),
        status,
        start: None,
        due: due.map(date),
        depends_on: Vec::new(),
    }
}

#[test]
fn report_counts_status_overdue_and_minutes() {
    let mut p = Portfolio::default();
    p.add_project(Role::Manager, "web", "Web").expect("project");
    p.packages = vec![
        package("a", Some("2026-01-05"), Status::Todo),
        package("b", Some("2026-01-05"), Status::Done),
        package("c", Some("2026-01-20"), Status::InProgress),
        package("d", None, Status::Cancelled),
    ];
    for (id, package, minutes) in [("e1", "a", 90), ("e2", "a", 30), ("e3", "c", 45)] {
        p.entries.push(TimeEntry {
            id: id.to_owned(),
            package: package.to_owned(),
            date: date("2026-01-02"),
            minutes,
            author: "ani".to_owned(),
        });
    }

    let report = project_report(&p, "web", date("2026-01-10")).expect("report");
    assert_eq!(report.by_status.get("todo"), Some(&1));
    assert_eq!(report.by_status.get("done"), Some(&1));
    assert_eq!(report.by_status.get("in-progress"), Some(&1));
    assert_eq!(report.by_status.get("cancelled"), Some(&1));
    assert_eq!(report.overdue, vec!["a".to_owned()]);
    assert_eq!(report.minutes_logged, 165);
    assert_eq!(report.minutes_by_package.get("a"), Some(&120));
    assert_eq!(report.minutes_by_package.get("c"), Some(&45));
}

#[test]
fn unknown_project_is_refused() {
    let p = Portfolio::default();
    assert_eq!(
        project_report(&p, "web", date("2026-01-10")),
        Err(PortfolioError::UnknownProject("web".to_owned()))
    );
}
