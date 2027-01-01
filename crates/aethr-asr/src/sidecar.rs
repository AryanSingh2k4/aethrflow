//! External-recognizer adapter (0.1.0 ships this rather than a 600 MB runtime).
//!
//! The protocol is intentionally dumb and debuggable: write a 16 kHz mono WAV,
//! run a CLI recognizer over it, read text back. That means any
//! `whisper-cli.exe`-style binary works without new Rust dependencies, and a
//! failed sidecar is a typed error rather than an app restart.
//!
//! # Properties this module guarantees
//!
//! * **No hangs.** The child is polled every 10 ms; past the timeout it is
//!   killed and [`AsrError::Timeout`] is returned. The timeout covers the
//!   whole run, not just the initial spawn.
//! * **No leaks.** WAV and (optional) `.txt` output are removed by a [`Drop`]
//!   guard on every path, including spawn failure, non-zero exit and timeout.
//! * **No panics.** Every OS failure becomes an [`AsrError`].
//!
//! Temp files live in [`std::env::temp_dir`] as `aethr-<pid>-<counter>.wav`
//! and are unique per process invocation even when several dictations overlap.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::{elapsed_ms, io_error, AsrError, Engine, Transcript, MIN_SAMPLES};

/// Default hard timeout for one recognition, in seconds.
///
/// Long enough for a CPU-only Whisper pass on a 30 s dictation, short enough
/// that a wedged model cannot freeze the pipeline (G3).
pub const DEFAULT_TIMEOUT_SECS: u64 = 60;

const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// How long to wait for stdout/stderr readers after the child exits.
const READER_DRAIN_TIMEOUT: Duration = Duration::from_millis(500);
/// Cap on captured stdout/stderr so a runaway engine cannot exhaust memory.
const MAX_CAPTURE_BYTES: u64 = 1 << 20;

/// Runs an external recognizer over a temporary 16 kHz mono WAV.
///
/// `args` is a template; `{model}`, `{wav}` and `{out}` are substituted:
///
/// ```no_run
/// use std::path::PathBuf;
/// use aethr_asr::SidecarAsr;
///
/// let engine = SidecarAsr::new(
///     PathBuf::from(r"C:\Aethr\whisper-cli.exe"),
///     PathBuf::from(r"C:\Aethr\models\ggml-base.en.bin"),
///     ["-m", "{model}", "-f", "{wav}", "-nt", "-otxt", "-of", "{out}"]
///         .map(str::to_string)
///         .to_vec(),
/// )
/// .with_timeout(30);
/// # let _ = engine;
/// ```
///
/// `{out}` is the WAV stem with a `.txt` extension. Some builds of
/// `whisper-cli` append `.txt` to `-of` themselves; both locations are checked.
/// When `{out}` is absent from the template the engine's stdout is used.
pub struct SidecarAsr {
    exe: PathBuf,
    model: PathBuf,
    args: Vec<String>,
    timeout_secs: u64,
    name: String,
}

impl SidecarAsr {
    /// Build an engine for `exe` reading `model`, with no timeout change (60 s).
    pub fn new(exe: PathBuf, model: PathBuf, args: Vec<String>) -> Self {
        let name = exe
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| "sidecar".to_string());

        Self {
            exe,
            model,
            args,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            name,
        }
    }

    /// Set the hard timeout. Values below one second are raised to one second.
    pub fn with_timeout(mut self, seconds: u64) -> Self {
        self.timeout_secs = seconds.max(1);
        self
    }

    /// Substitute `{model}`, `{wav}` and `{out}` in the argument template.
    fn expand_args(&self, wav: &Path, out: &Path) -> Vec<String> {
        let model = self.model.to_string_lossy();
        let wav = wav.to_string_lossy();
        let out = out.to_string_lossy();

        self.args
            .iter()
            .map(|arg| {
                arg.replace("{model}", &model)
                    .replace("{wav}", &wav)
                    .replace("{out}", &out)
            })
            .collect()
    }

    /// Whether the template asks the engine to write a text file.
    fn template_uses_out(&self) -> bool {
        self.args.iter().any(|arg| arg.contains("{out}"))
    }
}

impl Engine for SidecarAsr {
    fn name(&self) -> &str {
        &self.name
    }

    /// Checked on every call, not cached: the model is downloaded on first run
    /// (PLAN D6), so readiness can change while the app is open.
    fn is_ready(&self) -> bool {
        self.exe.is_file() && self.model.is_file()
    }

