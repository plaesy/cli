use std::fs;
use std::process::{Command, Output};

use tempfile::TempDir;

struct Env {
    dir: TempDir,
}

impl Env {
    fn new() -> Self {
        Self {
            dir: TempDir::new().expect("create temporary directory"),
        }
    }

    fn store(&self) -> String {
        self.dir
            .path()
            .join("portfolio.json")
            .to_string_lossy()
            .into_owned()
    }

    /// Menjalankan `plaesy portfolio` dengan peran dan berkas penyimpanan sementara.
    fn run(&self, role: &str, args: &[&str]) -> Output {
        let store = self.store();
        Command::new(env!("CARGO_BIN_EXE_plaesy"))
            .args(["portfolio", "--store", store.as_str(), "--as", role])
            .args(args)
            .current_dir(self.dir.path())
            .output()
            .expect("run plaesy portfolio")
    }

    fn ok(&self, role: &str, args: &[&str]) -> String {
        let output = self.run(role, args);
        assert!(
            output.status.success(),
            "args {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

#[test]
fn project_plan_report_and_roles_work_end_to_end() {
    let env = Env::new();
    env.ok("manager", &["project-add", "web", "--name", "Web"]);
    env.ok(
        "member",
        &[
            "package-add",
            "p1",
            "--project",
            "web",
            "--title",
            "Desain",
            "--start",
            "2026-01-01",
            "--due",
            "2026-01-05",
        ],
    );
    env.ok(
        "member",
        &[
            "package-add",
            "p2",
            "--project",
            "web",
            "--title",
            "Rilis",
            "--due",
            "2026-01-20",
            "--depends-on",
            "p1",
        ],
    );

    // Viewer tidak boleh mengubah status.
    let denied = env.run("viewer", &["package-status", "p1", "done"]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("tidak boleh"));

    // Transisi todo ke done tidak diizinkan. Harus lewat in-progress.
    let skipped = env.run("member", &["package-status", "p1", "done"]);
    assert!(!skipped.status.success());

    env.ok("member", &["package-status", "p1", "in-progress"]);
    env.ok("member", &["package-status", "p1", "done"]);
    env.ok(
        "member",
        &[
            "time-log",
            "p1",
            "--minutes",
            "90",
            "--author",
            "ani",
            "--date",
            "2026-01-03",
        ],
    );

    let schedule = env.ok("member", &["schedule", "web"]);
    assert!(
        schedule.contains("p2\t2026-01-06\t2026-01-06"),
        "{schedule}"
    );

    let report = env.ok("viewer", &["report", "web", "--as-of", "2026-01-10"]);
    assert!(report.contains("done: 1"), "{report}");
    assert!(report.contains("todo: 1"), "{report}");
    assert!(report.contains("Lewat tempo: -"), "{report}");
    assert!(report.contains("Waktu: 1.50 jam (90 menit)"), "{report}");
}

#[test]
fn csv_import_reports_conflicts_and_export_round_trips() {
    let env = Env::new();
    env.ok("manager", &["project-add", "ops", "--name", "Ops"]);
    let csv = env.dir.path().join("paket.csv");
    fs::write(
        &csv,
        "id,title,status,due,priority\nt1,Rapat,todo,2026-02-01,tinggi\n",
    )
    .expect("write csv");
    let csv_text = csv.to_string_lossy().into_owned();

    let first = env.ok("member", &["import", "ops", &csv_text]);
    assert!(first.contains("ditambahkan: 1"), "{first}");

    fs::write(&csv, "id,title,status\nt1,Rapat ulang,done\n").expect("rewrite csv");
    let second = env.ok("member", &["import", "ops", &csv_text]);
    assert!(second.contains("konflik: 1"), "{second}");

    let exported = env.ok("viewer", &["export", "ops"]);
    assert!(
        exported.contains("t1,Rapat,todo,,2026-02-01,"),
        "{exported}"
    );
}

#[test]
fn bad_input_is_refused_with_a_reason() {
    let env = Env::new();
    env.ok("manager", &["project-add", "web", "--name", "Web"]);
    let bad_date = env.run(
        "member",
        &[
            "package-add",
            "p1",
            "--project",
            "web",
            "--title",
            "X",
            "--due",
            "2026-02-30",
        ],
    );
    assert!(!bad_date.status.success());
    assert!(String::from_utf8_lossy(&bad_date.stderr).contains("tanggal tidak valid"));

    let unknown_role = env.run("admin", &["report", "web"]);
    assert!(!unknown_role.status.success());
    assert!(String::from_utf8_lossy(&unknown_role.stderr).contains("peran tidak dikenal"));
}
