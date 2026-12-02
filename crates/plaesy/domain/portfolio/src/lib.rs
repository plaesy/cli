//! Konteks domain portfolio (workflow manajemen proyek terpilih).
//!
//! - `model`: proyek, paket kerja, entri waktu, dan `Portfolio` dengan operasi yang memeriksa peran.
//! - `rules`: peran, aksi, dan siklus status.
//! - `schedule`: urutan dan tanggal dari dependensi selesai-ke-mulai.
//! - `report`: rekap status, lewat tempo, dan waktu per proyek.
//!
//! Crate ini tidak boleh bergantung pada I/O. Penyimpanan dan impor ada di `plaesy-adapter-portfolio`.

pub mod error;
pub mod model;
pub mod report;
pub mod rules;
pub mod schedule;

pub use error::PortfolioError;
pub use model::{Portfolio, Project, TimeEntry, WorkPackage};
pub use report::{project_report, ProjectReport};
pub use rules::{Action, Role, Status};
pub use schedule::{schedule, Scheduled};
