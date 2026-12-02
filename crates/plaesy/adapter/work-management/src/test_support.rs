//! Klien HTTP palsu untuk tes unit: merekam setiap permintaan dan membalas berurutan.

use plaesy_service::port::http::{HttpClient, HttpError, HttpRequest, HttpResponse};
use std::cell::RefCell;
use std::collections::VecDeque;

#[derive(Default)]
pub(crate) struct FakeHttp {
    replies: RefCell<VecDeque<HttpResponse>>,
    pub(crate) seen: RefCell<Vec<HttpRequest>>,
}

impl FakeHttp {
    pub(crate) fn with_replies(replies: &[(u16, &str)]) -> Self {
        Self {
            replies: RefCell::new(
                replies
                    .iter()
                    .map(|(status, body)| HttpResponse {
                        status: *status,
                        body: (*body).to_owned(),
                    })
                    .collect(),
            ),
            seen: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.seen.borrow().len()
    }

    /// Nilai header dari permintaan ke-`index`.
    pub(crate) fn header(&self, index: usize, name: &str) -> Option<String> {
        self.seen.borrow()[index]
            .headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    }
}

impl HttpClient for FakeHttp {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        self.seen.borrow_mut().push(request.clone());
        self.replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| HttpError("tidak ada balasan yang disiapkan".to_owned()))
    }
}
