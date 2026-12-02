//! `plaesy doc`: memeriksa, mengonversi, dan mengedit dokumen DOCX lewat model `document/1`.
//!
//! `inspect` menampilkan ringkasan dan laporan kehilangan. `convert` membaca lalu
//! menulis ulang paket DOCX. `edit` menerapkan daftar perintah JSON lewat riwayat undo,
//! lalu menyimpan hasilnya. Simpan dilakukan atomik. Laporan dan ringkasan ke stderr.

use std::path::{Path, PathBuf};

use plaesy_adapter_docx::{read, write};
use plaesy_domain_document::edit::{parse_ops, History};
use plaesy_domain_document::{Block, Document};

use super::CliResult;

/// Argumen `plaesy doc`.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// Tindakan yang dijalankan
    #[command(subcommand)]
    pub action: Action,
}

/// Tindakan `plaesy doc`.
#[derive(Debug, clap::Subcommand)]
pub enum Action {
    /// Tampilkan ringkasan dokumen dan laporan kehilangan impor
    Inspect {
        /// Berkas DOCX
        file: PathBuf,
    },
    /// Baca DOCX lalu tulis ulang dalam bentuk yang dinormalisasi
    Convert {
        /// Berkas DOCX masukan
        input: PathBuf,
        /// Berkas DOCX keluaran
        output: PathBuf,
    },
    /// Terapkan daftar perintah edit (JSON array) lalu simpan
    Edit {
        /// Berkas DOCX
        file: PathBuf,
        /// Berkas JSON berisi array perintah edit (lihat `plaesy_domain_document::edit::parse_ops`)
        #[arg(long)]
        ops: PathBuf,
        /// Berkas keluaran; default menimpa `file`
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

/// Menjalankan tindakan `plaesy doc`.
///
/// # Errors
///
/// Berkas tidak bisa dibaca atau ditulis, DOCX tidak valid atau melebihi batas,
/// JSON perintah tidak valid, atau salah satu perintah edit gagal. Bila edit gagal,
/// tidak ada yang ditulis.
pub fn run(args: &Args) -> CliResult {
    match &args.action {
        Action::Inspect { file } => {
            let imported = read(&std::fs::read(file)?)?;
            let (paragraphs, tables) = count_blocks(&imported.document);
            println!(
                "blok: {} (paragraf {paragraphs}, tabel {tables})",
                imported.document.blocks.len()
            );
            for (key, count) in &imported.losses {
                eprintln!("kehilangan: {key} x{count}");
            }
            Ok(())
        }
        Action::Convert { input, output } => {
            let imported = read(&std::fs::read(input)?)?;
            for (key, count) in &imported.losses {
                eprintln!("kehilangan: {key} x{count}");
            }
            write_atomic(output, &write(&imported.document)?)?;
            eprintln!("disimpan ke {}", output.display());
            Ok(())
        }
        Action::Edit { file, ops, output } => {
            let imported = read(&std::fs::read(file)?)?;
            let ops_text = std::fs::read_to_string(ops)?;
            let ops_value: serde_json::Value = serde_json::from_str(&ops_text)?;
            let ops = parse_ops(&ops_value)?;
            let mut history = History::new(imported.document)?;
            for (position, op) in ops.iter().enumerate() {
                history
                    .apply(op)
                    .map_err(|error| format!("perintah ke-{}: {error}", position + 1))?;
            }
            let target = output.as_deref().unwrap_or(file);
            write_atomic(target, &write(history.doc())?)?;
            eprintln!(
                "{} perintah diterapkan, disimpan ke {}",
                ops.len(),
                target.display()
            );
            Ok(())
        }
    }
}

fn count_blocks(doc: &Document) -> (usize, usize) {
    doc.blocks.iter().fold((0, 0), |(p, t), block| match block {
        Block::Paragraph(_) => (p + 1, t),
        Block::Table(_) => (p, t + 1),
    })
}

/// Menulis ke `path.tmp`, lalu mengganti `path`.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
#[path = "doc_cmd_test.rs"]
mod doc_cmd_test;
