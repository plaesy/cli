//! Galat domain portfolio.

use chrono::NaiveDate;

use crate::rules::{Action, Role, Status};

/// Galat operasi portfolio. Setiap aturan yang dilanggar punya varian sendiri.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PortfolioError {
    #[error("ID tidak boleh kosong")]
    EmptyId,
    #[error("peran {} tidak boleh {}", role.label(), action.label())]
    Forbidden { role: Role, action: Action },
    #[error("proyek {0} tidak ada")]
    UnknownProject(String),
    #[error("paket kerja {0} tidak ada")]
    UnknownPackage(String),
    #[error("{kind} {id} sudah ada")]
    Duplicate { kind: &'static str, id: String },
    #[error("dependensi {dependency} dari {package} tidak ada di proyek yang sama")]
    UnknownDependency { package: String, dependency: String },
    #[error("tanggal mulai {start} setelah tanggal jatuh tempo {due} untuk {id}")]
    InvalidDates {
        id: String,
        start: NaiveDate,
        due: NaiveDate,
    },
    #[error("status tidak boleh berubah dari {from} ke {to}")]
    InvalidTransition { from: Status, to: Status },
    #[error("waktu harus 1 sampai 1440 menit, bukan {0}")]
    InvalidMinutes(u32),
    #[error("dependensi melingkar: {}", .0.join(" -> "))]
    Cycle(Vec<String>),
}
