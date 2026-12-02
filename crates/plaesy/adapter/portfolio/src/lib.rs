//! Adapter portfolio: penyimpanan JSON berskema, impor paket kerja dari JSON atau CSV, dan ekspor.
//!
//! - `store`: berkas JSON dengan `schema`. Berkas dengan skema lain ditolak, bukan dibaca diam-diam.
//! - `import`: menambahkan paket kerja. Konflik ID dan baris yang gagal dilaporkan, data yang ada tidak ditimpa.
//! - `export`: keluaran CSV dan JSON untuk satu proyek.

pub mod csv;
pub mod export;
pub mod import;
pub mod store;

pub use export::{export_csv, export_json};
pub use import::{import_csv, import_json, ImportError, ImportReport, RowInput};
pub use store::{load, save, StoreError, SCHEMA};
