//! `plaesy design`: memeriksa, merender, dan mengedit dokumen design-ir/1 (ADR 0010).
//!
//! `validate` memeriksa aturan semantik. `render` menulis SVG ke stdout atau `-o`.
//! `edit` menerapkan daftar perintah JSON (lihat `designir::edit::parse_ops`) lewat
//! riwayat undo, lalu menyimpan hasilnya. Simpan dilakukan atomik: tulis ke berkas
//! sementara, lalu ganti. Catatan dan ringkasan selalu ke stderr.

use std::path::{Path, PathBuf};

use plaesy_adapter_design_ir::designir::edit::{parse_ops, History};
use plaesy_adapter_design_ir::designir::render::render_svg;
use plaesy_adapter_design_ir::designir::validate::validate;

use super::CliResult;

/// Argumen `plaesy design`.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// Tindakan yang dijalankan
    #[command(subcommand)]
    pub action: Action,
}

/// Tindakan `plaesy design`.
#[derive(Debug, clap::Subcommand)]
pub enum Action {
    /// Periksa aturan semantik design-ir/1
    Validate {
        /// Dokumen design-ir/1 (JSON)
        file: PathBuf,
    },
    /// Render satu halaman ke SVG
    Render {
        /// Dokumen design-ir/1 (JSON)
        file: PathBuf,
        /// Id halaman; default halaman pertama
        #[arg(long)]
        page: Option<String>,
        /// Berkas keluaran; default stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Terapkan daftar perintah edit (JSON array) lalu simpan
    Edit {
        /// Dokumen design-ir/1 (JSON)
        file: PathBuf,
        /// Berkas JSON berisi array perintah edit
        #[arg(long)]
        ops: PathBuf,
        /// Berkas keluaran; default menimpa `file`
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

/// Menjalankan tindakan `plaesy design`.
///
/// # Errors
///
/// Berkas tidak bisa dibaca atau ditulis, JSON tidak valid, dokumen melanggar
/// aturan design-ir/1, atau salah satu perintah edit gagal. Tidak ada keluaran
/// yang ditulis bila edit gagal.
pub fn run(args: &Args) -> CliResult {
    match &args.action {
        Action::Validate { file } => {
            let doc = read_json(file)?;
            let errors = validate(&doc);
            if errors.is_empty() {
                println!("valid: {}", file.display());
                return Ok(());
            }
            for error in &errors {
                eprintln!("galat: {error}");
            }
            Err(format!("{} galat semantik", errors.len()).into())
        }
        Action::Render { file, page, output } => {
            let doc = read_json(file)?;
            let rendered = render_svg(&doc, page.as_deref())?;
            for note in &rendered.notes {
                eprintln!("catatan: {note}");
            }
            match output {
                Some(path) => write_atomic(path, &rendered.svg)?,
                None => print!("{}", rendered.svg),
            }
            Ok(())
        }
        Action::Edit { file, ops, output } => {
            let doc = read_json(file)?;
            let ops = parse_ops(&read_json(ops)?)?;
            let mut history = History::new(doc)?;
            for (position, op) in ops.iter().enumerate() {
                history
                    .apply(op)
                    .map_err(|error| format!("perintah ke-{}: {error}", position + 1))?;
            }
            let target = output.as_deref().unwrap_or(file);
            let mut text = serde_json::to_string_pretty(history.doc())?;
            text.push('\n');
            write_atomic(target, &text)?;
            eprintln!(
                "{} perintah diterapkan, disimpan ke {}",
                ops.len(),
                target.display()
            );
            Ok(())
        }
    }
}

fn read_json(path: &Path) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

/// Menulis ke `path.tmp`, lalu mengganti `path`. Berkas asli tidak tersentuh bila penulisan gagal.
fn write_atomic(path: &Path, contents: &str) -> Result<(), std::io::Error> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, contents)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
#[path = "design_cmd_test.rs"]
mod design_cmd_test;
