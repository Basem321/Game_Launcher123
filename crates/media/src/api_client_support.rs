//! Test-only helpers for the real-Ureq provider integration tests.
use crate::models::{map_ureq, HttpResponse, HttpTransport};
use radial_core::naming::NameCandidate;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub(crate) struct TestUreqTransport(ureq::Agent);

impl TestUreqTransport {
    pub fn with_timeout(timeout: Duration) -> Self {
        Self(
            ureq::AgentBuilder::new()
                .timeout_connect(timeout)
                .timeout_read(timeout)
                .timeout_write(timeout)
                .timeout(timeout)
                .build(),
        )
    }
}

impl HttpTransport for TestUreqTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        let mut req = self.0.get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.call())
    }

    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<HttpResponse, String> {
        let mut req = self.0.post(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.send_string(body))
    }
}

#[derive(Clone)]
pub(crate) struct CapturedReq {
    pub path: String,
    pub headers: Vec<(String, String)>,
}

pub(crate) enum MockReply {
    Raw(u16, &'static str, String, Vec<(&'static str, &'static str)>),
    SleepThen(u64, u16, String),
    Disconnect,
}

pub(crate) fn spawn_mock_http<F>(handler: F) -> (String, Arc<Mutex<Vec<CapturedReq>>>)
where
    F: Fn(&str, usize) -> MockReply + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let cap_clone = Arc::clone(&captured);
    let handler = Arc::new(handler);
    thread::spawn(move || {
        for (idx, stream) in listener.incoming().enumerate() {
            let Ok(sock) = stream else { break };
            let cap = Arc::clone(&cap_clone);
            let handler = Arc::clone(&handler);
            thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut sock = sock;
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end = loop {
                    let n = sock.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                    if buf.len() > 64 * 1024 {
                        return;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let mut lines = head.lines();
                let req_line = lines.next().unwrap_or("");
                let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let mut headers = Vec::new();
                let mut content_length = 0usize;
                for line in lines {
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let value = v.trim().to_owned();
                        if key == "content-length" {
                            content_length = value.parse().unwrap_or(0);
                        }
                        headers.push((key, value));
                    }
                }
                while buf.len() < header_end + content_length {
                    let n = sock.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                cap.lock().unwrap().push(CapturedReq {
                    path: path.clone(),
                    headers,
                });
                match handler(&path, idx) {
                    MockReply::Disconnect => {}
                    MockReply::SleepThen(ms, status, body) => {
                        thread::sleep(Duration::from_millis(ms));
                        let resp = format!(
                            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = sock.write_all(resp.as_bytes());
                    }
                    MockReply::Raw(status, ctype, body, extra) => {
                        let mut head = format!(
                            "HTTP/1.1 {status} Mock\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n",
                            body.len()
                        );
                        for (k, v) in extra {
                            head.push_str(&format!("{k}: {v}\r\n"));
                        }
                        head.push_str("\r\n");
                        let _ = sock.write_all(head.as_bytes());
                        let _ = sock.write_all(body.as_bytes());
                    }
                }
                let _ = sock.shutdown(std::net::Shutdown::Both);
            });
        }
    });
    (format!("http://{addr}"), captured)
}

pub(crate) fn cands(name: &str) -> Vec<NameCandidate> {
    vec![NameCandidate {
        name: name.into(),
        reduced: false,
        kind: String::from("exact"),
    }]
}