    fn transcribe(&mut self, pcm_16k: &[f32]) -> Result<Transcript, AsrError> {
        // Readiness first: a missing engine must report NotReady and never
        // touch the filesystem or spawn anything, even for empty audio.
        if !self.is_ready() {
            return Err(AsrError::NotReady);
        }
        if pcm_16k.is_empty() {
            return Err(AsrError::EmptyAudio);
        }
        if pcm_16k.len() < MIN_SAMPLES {
            return Err(AsrError::TooShort);
        }

        let wav_path = temp_wav_path();
        let out_path = wav_path.with_extension("txt");
        // Created (and stale files cleared) before writing, so every early
        // return below — including a failed write or spawn — cleans up.
        let _guard = TempGuard::new(&wav_path, &out_path);

        crate::write_wav_16k_mono(&wav_path, pcm_16k)?;

        let uses_out = self.template_uses_out();
        let args = self.expand_args(&wav_path, &out_path);

        let mut command = Command::new(&self.exe);
        command
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: no console flash while the user is dictating.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let started = Instant::now();
        let child = command
            .spawn()
            .map_err(|error| AsrError::Spawn(format!("{}: {error}", self.exe.display())))?;
        let timeout = Duration::from_secs(self.timeout_secs);
        let (stdout_text, stderr_text) = run_child(child, timeout)?;
        let latency_ms = elapsed_ms(started);

        // Preference order: the requested output file, then stdout. An output
        // file that exists but is empty falls back to stdout so a recognizer
        // that logs to both does not lose the transcript.
        let mut text = clean_output(&stdout_text);
        if uses_out {
            if let Some(raw) = read_text_file(&out_path) {
                let from_file = clean_output(&raw);
                if !from_file.is_empty() {
                    text = from_file;
                }
            }
        }

        if text.is_empty() {
            return Err(AsrError::Exit(format!(
                "the speech engine produced no text{}",
                stderr_excerpt(&stderr_text)
            )));
        }

        Ok(Transcript {
            text,
            engine: self.name.clone(),
            latency_ms,
        })
    }
}

/// Normalise recognizer output into one line of transcript.
///
/// * Drops whisper-cli timestamp lines (`[00:00:00.000 --> ...]`).
/// * Joins remaining lines with a single space and collapses all internal
///   whitespace, because injection expects a single paragraph.
/// * Trims leading/trailing whitespace.
pub fn clean_output(raw: &str) -> String {
    raw.lines()
        .filter(|line| !line.trim_start().starts_with('['))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Spawn, wait with a hard timeout, and capture both streams.
fn run_child(mut child: Child, timeout: Duration) -> Result<(String, String), AsrError> {
    let (sender, receiver) = mpsc::channel::<(bool, String)>();
    let mut readers = 0usize;

    if let Some(stdout) = child.stdout.take() {
        if spawn_reader(stdout, true, sender.clone()) {
            readers += 1;
        }
    }
    if let Some(stderr) = child.stderr.take() {
        if spawn_reader(stderr, false, sender.clone()) {
            readers += 1;
        }
    }
    drop(sender);

    let started = Instant::now();
    let status: ExitStatus = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    // Kill and reap. Do not drain readers here: a detached
                    // grandchild may still hold the pipe open, and the caller
                    // is waiting on a bounded result.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AsrError::Timeout);
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io_error("could not wait for the speech engine", error));
            }
        }
    };

    // The child has exited; give the reader threads a bounded moment to
    // deliver whatever is still buffered.
    let mut stdout_text = String::new();
    let mut stderr_text = String::new();
    let drain_deadline = Instant::now() + READER_DRAIN_TIMEOUT;
    let mut received = 0usize;
    while received < readers {
        let Some(remaining) = drain_deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        match receiver.recv_timeout(remaining) {
            Ok((is_stdout, text)) => {
                received += 1;
                if is_stdout {
                    stdout_text = text;
                } else {
                    stderr_text = text;
                }
            }
            Err(_) => break,
        }
    }

    if !status.success() {
        return Err(AsrError::Exit(format!(
            "the speech engine exited with {}{}",
            describe_status(&status),
            stderr_excerpt(&stderr_text)
        )));
    }

    Ok((stdout_text, stderr_text))
}

/// Read one pipe to a lossy UTF-8 string on its own thread.
///
/// Returns `false` when the thread could not be started; the pipe is then
/// closed and the child sees EOF instead of deadlocking on a full buffer.
fn spawn_reader<R>(mut reader: R, is_stdout: bool, sender: Sender<(bool, String)>) -> bool
where
    R: Read + Send + 'static,
{
    thread::Builder::new()
        .name("aethr-asr-reader".to_string())
        .spawn(move || {
            let mut buffer = Vec::new();
            let _ = reader
                .by_ref()
                .take(MAX_CAPTURE_BYTES)
                .read_to_end(&mut buffer);
            let _ = sender.send((is_stdout, String::from_utf8_lossy(&buffer).into_owned()));
        })
        .is_ok()
}

fn describe_status(status: &ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("code {code}"),
        None => "a signal".to_string(),
    }
}

