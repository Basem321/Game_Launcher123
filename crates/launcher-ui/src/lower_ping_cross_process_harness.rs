//! Child-process harness: spawns the current test binary in child-worker
//! mode, enforces bounded waits, and captures exit codes/stderr.

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

fn child_test_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let exe = std::env::current_exe().expect("current test executable");
        let output = Command::new(exe)
            .arg("--list")
            .output()
            .expect("list child test binary");
        let text = String::from_utf8_lossy(&output.stdout);
        text.lines()
            .find_map(|line| {
                let name = line.trim_end().strip_suffix(": test")?;
                if name.ends_with("cross_process_child_worker") {
                    Some(name.trim().to_owned())
                } else {
                    None
                }
            })
            .expect("child worker test must be listed by the test binary")
    })
}

pub(super) struct Child {
    pub(super) label: String,
    pub(super) pid: u32,
    process: std::process::Child,
    stdin: std::process::ChildStdin,
    lines: Receiver<String>,
    stderr: Arc<Mutex<String>>,
    stderr_thread: Option<std::thread::JoinHandle<()>>,
}

impl Child {
    pub(super) fn send(&mut self, command: &str) {
        writeln!(self.stdin, "{command}").expect("write child stdin");
        self.stdin.flush().expect("flush child stdin");
    }

    pub(super) fn send_go(&mut self) {
        self.send("GO");
    }

    pub(super) fn expect_line(&mut self, marker: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.abort(&format!("timed out waiting for {marker:?}"));
            }
            match self.lines.recv_timeout(remaining) {
                Ok(line) => {
                    if let Some(index) = line.find(marker) {
                        return line[index..].trim_end().to_owned();
                    }
                }
                Err(_) => self.abort(&format!("timed out waiting for {marker:?}")),
            }
        }
    }

    pub(super) fn result(&mut self) -> Value {
        let line = self.expect_line("RESULT ", Duration::from_secs(30));
        let json = line.strip_prefix("RESULT ").expect("RESULT marker");
        match serde_json::from_str(json) {
            Ok(value) => value,
            Err(error) => self.abort(&format!("bad RESULT JSON ({error}): {json}")),
        }
    }

    pub(super) fn go_result(&mut self) -> Value {
        self.send_go();
        self.result()
    }

    fn join_stderr(&mut self) {
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
    }

    pub(super) fn abort(&mut self, reason: &str) -> ! {
        let _ = self.process.kill();
        let _ = self.process.wait();
        self.join_stderr();
        let stderr = self
            .stderr
            .lock()
            .map(|text| text.clone())
            .unwrap_or_default();
        panic!(
            "child {} (pid {}): {reason}\nchild stderr:\n{stderr}",
            self.label, self.pid
        );
    }

    pub(super) fn wait_exit(&mut self) -> Option<i32> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            match self.process.try_wait() {
                Ok(Some(status)) => {
                    self.join_stderr();
                    return status.code();
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        self.abort("timed out waiting for child exit");
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => self.abort(&format!("wait failed: {error}")),
            }
        }
    }

    pub(super) fn kill_and_wait(&mut self) -> Option<i32> {
        let _ = self.process.kill();
        self.wait_exit()
    }

    pub(super) fn release_and_wait(&mut self) -> Option<i32> {
        self.send("RELEASE");
        let line = self.expect_line("RELEASED ", Duration::from_secs(30));
        assert_eq!(
            line,
            format!("RELEASED {}", self.pid),
            "unexpected RELEASED line for {}",
            self.label
        );
        self.wait_exit()
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

pub(super) fn spawn_child(
    label: &str,
    role: &str,
    data_dir: &Path,
    trace: &Path,
    extra_env: &[(&str, &str)],
) -> Child {
    let mut command = Command::new(std::env::current_exe().expect("current test executable"));
    command
        .arg("--exact")
        .arg(child_test_name())
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env("RADIAL_TX_CHILD_ROLE", role)
        .env("RADIAL_LAUNCHER_DATA_DIR", data_dir)
        .env("RADIAL_TX_TRACE_FILE", trace)
        .env_remove("RADIAL_TX_TEST_FAIL_FEATURES_WRITE")
        .env_remove("RADIAL_TX_TEST_LOCK_TIMEOUT_MS")
        .env_remove("RADIAL_TX_FIELD")
        .env_remove("RADIAL_TX_VALUE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let mut process = command.spawn().expect("spawn child process");
    let pid = process.id();
    let stdin = process.stdin.take().expect("child stdin");
    let stdout = process.stdout.take().expect("child stdout");
    let stderr_pipe = process.stderr.take().expect("child stderr");
    let (lines_tx, lines_rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) => {
                    if lines_tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let stderr = Arc::new(Mutex::new(String::new()));
    let stderr_sink = stderr.clone();
    let stderr_thread = std::thread::spawn(move || {
        let mut collected = String::new();
        for line in BufReader::new(stderr_pipe).lines() {
            match line {
                Ok(line) => {
                    collected.push_str(&line);
                    collected.push('\n');
                }
                Err(_) => break,
            }
        }
        if let Ok(mut slot) = stderr_sink.lock() {
            *slot = collected;
        }
    });
    let mut child = Child {
        label: label.to_owned(),
        pid,
        process,
        stdin,
        lines: lines_rx,
        stderr,
        stderr_thread: Some(stderr_thread),
    };
    let ready = child.expect_line("READY ", Duration::from_secs(30));
    assert_eq!(
        ready,
        format!("READY {pid}"),
        "{}: unexpected READY handshake",
        child.label
    );
    child
}
