//! `plaesy portfolio`: proyek, paket kerja, status, waktu, jadwal, rekap, serta impor dan ekspor.
//!
//! Data disimpan di satu berkas JSON (default `.plaesy/portfolio.json`). Peran diberikan lewat
//! `--as` (`viewer`, `member`, atau `manager`). Ini belum memakai identitas dari `plaesy principal`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use clap::Subcommand;
use plaesy_adapter_portfolio::{
    export_csv, export_json, import_csv, import_json, load, save, ImportReport,
};
use plaesy_domain_portfolio::{project_report, schedule, Role, Status, TimeEntry, WorkPackage};

use super::CliResult;

const DATE: &str = "%Y-%m-%d";

/// Perintah portfolio. Lihat `docs/commands/portfolio.md`.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// Berkas JSON penyimpanan portfolio
    #[arg(long, default_value = ".plaesy/portfolio.json", global = true)]
    store: PathBuf,
    /// Peran pemanggil: viewer, member, atau manager
    #[arg(long = "as", default_value = "manager", global = true)]
    role: String,
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Buat proyek baru (manager)
    ProjectAdd {
        /// ID proyek, unik
        id: String,
        /// Nama proyek
        #[arg(long)]
        name: String,
    },
    /// Tambah paket kerja ke proyek
    PackageAdd {
        /// ID paket kerja, unik di seluruh portfolio
        id: String,
        #[arg(long)]
        project: String,
        #[arg(long)]
        title: String,
        /// Tanggal mulai, YYYY-MM-DD
        #[arg(long)]
        start: Option<String>,
        /// Jatuh tempo, YYYY-MM-DD
        #[arg(long)]
        due: Option<String>,
        /// Paket yang harus selesai dulu (boleh diulang), di proyek yang sama
        #[arg(long = "depends-on")]
        depends_on: Vec<String>,
    },
    /// Ubah status paket kerja: todo, in-progress, done, atau cancelled
    PackageStatus { id: String, status: String },
    /// Catat waktu pada paket kerja
    TimeLog {
        package: String,
        /// Menit kerja, 1 sampai 1440
        #[arg(long)]
        minutes: u32,
        #[arg(long)]
        author: String,
        /// Tanggal kerja, YYYY-MM-DD (default: hari ini)
        #[arg(long)]
        date: Option<String>,
        /// ID entri (default dibuat otomatis)
        #[arg(long)]
        id: Option<String>,
    },
    /// Hitung jadwal paket kerja proyek dari dependensi
    Schedule { project: String },
    /// Rekap proyek: status, lewat tempo, dan waktu
    Report {
        project: String,
        /// Tanggal acuan lewat tempo, YYYY-MM-DD (default: hari ini)
        #[arg(long = "as-of")]
        as_of: Option<String>,
    },
    /// Impor paket kerja dari berkas .csv atau .json
    Import { project: String, file: PathBuf },
    /// Ekspor paket kerja proyek ke stdout atau --out
    Export {
        project: String,
        /// csv atau json
        #[arg(long, default_value = "csv")]
        format: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

/// Menjalankan perintah portfolio.
///
/// # Errors
///
/// Peran tidak dikenal, galat penyimpanan, atau aturan portfolio yang dilanggar.
pub fn run(args: &Args) -> CliResult {
    let role = Role::parse(&args.role).ok_or_else(|| {
        format!(
            "peran tidak dikenal: {} (viewer, member, atau manager)",
            args.role
        )
    })?;
    match &args.action {
        Action::ProjectAdd { id, name } => {
            let mut portfolio = load(&args.store)?;
            portfolio.add_project(role, id, name)?;
            save(&args.store, &portfolio)?;
            println!("Proyek {id} dibuat.");
        }
        Action::PackageAdd {
            id,
            project,
            title,
            start,
            due,
            depends_on,
        } => {
            let package = WorkPackage {
                id: id.clone(),
                project: project.clone(),
                title: title.clone(),
                status: Status::Todo,
                start: optional_date(start.as_deref())?,
                due: optional_date(due.as_deref())?,
                depends_on: depends_on.clone(),
            };
            let mut portfolio = load(&args.store)?;
            portfolio.add_package(role, package)?;
            save(&args.store, &portfolio)?;
            println!("Paket {id} ditambahkan ke {project}.");
        }
        Action::PackageStatus { id, status } => {
            let to = Status::parse(status).ok_or_else(|| {
                format!("status tidak dikenal: {status} (todo, in-progress, done, cancelled)")
            })?;
            let mut portfolio = load(&args.store)?;
            portfolio.set_status(role, id, to)?;
            save(&args.store, &portfolio)?;
            println!("{id}: status {to}.");
        }
        Action::TimeLog {
            package,
            minutes,
            author,
            date,
            id,
        } => {
            let mut portfolio = load(&args.store)?;
            let date = match date.as_deref() {
                Some(text) => parse_date(text)?,
                None => Local::now().date_naive(),
            };
            let entry_id = id
                .clone()
                .unwrap_or_else(|| format!("{package}-t{}", portfolio.entries.len() + 1));
            portfolio.log_time(
                role,
                TimeEntry {
                    id: entry_id.clone(),
                    package: package.clone(),
                    date,
                    minutes: *minutes,
                    author: author.clone(),
                },
            )?;
            save(&args.store, &portfolio)?;
            println!("{minutes} menit dicatat untuk {package} sebagai {entry_id}.");
        }
        Action::Schedule { project } => {
            let portfolio = load(&args.store)?;
            println!("id\tmulai\tselesai\tgeser\tterlambat");
            for item in schedule(&portfolio, project)? {
                println!(
                    "{}\t{}\t{}\t{} hari\t{} hari",
                    item.id,
                    date_text(item.start),
                    date_text(item.finish),
                    item.shifted_days,
                    item.late_days
                );
            }
        }
        Action::Report { project, as_of } => {
            let as_of = match as_of.as_deref() {
                Some(text) => parse_date(text)?,
                None => Local::now().date_naive(),
            };
            let portfolio = load(&args.store)?;
            let report = project_report(&portfolio, project, as_of)?;
            println!("Proyek {project} per {as_of}");
            for (status, count) in &report.by_status {
                println!("{status}: {count}");
            }
            if report.overdue.is_empty() {
                println!("Lewat tempo: -");
            } else {
                println!("Lewat tempo: {}", report.overdue.join(", "));
            }
            let hours = report.minutes_logged as f64 / 60.0;
            println!("Waktu: {hours:.2} jam ({} menit)", report.minutes_logged);
            for (id, minutes) in &report.minutes_by_package {
                println!("  {id}: {minutes} menit");
            }
        }
        Action::Import { project, file } => {
            let text = fs::read_to_string(file)?;
            let mut portfolio = load(&args.store)?;
            let report = if is_json(file) {
                import_json(&mut portfolio, role, project, &text)?
            } else {
                import_csv(&mut portfolio, role, project, &text)?
            };
            save(&args.store, &portfolio)?;
            print_import_report(&report);
        }
        Action::Export {
            project,
            format,
            out,
        } => {
            let portfolio = load(&args.store)?;
            let text = match format.as_str() {
                "csv" => export_csv(&portfolio, project)?,
                "json" => export_json(&portfolio, project)?,
                other => {
                    return Err(format!("format tidak dikenal: {other} (csv atau json)").into());
                }
            };
            match out {
                Some(path) => fs::write(path, text)?,
                None => print!("{text}"),
            }
        }
    }
    Ok(())
}

fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

fn print_import_report(report: &ImportReport) {
    println!(
        "ditambahkan: {}, tidak berubah: {}, konflik: {}, ditolak: {}",
        report.added.len(),
        report.unchanged.len(),
        report.conflicts.len(),
        report.rejected.len()
    );
    for id in &report.added {
        println!("  + {id}");
    }
    for issue in &report.conflicts {
        eprintln!(
            "konflik baris {} ({}): {}",
            issue.row, issue.id, issue.detail
        );
    }
    for issue in &report.rejected {
        eprintln!(
            "ditolak baris {} ({}): {}",
            issue.row, issue.id, issue.detail
        );
    }
    if !report.ignored_fields.is_empty() {
        eprintln!(
            "kolom atau field tidak dikenal, tidak diimpor: {}",
            report.ignored_fields.join(", ")
        );
    }
}

fn optional_date(text: Option<&str>) -> Result<Option<NaiveDate>, Box<dyn Error>> {
    match text {
        Some(value) => parse_date(value).map(Some),
        None => Ok(None),
    }
}

fn parse_date(text: &str) -> Result<NaiveDate, Box<dyn Error>> {
    NaiveDate::parse_from_str(text, DATE)
        .map_err(|_| Box::<dyn Error>::from(format!("tanggal tidak valid (YYYY-MM-DD): {text}")))
}

fn date_text(date: Option<NaiveDate>) -> String {
    date.map_or_else(|| "-".to_owned(), |d| d.format(DATE).to_string())
}