fn stderr_excerpt(stderr: &str) -> String {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let excerpt: String = trimmed.chars().take(240).collect();
    format!(": {excerpt}")
}

/// Read `path`, falling back to `path.txt` (some `-of` implementations append
/// the extension themselves). Unreadable files yield `None` so the caller can
/// fall back to stdout.
fn read_text_file(path: &Path) -> Option<String> {
    let mut appended = path.as_os_str().to_os_string();
    appended.push(".txt");

    for candidate in [path.to_path_buf(), PathBuf::from(appended)] {
        if let Ok(bytes) = fs::read(&candidate) {
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    None
}

fn temp_wav_path() -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("aethr-{}-{counter}.wav", std::process::id()))
}

/// Deletes the WAV and any possible text output on drop, on every path.
struct TempGuard {
    paths: Vec<PathBuf>,
}

impl TempGuard {
    fn new(wav: &Path, out: &Path) -> Self {
        let mut appended = out.as_os_str().to_os_string();
        appended.push(".txt");

        let guard = Self {
            paths: vec![
                wav.to_path_buf(),
                out.to_path_buf(),
                PathBuf::from(appended),
            ],
        };
        // Clear anything a previous crashed process left with this name.
        guard.clear();
        guard
    }

    fn clear(&self) {
        for path in &self.paths {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::collections::HashSet;
    use std::sync::{Mutex, MutexGuard};

    /// Sidecar tests that touch the shared temp dir must not run concurrently,
    /// otherwise one test's leftover-file snapshot sees the other's WAV.
    static SIDECAR_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn lock() -> MutexGuard<'static, ()> {
        SIDECAR_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn manifest_file(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)
    }

    #[test]
    fn clean_output_strips_timestamps_and_collapses_whitespace() {
        // 1. A timestamped line is discarded entirely.
        assert_eq!(
            clean_output("[00:00:00.000 --> 00:00:02.000]   Hello there.\n"),
            ""
        );
        // 2. Newlines and runs of spaces collapse to single spaces.
        assert_eq!(
            clean_output("  Hello   world \n\n  again \r\n"),
            "Hello world again"
        );
        // 3. Plain lines are joined into one paragraph.
        assert_eq!(
            clean_output("Line one.\nLine two.\n"),
            "Line one. Line two."
        );
        // 4. Timestamp blocks around real speech are dropped, speech kept.
        assert_eq!(
            clean_output(
                "[00:00:00.000 --> 00:00:01.000]  Ignored\n\
                 Spoken words here\n\
                 [00:00:01.000 --> 00:00:02.000]  Also ignored\n"
            ),
            "Spoken words here"
        );
    }

    #[test]
    fn argument_template_substitution() {
        let engine = SidecarAsr::new(
            PathBuf::from("whisper-cli.exe"),
            PathBuf::from(r"C:\models\ggml-base.en.bin"),
            [
                "-m", "{model}", "-f", "{wav}", "-nt", "-otxt", "-of", "{out}",
            ]
            .map(str::to_string)
            .to_vec(),
        );

        let expanded = engine.expand_args(
            Path::new(r"C:\tmp\aethr-1-0.wav"),
            Path::new(r"C:\tmp\aethr-1-0.txt"),
        );

        assert_eq!(
            expanded,
            vec![
                "-m",
                r"C:\models\ggml-base.en.bin",
                "-f",
                r"C:\tmp\aethr-1-0.wav",
                "-nt",
                "-otxt",
                "-of",
                r"C:\tmp\aethr-1-0.txt",
            ]
        );
        assert!(engine.template_uses_out());
    }

    #[test]
    fn missing_executable_is_not_ready_and_does_not_spawn() {
        let mut engine = SidecarAsr::new(
            PathBuf::from("aethr-definitely-missing-engine.exe"),
            manifest_file("Cargo.toml"),
            vec!["-m".to_string(), "{model}".to_string()],
        );

        assert!(!engine.is_ready());
        assert_eq!(engine.transcribe(&[0.0; 1_600]), Err(AsrError::NotReady));
    }

    #[test]
    fn missing_model_is_not_ready() {
        let mut engine = SidecarAsr::new(
            std::env::current_exe().expect("test binary path"),
            PathBuf::from("aethr-definitely-missing-model.bin"),
            Vec::new(),
        );

        assert!(!engine.is_ready());
        assert_eq!(engine.transcribe(&[0.0; 1_600]), Err(AsrError::NotReady));
    }

    #[test]
    fn empty_and_short_audio_are_rejected() {
        let mut engine = SidecarAsr::new(
            std::env::current_exe().expect("test binary path"),
            manifest_file("Cargo.toml"),
            Vec::new(),
        );
        assert!(engine.is_ready());

        assert_eq!(engine.transcribe(&[]), Err(AsrError::EmptyAudio));
        assert_eq!(engine.transcribe(&[0.0; 100]), Err(AsrError::TooShort));
    }

    #[test]
    fn out_file_suffix_fallback_is_read() {
        let _guard = lock();
        let out = temp_wav_path().with_extension("txt");
        let mut appended = out.as_os_str().to_os_string();
        appended.push(".txt");
        let appended = PathBuf::from(appended);

        fs::write(&appended, "text from the appended file\n").expect("write fixture");
        let read = read_text_file(&out);
        let _ = fs::remove_file(&appended);

        assert_eq!(read.as_deref(), Some("text from the appended file\n"));
    }

    #[cfg(windows)]
    fn windows_sidecar(template: Vec<String>, timeout_secs: u64) -> SidecarAsr {
        let exe = std::env::var_os("COMSPEC")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        SidecarAsr::new(exe, manifest_file("Cargo.toml"), template).with_timeout(timeout_secs)
    }

    /// A quoting-safe writer for the `{out}` test: PowerShell is invoked
    /// directly (no `cmd /C` quote mangling) and writes its output file itself.
    #[cfg(windows)]
    fn powershell() -> Option<PathBuf> {
        let root = std::env::var_os("SystemRoot")?;
        let exe = PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        exe.is_file().then_some(exe)
    }

    #[cfg(windows)]
    fn temp_files() -> HashSet<PathBuf> {
        let prefix = format!("aethr-{}-", std::process::id());
        let mut files = HashSet::new();
        if let Ok(entries) = fs::read_dir(std::env::temp_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.starts_with(&prefix))
                    .unwrap_or(false)
                {
                    files.insert(path);
                }
            }
        }
        files
    }

    #[cfg(windows)]
    #[test]
    fn sidecar_timeout_is_enforced() {
        let _guard = lock();
        let mut engine = windows_sidecar(
            vec!["/C".to_string(), "ping -n 6 127.0.0.1 > nul".to_string()],
            1,
        );
        assert!(engine.is_ready());

        let started = Instant::now();
        let result = engine.transcribe(&[0.0; 1_600]);
        let elapsed = started.elapsed();

        assert_eq!(result, Err(AsrError::Timeout));
        assert!(
            elapsed >= Duration::from_millis(900),
            "timeout fired early: {elapsed:?}"
        );
        assert!(
            // "within ~2 s": 1 s timeout plus margin for a loaded machine.
            elapsed < Duration::from_millis(2_500),
            "timeout was not enforced: {elapsed:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn sidecar_reads_stdout_and_cleans_temp_files() {
        let _guard = lock();
        let before = temp_files();
        let mut engine = windows_sidecar(
            vec!["/C".to_string(), "echo hello from sidecar".to_string()],
            60,
        );

        let transcript = engine
            .transcribe(&[0.0; 1_600])
            .expect("echo should succeed");
        assert_eq!(transcript.text, "hello from sidecar");
        assert_eq!(transcript.engine, "cmd");

        let leftover: Vec<PathBuf> = temp_files().difference(&before).cloned().collect();
        assert!(leftover.is_empty(), "temp files leaked: {leftover:?}");
    }

    #[cfg(windows)]
    #[test]
    fn sidecar_reads_the_out_file_when_requested() {
        let _guard = lock();
        let Some(exe) = powershell() else {
            // PowerShell is part of every supported Windows install; if it is
            // genuinely absent, skip rather than fail for the environment.
            return;
        };
        let before = temp_files();
        let mut engine = SidecarAsr::new(
            exe,
            manifest_file("Cargo.toml"),
            vec![
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-Command".to_string(),
                "Set-Content -LiteralPath '{out}' -Value 'spoken from file'".to_string(),
            ],
        )
        .with_timeout(60);

        let transcript = engine
            .transcribe(&[0.0; 1_600])
            .expect("file-writing sidecar should succeed");
        assert_eq!(transcript.text, "spoken from file");

        let leftover: Vec<PathBuf> = temp_files().difference(&before).cloned().collect();
        assert!(leftover.is_empty(), "temp files leaked: {leftover:?}");
    }

    #[cfg(windows)]
    #[test]
    fn sidecar_reports_nonzero_exit() {
        let _guard = lock();
        let mut engine = windows_sidecar(
            vec![
                "/C".to_string(),
                "echo it broke 1>&2 & exit /b 3".to_string(),
            ],
            60,
        );

        match engine.transcribe(&[0.0; 1_600]) {
            Err(AsrError::Exit(message)) => {
                assert!(message.contains("code 3"), "unexpected message: {message}");
                assert!(message.contains("it broke"), "stderr missing: {message}");
            }
            other => panic!("expected Exit, got {other:?}"),
        }
    }
}
