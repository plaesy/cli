use super::*;
use crate::export::{export_csv, export_json};
use plaesy_domain_portfolio::{project_report, schedule};

fn base() -> Portfolio {
    let mut portfolio = Portfolio::default();
    portfolio
        .add_project(Role::Manager, "web", "Web")
        .expect("project");
    portfolio
}

const CSV: &str = "id,title,status,start,due,depends_on,priority\n\
p1,Desain,done,2026-01-01,2026-01-05,,tinggi\n\
p2,\"Bangun, rilis\",todo,,2026-01-20,p1,rendah\n";

#[test]
fn csv_import_adds_rows_and_reports_extra_columns() {
    let mut portfolio = base();
    let report = import_csv(&mut portfolio, Role::Member, "web", CSV).expect("import");
    assert_eq!(report.added, vec!["p1".to_owned(), "p2".to_owned()]);
    assert!(report.rejected.is_empty());
    assert!(report.conflicts.is_empty());
    assert_eq!(report.ignored_fields, vec!["priority".to_owned()]);
    assert_eq!(
        portfolio.package("p2").map(|p| p.title.as_str()),
        Some("Bangun, rilis")
    );
    assert_eq!(
        portfolio.package("p2").map(|p| p.depends_on.clone()),
        Some(vec!["p1".to_owned()])
    );
}

#[test]
fn importing_the_same_file_again_marks_rows_unchanged() {
    let mut portfolio = base();
    import_csv(&mut portfolio, Role::Member, "web", CSV).expect("first");
    let again = import_csv(&mut portfolio, Role::Member, "web", CSV).expect("second");
    assert_eq!(again.unchanged, vec!["p1".to_owned(), "p2".to_owned()]);
    assert!(again.added.is_empty());
}

#[test]
fn changed_row_is_a_conflict_and_the_existing_data_is_kept() {
    let mut portfolio = base();
    import_csv(&mut portfolio, Role::Member, "web", CSV).expect("first");
    let changed = "id,title,status\np1,Desain ulang,todo\n";
    let report = import_csv(&mut portfolio, Role::Member, "web", changed).expect("second");
    assert_eq!(report.conflicts.len(), 1);
    assert!(report.conflicts[0].detail.contains("judul"));
    assert!(report.conflicts[0].detail.contains("status"));
    let kept = portfolio.package("p1").expect("p1 still there");
    assert_eq!(kept.title, "Desain");
    assert_eq!(kept.status, Status::Done);
}

#[test]
fn dependency_defined_later_in_the_file_still_imports() {
    let mut portfolio = base();
    let text = "id,title,status,depends_on\nb,Kedua,todo,a\na,Pertama,todo,\n";
    let report = import_csv(&mut portfolio, Role::Member, "web", text).expect("import");
    assert_eq!(report.added.len(), 2);
    assert!(report.rejected.is_empty());
}

#[test]
fn unresolvable_rows_are_rejected_with_a_reason() {
    let mut portfolio = base();
    let text = "id,title,status,start,due,depends_on\n\
bad-status,X,selesai,,,\n\
bad-date,Y,todo,2026-13-01,,\n\
missing-dep,Z,todo,,,hilang\n\
cycle-a,A,todo,,,cycle-b\n\
cycle-b,B,todo,,,cycle-a\n";
    let report = import_csv(&mut portfolio, Role::Member, "web", text).expect("import");
    assert!(report.added.is_empty());
    let rows: Vec<usize> = report.rejected.iter().map(|i| i.row).collect();
    assert_eq!(rows, vec![1, 2, 3, 4, 5]);
    assert!(report.rejected[0].detail.contains("status tidak dikenal"));
    assert!(report.rejected[1].detail.contains("tanggal tidak valid"));
    assert!(report.rejected[3].detail.contains("melingkar"));
    assert!(portfolio.packages.is_empty());
}

#[test]
fn viewers_and_unknown_projects_stop_the_whole_import() {
    let mut portfolio = base();
    assert!(matches!(
        import_csv(&mut portfolio, Role::Viewer, "web", CSV),
        Err(ImportError::Portfolio(PortfolioError::Forbidden { .. }))
    ));
    assert!(matches!(
        import_csv(&mut portfolio, Role::Member, "tidak-ada", CSV),
        Err(ImportError::Portfolio(PortfolioError::UnknownProject(_)))
    ));
}

#[test]
fn missing_required_column_is_named() {
    let mut portfolio = base();
    assert!(matches!(
        import_csv(&mut portfolio, Role::Member, "web", "id,title\np1,X\n"),
        Err(ImportError::MissingColumn("status"))
    ));
}

#[test]
fn export_csv_then_import_into_empty_project_round_trips() {
    let mut source = base();
    import_csv(&mut source, Role::Member, "web", CSV).expect("source");
    let exported = export_csv(&source, "web").expect("export");

    let mut target = base();
    let report = import_csv(&mut target, Role::Member, "web", &exported).expect("reimport");
    assert_eq!(report.added.len(), 2);
    assert!(report.ignored_fields.is_empty());
    assert_eq!(source.packages, target.packages);
}

#[test]
fn json_import_and_export_round_trip() {
    let mut source = base();
    let text = r#"[
        {"id":"p1","title":"Desain","status":"done","start":"2026-01-01","due":"2026-01-05"},
        {"id":"p2","title":"Rilis","status":"todo","due":"2026-01-20","depends_on":["p1"]}
    ]"#;
    let report = import_json(&mut source, Role::Member, "web", text).expect("json");
    assert_eq!(report.added.len(), 2);

    let exported = export_json(&source, "web").expect("export");
    let mut target = base();
    import_json(&mut target, Role::Member, "web", &exported).expect("reimport");
    assert_eq!(source.packages, target.packages);
}

#[test]
fn imported_rows_feed_schedule_and_report() {
    let mut portfolio = base();
    let text = "id,title,status,start,due,depends_on\n\
p1,Desain,done,2026-01-01,2026-01-05,\n\
p2,Rilis,in-progress,2026-01-02,2026-01-06,p1\n";
    import_csv(&mut portfolio, Role::Member, "web", text).expect("import");
    let plan = schedule(&portfolio, "web").expect("schedule");
    assert_eq!(plan[1].shifted_days, 4);
    let as_of = NaiveDate::from_ymd_opt(2026, 1, 10).expect("date");
    let report = project_report(&portfolio, "web", as_of).expect("report");
    assert_eq!(report.overdue, vec!["p2".to_owned()]);
}
