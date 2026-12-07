//! Shared fixtures for media pipeline integration tests.

use radial_media::models::{HttpResponse, HttpTransport};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
pub struct MockTransport {
    pub responses: Mutex<VecDeque<(String, Result<HttpResponse, String>)>>,
    pub calls: Mutex<Vec<String>>,
}

impl MockTransport {
    pub fn push_get(&self, contains: &str, status: u16, body: &str) {
        self.responses.lock().unwrap().push_back((
            contains.to_owned(),
            Ok(HttpResponse {
                status,
                body: body.to_owned(),
            }),
        ));
    }

    pub fn push_post(&self, contains: &str, status: u16, body: &str) {
        self.push_get(contains, status, body);
    }

    fn take_matching(&self, url: &str) -> Result<HttpResponse, String> {
        self.calls.lock().unwrap().push(url.to_owned());
        let mut q = self.responses.lock().unwrap();
        if let Some(pos) = q.iter().position(|(pat, _)| url.contains(pat)) {
            let (_, res) = q.remove(pos).unwrap();
            return res;
        }
        Ok(HttpResponse {
            status: 404,
            body: String::new(),
        })
    }
}

impl HttpTransport for MockTransport {
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.take_matching(url)
    }

    fn post(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
        _body: &str,
    ) -> Result<HttpResponse, String> {
        self.take_matching(url)
    }
}

pub fn test_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-media")
        .join(name)
}
