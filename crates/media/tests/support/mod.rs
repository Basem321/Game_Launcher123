#![allow(dead_code)]
//! Shared fixtures for media pipeline integration tests.

use radial_media::models::{HttpResponse, HttpTransport};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

pub type RecordedRequest = (String, Vec<(String, String)>, String);

#[derive(Default)]
pub struct MockTransport {
    pub responses: Mutex<VecDeque<(String, Result<HttpResponse, String>)>>,
    pub calls: Mutex<Vec<String>>,
    /// BUG-085: full (url, headers, body) records so tests can assert
    /// Authorization/Content-Type/token bodies instead of ignoring them.
    pub requests: Mutex<Vec<RecordedRequest>>,
    /// URLs that matched no queued response (synthetic 404s). Tests
    /// that care can assert this is empty via `assert_no_unmatched`.
    pub unmatched: Mutex<Vec<String>>,
}

impl MockTransport {
    pub fn push_get(&self, contains: &str, status: u16, body: &str) {
        self.push_get_retry_after(contains, status, body, None);
    }

    pub fn push_get_retry_after(
        &self,
        contains: &str,
        status: u16,
        body: &str,
        retry_after_secs: Option<u64>,
    ) {
        self.responses.lock().unwrap().push_back((
            contains.to_owned(),
            Ok(HttpResponse {
                status,
                body: body.to_owned(),
                retry_after_secs,
            }),
        ));
    }

    pub fn push_post(&self, contains: &str, status: u16, body: &str) {
        self.push_get(contains, status, body);
    }

    #[allow(dead_code)] // shared support module across test binaries
    pub fn push_post_retry_after(
        &self,
        contains: &str,
        status: u16,
        body: &str,
        retry_after_secs: Option<u64>,
    ) {
        self.push_get_retry_after(contains, status, body, retry_after_secs);
    }

    fn take_matching(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<HttpResponse, String> {
        self.calls.lock().unwrap().push(url.to_owned());
        self.requests.lock().unwrap().push((
            url.to_owned(),
            headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body.to_owned(),
        ));
        let mut q = self.responses.lock().unwrap();
        if let Some(pos) = q.iter().position(|(pat, _)| url.contains(pat)) {
            let (_, res) = q.remove(pos).unwrap();
            return res;
        }
        self.unmatched.lock().unwrap().push(url.to_owned());
        Ok(HttpResponse {
            status: 404,
            body: String::new(),
            retry_after_secs: None,
        })
    }

    #[allow(dead_code)]
    pub fn assert_no_unmatched(&self) {
        let unmatched = self.unmatched.lock().unwrap();
        assert!(
            unmatched.is_empty(),
            "unexpected unmocked requests: {unmatched:?}"
        );
    }

    /// Remaining unconsumed queued responses (should be empty at test end).
    #[allow(dead_code)]
    pub fn pending_count(&self) -> usize {
        self.responses.lock().unwrap().len()
    }
}

impl HttpTransport for MockTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.take_matching(url, headers, "")
    }

    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<HttpResponse, String> {
        self.take_matching(url, headers, body)
    }
}

#[allow(dead_code)]
pub fn test_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-media")
        .join(name)
}

pub mod online;
