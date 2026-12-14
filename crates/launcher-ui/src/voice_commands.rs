use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

static VOICE_PROCESS: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

/// Absolute PowerShell path (BUG-099): a bare `powershell.exe` relies
/// on PATH resolution; prefer the inbox copy under SystemRoot.
fn powershell_path() -> std::path::PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = std::path::PathBuf::from(root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if candidate.exists() {
            return candidate;
        }
    }
    std::path::PathBuf::from("powershell.exe")
}

#[tauri::command]
pub async fn start_voice_recognition(phrases: Vec<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || start_voice_recognition_sync(phrases))
        .await
        .map_err(|err| err.to_string())?
}

fn start_voice_recognition_sync(phrases: Vec<String>) -> Result<(), String> {
    if phrases.is_empty() {
        return Err("There are no game names to recognize".to_owned());
    }
    let slot = VOICE_PROCESS.get_or_init(|| Mutex::new(None));
    let mut slot = slot
        .lock()
        .map_err(|_| "voice service is unavailable".to_owned())?;
    if let Some(mut old) = slot.take() {
        let _ = old.kill();
        let _ = old.wait();
    }

    let script = r#"
$ErrorActionPreference = 'Stop'
$raw = [Console]::ReadLine()
$phrases = ConvertFrom-Json -InputObject $raw
Add-Type -AssemblyName System.Speech
$choices = New-Object System.Speech.Recognition.Choices
foreach ($phrase in $phrases) { if ($phrase) { [void]$choices.Add([string]$phrase) } }
$builder = New-Object System.Speech.Recognition.GrammarBuilder
$builder.Append($choices)
$recognizer = New-Object System.Speech.Recognition.SpeechRecognitionEngine([cultureinfo]'en-US')
$recognizer.LoadGrammar((New-Object System.Speech.Recognition.Grammar($builder)))
$recognizer.SetInputToDefaultAudioDevice()
$script:recognizedPhrase = $null
$handler = [System.Speech.Recognition.SpeechRecognizedEventHandler]{
  param($sender, $eventArgs)
  if ($eventArgs.Result.Confidence -gt 0.5) { $script:recognizedPhrase = $eventArgs.Result.Text }
}
$recognizer.add_SpeechRecognized($handler)
$recognizer.RecognizeAsync([System.Speech.Recognition.RecognizeMode]::Multiple)
[Console]::ReadLine() | Out-Null
$recognizer.RecognizeAsyncStop()
Start-Sleep -Milliseconds 150
if ($script:recognizedPhrase) { [Console]::WriteLine($script:recognizedPhrase) }
$recognizer.Dispose()
"#;

    let mut child = Command::new(powershell_path())
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Windows speech recognizer could not start: {error}"))?;
    let json = serde_json::to_vec(&phrases).map_err(|error| error.to_string())?;
    // BUG-099: never drop a live Child on error paths (dropping does
    // not kill it) — terminate explicitly first.
    let write_result = child
        .stdin
        .as_mut()
        .ok_or_else(|| "voice process input is unavailable".to_owned())
        .and_then(|stdin| {
            stdin
                .write_all(&[json.as_slice(), b"\n"].concat())
                .map_err(|error| error.to_string())
        });
    if let Err(error) = write_result {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    slot.replace(child);
    Ok(())
}

#[tauri::command]
pub async fn stop_voice_recognition() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(stop_voice_recognition_sync)
        .await
        .map_err(|err| err.to_string())?
}

fn stop_voice_recognition_sync() -> Result<Option<String>, String> {
    let slot = VOICE_PROCESS.get_or_init(|| Mutex::new(None));
    let mut child = slot
        .lock()
        .map_err(|_| "voice service is unavailable".to_owned())?
        .take();
    let Some(mut child) = child.take() else {
        return Ok(None);
    };
    if let Some(mut stdin) = child.stdin.take() {
        // BUG-099: a failed stop signal kills the child explicitly
        // instead of dropping it live and losing the phrase silently.
        if stdin.write_all(b"\n").is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("voice process input is unavailable".to_owned());
        }
        let _ = stdin.flush();
    }

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    let phrase = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((!phrase.is_empty()).then_some(phrase))
}
