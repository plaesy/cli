//! Services flow: hanya membangun request. Pelaksanaannya lewat `ApiClient`.

use super::super::{ApiClient, ApiRequest};
use super::model::modules_from_flow_json;
use crate::adapter::http::document_path;

/// Kind dokumen flow di server (`flow-ir/1`, `/` di-encode menjadi `%2F` pada path).
pub const FLOW_KIND: &str = "flow-ir/1";

/// Path dokumen flow dengan id tertentu.
#[must_use]
pub fn flow_path(flow_id: &str) -> String {
    document_path(FLOW_KIND, flow_id)
}

/// Request untuk menyimpan flow dengan id tertentu.
#[must_use]
pub fn save_request(flow_id: &str, body: &str) -> ApiRequest {
    ApiRequest {
        method: "PUT",
        path: flow_path(flow_id),
        body: Some(body.to_owned()),
    }
}

/// Request untuk memuat flow.
#[must_use]
pub fn load_request(flow_id: &str) -> ApiRequest {
    ApiRequest {
        method: "GET",
        path: flow_path(flow_id),
        body: None,
    }
}

/// Hasil membaca daftar flow: flow yang bisa dibaca (id dan nama), dan id yang tidak bisa
/// dibaca. Flow yang tidak bisa dibaca tetap dicatat, tidak dibuang diam-diam (UX-UI-004).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlowListing {
    pub readable: Vec<(String, String)>,
    pub unreadable: Vec<String>,
}

/// Membaca setiap `ids` lewat `client`. Urutan `ids` dipertahankan.
#[must_use]
pub fn list_flows(client: &dyn ApiClient, ids: &[String]) -> FlowListing {
    let mut listing = FlowListing::default();
    for id in ids {
        let read = client
            .send(load_request(id))
            .and_then(|text| modules_from_flow_json(&text).map(|(name, _)| name));
        match read {
            Ok(name) => listing.readable.push((id.clone(), name)),
            Err(_) => listing.unreadable.push(id.clone()),
        }
    }
    listing
}

/// Membuat kode Rust dari dokumen flow lewat adapter codegen. Modul yang tidak didukung tercatat
/// sebagai kehilangan di laporan, tidak dibuang diam-diam.
///
/// # Errors
///
/// Galat bila dokumen melanggar aturan semantik flow-ir.
pub fn generate_rust(
    doc: &serde_json::Value,
) -> Result<plaesy_adapter_codegen_rust::Generated, String> {
    plaesy_adapter_codegen_rust::generate(doc).map_err(|error| error.to_string())
}

/// Mengirim request simpan lewat klien yang diberikan.
///
/// # Errors
///
/// Galat dari klien.
pub fn save(client: &dyn ApiClient, flow_id: &str, body: &str) -> Result<String, String> {
    client.send(save_request(flow_id, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Recorder(RefCell<Vec<ApiRequest>>);

    impl ApiClient for Recorder {
        fn send(&self, request: ApiRequest) -> Result<String, String> {
            self.0.borrow_mut().push(request);
            Ok("ok".to_owned())
        }
    }

    #[test]
    fn save_builds_a_put_to_the_flow_path() {
        let client = Recorder(RefCell::new(Vec::new()));
        assert_eq!(save(&client, "flw_1", "{}"), Ok("ok".to_owned()));
        let sent = client.0.borrow();
        assert_eq!(sent[0].method, "PUT");
        assert_eq!(sent[0].path, "/v1/documents/flow-ir%2F1/flw_1");
    }

    #[test]
    fn load_has_no_body() {
        assert_eq!(load_request("flw_1").body, None);
    }

    struct Campuran;

    impl ApiClient for Campuran {
        fn send(&self, request: ApiRequest) -> Result<String, String> {
            if request.path.ends_with("/a") {
                Ok(r#"{"name":"kirim-faktur","modules":[]}"#.to_owned())
            } else if request.path.ends_with("/b") {
                Ok("{ bukan json".to_owned())
            } else {
                Err("dokumen tidak ditemukan".to_owned())
            }
        }
    }

    #[test]
    fn gap_ux_ui_004_flow_rusak_tetap_tercatat_di_daftar() {
        let ids = ["a", "b", "c"].map(String::from);
        let listing = list_flows(&Campuran, &ids);
        assert_eq!(
            listing.readable,
            vec![("a".to_owned(), "kirim-faktur".to_owned())]
        );
        assert_eq!(listing.unreadable, vec!["b".to_owned(), "c".to_owned()]);
    }
}
