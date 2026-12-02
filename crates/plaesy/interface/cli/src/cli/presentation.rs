//! `plaesy presentation`: impor, ekspor, dan render deck PPTX (workflow presentation terpilih).
//!
//! Deck disimpan sebagai JSON. Bagian yang tidak didukung dicatat di field `lost` dan selalu
//! dicetak ke stderr, tidak pernah dibuang diam-diam.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use plaesy_adapter_pptx::{read_pptx, write_pptx};
use plaesy_domain_presentation::{render_outline, Deck};

use super::CliResult;

/// Perintah presentation. Lihat `docs/commands/presentation.md` untuk cakupan yang didukung.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Baca .pptx menjadi deck JSON (ke --out atau stdout). Bagian yang tidak didukung dicetak ke stderr.
    Import {
        /// Berkas .pptx sumber
        pptx: PathBuf,
        /// Berkas JSON tujuan; kosong berarti stdout
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Tulis deck JSON menjadi .pptx. Bagian yang tercatat tidak didukung dicetak ke stderr.
    Export {
        /// Berkas deck JSON sumber
        deck: PathBuf,
        /// Berkas .pptx tujuan
        #[arg(long)]
        out: PathBuf,
    },
    /// Cetak outline teks deck dari .json atau .pptx
    Render {
        /// Berkas deck (.json) atau presentasi (.pptx)
        input: PathBuf,
    },
}

/// Menjalankan perintah presentation.
///
/// # Errors
///
/// Galat baca, tulis, parse JSON, atau galat paket PPTX.
pub fn run(args: &Args) -> CliResult {
    match &args.action {
        Action::Import { pptx, out } => {
            let deck = load_deck(pptx)?;
            report_losses(&deck);
            let json = serde_json::to_string_pretty(&deck)?;
            match out {
                Some(path) => fs::write(path, format!("{json}\n"))?,
                None => println!("{json}"),
            }
        }
        Action::Export { deck, out } => {
            let deck = load_deck(deck)?;
            report_losses(&deck);
            let bytes = write_pptx(&deck)?;
            fs::write(out, bytes)?;
            println!("{} slide ditulis ke {}", deck.slides.len(), out.display());
        }
        Action::Render { input } => {
            let deck = load_deck(input)?;
            print!("{}", render_outline(&deck));
        }
    }
    Ok(())
}

/// `.pptx` dibaca sebagai presentasi, selain itu sebagai deck JSON.
fn load_deck(path: &Path) -> Result<Deck, Box<dyn Error>> {
    let is_pptx = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pptx"));
    if is_pptx {
        let bytes = fs::read(path)?;
        Ok(read_pptx(&bytes)?)
    } else {
        let text = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&text)?)
    }
}

fn report_losses(deck: &Deck) {
    for loss in &deck.lost {
        let place = loss
            .slide
            .map_or_else(|| "deck".to_owned(), |n| format!("slide {n}"));
        eprintln!(
            "tidak didukung: {place}: {} ({})",
            loss.kind, loss.detail
        );
    }
}
