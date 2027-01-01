//! # aethr-clean — Tier 1, optional
//!
//! Tier 0 (the rules engine) always runs and always produces usable text.
//! Tier 1 is an **optional** local-LLM pass layered on top of it: given the
//! rules output, it may return a tidier candidate, or it may return `Err` and
//! have no opinion at all.
//!
//! **The fallback is the product.** If no model is configured, the model
//! crashes, hangs, or returns something unacceptable, the user still gets the
//! rules text. A missing model is not an error the user should ever see, so
//! [`apply`] reports nothing in that case (G3 — degrade, never block).
//!
//! **The diff guard is the only reason this crate is safe.** Model output is
//! never trusted: every non-empty candidate must pass
//! [`aethr_diffguard::guard`], which enforces G1 (never invent) and G2 (only
//! delete what was flagged retractable). A candidate that adds a word,
//! reorders words, or drops an unflagged word is discarded in favour of the
//! rules output. The discard is recorded in [`Cleaned::rejected`] for the
//! eval suite — and never includes the model's invented word, because that
//! text is untrusted.
//!
//! The 0.1.0 default is [`NoopCleaner`]: the tier is wired and tested but does
//! nothing until a sidecar is configured.

#![forbid(unsafe_code)]
#![deny(clippy::todo)]

use std::io::{Read, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use aethr_diffguard::Reject;

/// Default hard timeout for one cleanup, in seconds.
///
/// Short by design: Tier 1 is a latency bonus, never a gate. A wedged model
/// is killed and the caller falls back to the rules output (G3).
pub const DEFAULT_TIMEOUT_SECS: u64 = 8;

/// The 0.2.0 default system prompt: strict, short, and boring on purpose.
pub const DEFAULT_PROMPT: &str = "You clean up dictated text. You may delete filler words, stutters, and text the speaker explicitly retracted. You may fix punctuation and capitalization. You must not add words, must not change the meaning, and must not reorder anything. Never explain, never answer, never comment. Output only the cleaned sentence, with no quotes, labels, or preamble.";

const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Bound on waiting for pipe readers after the child exits.
const READER_DRAIN_TIMEOUT: Duration = Duration::from_millis(500);
/// Cap on captured stdout/stderr so a runaway model cannot exhaust memory.
const MAX_CAPTURE_BYTES: u64 = 1 << 20;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// The final text handed to the injector, plus the provenance of the pass.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Cleaned {
    pub text: String,
    /// true when the Tier 1 candidate survived the diff guard.
    pub llm_used: bool,
    /// Human-readable reason the candidate was discarded, when it was.
    pub rejected: Option<String>,
}

/// One cleanup provider.
///
/// Implementations are local-only (G4), synchronous, and must not panic.
/// `&mut self` is deliberate: a provider may own a sidecar process handle.
pub trait Cleaner: Send {
    /// Short, stable identifier for the provider.
    fn name(&self) -> &str;

    /// Whether [`Cleaner::clean`] can run right now (executable/model present).
    fn is_ready(&self) -> bool;

    /// Return a candidate rewrite. `Err` means "no opinion" — the caller keeps
    /// the rules output and shows nothing to the user.
    fn clean(&mut self, rules_text: &str, profile: &str) -> Result<String, CleanError>;
}

/// Always returns `Err(NotConfigured)`. The 0.1.0 default.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopCleaner;

impl Cleaner for NoopCleaner {
    fn name(&self) -> &str {
        "none"
    }

    fn is_ready(&self) -> bool {
        false
    }

    fn clean(&mut self, _rules_text: &str, _profile: &str) -> Result<String, CleanError> {
        Err(CleanError::NotConfigured)
    }
}

/// Why Tier 1 produced no candidate.
///
/// Every variant means "keep the rules output". [`apply`] deliberately hides
/// them from the user; they exist for diagnostics and the eval suite.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CleanError {
    /// No model is configured (or a configured file is missing).
    #[error("no cleanup model is configured")]
    NotConfigured,
    /// The sidecar process could not be started.
    #[error("could not start the cleanup model: {0}")]
    Spawn(String),
    /// The sidecar exceeded its hard timeout and was killed.
    #[error("the cleanup model did not finish in time")]
    Timeout,
    /// The sidecar exited unsuccessfully.
    #[error("the cleanup model failed: {0}")]
    Exit(String),
    /// A local I/O or process-control failure.
    #[error("could not talk to the cleanup model: {0}")]
    Io(String),
}

/// Runs an external binary: prompt + text on stdin, candidate on stdout.
///
/// `args` is an argument template; `{model}` is substituted with the model
/// path. The transcript is written as UTF-8 to stdin, prefixed with the system
/// prompt followed by `"\n---\n"`:
///
/// ```no_run
/// use std::path::PathBuf;
/// use aethr_clean::SidecarCleaner;
///
/// let cleaner = SidecarCleaner::new(
///     PathBuf::from(r"C:\Aethr\llama-cli.exe"),
///     PathBuf::from(r"C:\Aethr\models\qwen3-0.6b.gguf"),
///     ["-m", "{model}", "-n", "256", "--no-display-prompt"]
///         .map(str::to_string)
///         .to_vec(),
/// )
/// .with_timeout(8);
/// # let _ = cleaner;
/// ```
pub struct SidecarCleaner {
    exe: PathBuf,
    model: PathBuf,
    args: Vec<String>,
    timeout_secs: u64,
    prompt: String,
    name: String,
}

impl SidecarCleaner {
    /// Build a cleaner for `exe`, passing `model` through the `{model}` slot.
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
            prompt: DEFAULT_PROMPT.to_string(),
            name,
        }
    }

    /// Set the hard timeout. Values below one second are raised to one second.
    pub fn with_timeout(mut self, seconds: u64) -> Self {
        self.timeout_secs = seconds.max(1);
        self
    }

    /// Replace the default system prompt.
    pub fn with_prompt(mut self, prompt: &str) -> Self {
        self.prompt = prompt.to_string();
        self
    }

    /// Substitute `{model}` in the argument template.
    fn expand_args(&self) -> Vec<String> {
        let model = self.model.to_string_lossy();
        self.args
            .iter()
            .map(|arg| arg.replace("{model}", &model))
            .collect()
    }

    /// Exact bytes sent to the sidecar's stdin.
    fn stdin_payload(&self, rules_text: &str) -> String {
        format!("{}\n---\n{}", self.prompt, rules_text)
    }
}

impl Cleaner for SidecarCleaner {
    fn name(&self) -> &str {
        &self.name
    }

    /// Checked on every call, not cached: a model can be downloaded while the
    /// app is open (PLAN D6).
    fn is_ready(&self) -> bool {
        self.exe.is_file() && self.model.is_file()
    }

    fn clean(&mut self, rules_text: &str, _profile: &str) -> Result<String, CleanError> {
        if !self.is_ready() {
            return Err(CleanError::NotConfigured);
        }

        let args = self.expand_args();
        let payload = self.stdin_payload(rules_text);

        let mut command = Command::new(&self.exe);
        command
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: no console flash while the user is dictating.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = command
            .spawn()
            .map_err(|error| CleanError::Spawn(format!("{}: {error}", self.exe.display())))?;

        // The writer runs on its own thread so a large prompt/transcript can
        // never deadlock against a full stdout pipe.
        if let Err(error) = write_stdin(&mut child, payload) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }

        let (stdout_text, _stderr_text) = run_child(child, Duration::from_secs(self.timeout_secs))?;

        // An empty candidate is returned as-is: `apply` turns it into the
        // reported "came back empty" rejection instead of silently dropping it.
        // Line endings are normalised because a console-mode sidecar may echo
        // the prompt back as CRLF.
        let candidate = stdout_text.replace("\r\n", "\n").replace('\r', "\n");
        Ok(candidate.trim().to_string())
    }
}

/// The one function the pipeline calls.
///
/// Contract:
///
/// 1. Not ready, or `Err` from the provider: return the rules text with no
///    user-visible complaint. Silence is correct — a missing model is not the
///    user's problem.
/// 2. A candidate must pass [`aethr_diffguard::guard`] against `rules_text`
///    with the same `retracted` ranges the rules engine produced.
/// 3. Accepted: the candidate is returned with `llm_used: true`.
/// 4. Rejected: the rules text is returned with a plain-language
///    [`Cleaned::rejected`] sentence. The sentence never contains the invented
///    or reordered token — that is untrusted model output.
/// 5. An empty or whitespace-only candidate is always a rejection, so a
///    non-empty rules input can never produce an empty result.
pub fn apply(
    cleaner: &mut dyn Cleaner,
    rules_text: &str,
    retracted: &[Range<usize>],
    profile: &str,
) -> Cleaned {
    let fallback = |rejected: Option<String>| Cleaned {
        text: rules_text.to_string(),
        llm_used: false,
        rejected,
    };

    if !cleaner.is_ready() {
        return fallback(None);
    }

    let candidate = match cleaner.clean(rules_text, profile) {
        Ok(candidate) => candidate,
        Err(_) => return fallback(None),
    };

    if candidate.trim().is_empty() {
        return fallback(Some(reason_sentence(&Reject::Empty).to_string()));
    }

    let verdict = aethr_diffguard::guard(rules_text, &candidate, retracted);
    if verdict.accepted {
        Cleaned {
            text: candidate.trim().to_string(),
            llm_used: true,
            rejected: None,
        }
    } else {
        let reason = verdict
            .reason
            .as_ref()
            .map_or("the rewrite could not be verified", reason_sentence);
        fallback(Some(reason.to_string()))
    }
}

/// Plain-language description of a guard rejection.
///
/// The token inside the [`Reject`] variant is intentionally dropped: it is
/// model output, and it must not reach a user-facing string.
fn reason_sentence(reason: &Reject) -> &'static str {
    match reason {
        Reject::NewWord(_) => "the rewrite added a word that wasn't said",
        Reject::Reordered(_) => "the rewrite changed the order of words",
        Reject::UnflaggedDeletion(_) => "the rewrite dropped a word that wasn't retracted",
        Reject::Empty => "the rewrite came back empty",
    }
}

// ---------------------------------------------------------------------------
// Process plumbing
// ---------------------------------------------------------------------------

/// Feed `payload` to the child's stdin on a detached thread, then close it.
fn write_stdin(child: &mut Child, payload: String) -> Result<(), CleanError> {
    let Some(mut stdin) = child.stdin.take() else {
        return Ok(());
    };
    let bytes = payload.into_bytes();

    thread::Builder::new()
        .name("aethr-clean-stdin".to_string())
        .spawn(move || {
            let _ = stdin.write_all(&bytes);
            let _ = stdin.flush();
            // Dropping `stdin` here sends EOF, which is what makes line-based
            // readers such as `more` finish.
        })
        .map_err(|error| CleanError::Io(format!("could not start the stdin writer: {error}")))?;

    Ok(())
}

/// Poll the child until it exits or the timeout expires, capturing both pipes.
fn run_child(mut child: Child, timeout: Duration) -> Result<(String, String), CleanError> {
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
                    // Kill and reap. Do not drain readers: a detached
                    // grandchild may hold the pipe, and the caller is waiting
                    // on a bounded result.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CleanError::Timeout);
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CleanError::Io(format!(
                    "could not wait for the cleanup model: {error}"
                )));
            }
        }
    };

    // The child exited; give the readers a bounded moment to deliver whatever
    // is still buffered.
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
        return Err(CleanError::Exit(format!(
            "the cleanup model exited with {}{}",
            describe_status(&status),
            stderr_excerpt(&stderr_text)
        )));
    }

    Ok((stdout_text, stderr_text))
}

/// Read one pipe to a lossy UTF-8 string on its own thread.
///
/// Returns `false` when the thread could not be started; the pipe is then
/// closed so the child sees EOF instead of blocking on a full buffer.
fn spawn_reader<R>(mut reader: R, is_stdout: bool, sender: Sender<(bool, String)>) -> bool
where
    R: Read + Send + 'static,
{
    thread::Builder::new()
        .name("aethr-clean-reader".to_string())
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

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeCleaner {
        reply: Result<String, CleanError>,
        ready: bool,
    }

    impl FakeCleaner {
        fn new(reply: Result<String, CleanError>) -> Self {
            Self { reply, ready: true }
        }
    }

    impl Cleaner for FakeCleaner {
        fn name(&self) -> &str {
            "fake"
        }

        fn is_ready(&self) -> bool {
            self.ready
        }

        fn clean(&mut self, _rules_text: &str, _profile: &str) -> Result<String, CleanError> {
            self.reply.clone()
        }
    }

    fn span_of(text: &str, needle: &str) -> Range<usize> {
        let start = text.find(needle).expect("test needle present");
        start..start + needle.len()
    }

    fn manifest_file(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)
    }

    #[cfg(windows)]
    fn cmd_exe() -> Option<PathBuf> {
        let exe = std::env::var_os("COMSPEC")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        exe.is_file().then_some(exe)
    }

    // -- NoopCleaner --------------------------------------------------------

    #[test]
    fn noop_is_not_ready() {
        let mut cleaner = NoopCleaner;
        assert!(!cleaner.is_ready());
        assert_eq!(
            cleaner.clean("Send it.", "Prose"),
            Err(CleanError::NotConfigured)
        );
        assert_eq!(cleaner.name(), "none");
    }

    #[test]
    fn noop_apply_returns_rules_text_silently() {
        let rules = "Send it to Mary.";
        let cleaned = apply(&mut NoopCleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
    }

    // -- Acceptance ---------------------------------------------------------

    #[test]
    fn identical_candidate_is_accepted() {
        let rules = "Send it to Mary.";
        let mut cleaner = FakeCleaner::new(Ok(rules.to_string()));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
    }

    #[test]
    fn punctuation_and_case_changes_are_accepted() {
        let rules = "send it to mary";
        let mut cleaner = FakeCleaner::new(Ok("Send it to Mary.".to_string()));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, "Send it to Mary.");
        assert!(cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
    }

    #[test]
    fn filler_deletion_with_matching_retraction_is_accepted() {
        let rules = "hey um can you send it";
        let mut cleaner = FakeCleaner::new(Ok("Hey, can you send it.".to_string()));
        let cleaned = apply(&mut cleaner, rules, &[span_of(rules, "um")], "Chat");

        assert!(cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
        assert!(
            !cleaned.text.contains("um"),
            "filler survived: {:?}",
            cleaned.text
        );
        assert_eq!(cleaned.text, "Hey, can you send it.");
    }

    // -- Rejection ----------------------------------------------------------

    #[test]
    fn invented_word_is_rejected_with_a_plain_sentence() {
        let rules = "send it to Mary";
        let mut cleaner = FakeCleaner::new(Ok("send it to Mary today".to_string()));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(
            cleaned.rejected.as_deref(),
            Some("the rewrite added a word that wasn't said")
        );
    }

    #[test]
    fn rejected_reason_never_contains_the_invented_token() {
        let rules = "send it to Mary";
        let invented = "pineapple";
        let mut cleaner = FakeCleaner::new(Ok(format!("send it to Mary {invented}")));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        let rejected = cleaned.rejected.expect("rejection should be reported");
        assert!(
            !rejected.contains(invented),
            "user-facing reason leaked model output: {rejected:?}"
        );
        assert!(!rejected.contains("mary"));
    }

    #[test]
    fn reordered_candidate_is_rejected() {
        let rules = "send it to Mary";
        let mut cleaner = FakeCleaner::new(Ok("send Mary it to".to_string()));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(
            cleaned.rejected.as_deref(),
            Some("the rewrite changed the order of words")
        );
    }

    #[test]
    fn filler_deletion_without_retraction_is_rejected() {
        let rules = "hey um can you send it";
        let mut cleaner = FakeCleaner::new(Ok("hey can you send it".to_string()));
        let cleaned = apply(&mut cleaner, rules, &[], "Chat");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(
            cleaned.rejected.as_deref(),
            Some("the rewrite dropped a word that wasn't retracted")
        );
    }

    #[test]
    fn empty_candidate_is_a_rejection_with_a_reason() {
        let rules = "Send it to Mary.";
        let mut cleaner = FakeCleaner::new(Ok(String::new()));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(
            cleaned.rejected.as_deref(),
            Some("the rewrite came back empty")
        );
    }

    #[test]
    fn whitespace_candidate_is_a_rejection_with_a_reason() {
        let rules = "Send it to Mary.";
        let mut cleaner = FakeCleaner::new(Ok("  \n\t ".to_string()));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(
            cleaned.rejected.as_deref(),
            Some("the rewrite came back empty")
        );
    }

    #[test]
    fn error_reply_falls_back_silently() {
        let rules = "Send it to Mary.";
        let mut cleaner = FakeCleaner::new(Err(CleanError::Timeout));
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(cleaned.rejected, None, "a failed tier is not user-facing");
    }

    #[test]
    fn not_ready_cleaner_falls_back_silently() {
        let rules = "Send it to Mary.";
        let mut cleaner = FakeCleaner {
            reply: Ok("totally different text".to_string()),
            ready: false,
        };
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
    }

    #[test]
    fn apply_never_returns_empty_text_for_nonempty_rules() {
        let rules = "Send it to Mary.";
        let replies = [
            Ok(String::new()),
            Ok("   \n\t".to_string()),
            Err(CleanError::NotConfigured),
            Err(CleanError::Exit("boom".to_string())),
            Ok("entirely different words".to_string()),
        ];

        for reply in replies {
            let mut cleaner = FakeCleaner::new(reply);
            let cleaned = apply(&mut cleaner, rules, &[], "Prose");

            assert!(!cleaned.text.is_empty(), "empty text returned");
            assert_eq!(cleaned.text, rules);
            assert!(!cleaned.llm_used);
        }
    }

    #[test]
    fn default_prompt_is_short_and_strict() {
        assert!(
            DEFAULT_PROMPT.split_whitespace().count() < 120,
            "default prompt grew too long"
        );

        let lower = DEFAULT_PROMPT.to_lowercase();
        for required in ["must not add words", "only the cleaned", "retracted"] {
            assert!(
                lower.contains(required),
                "default prompt no longer says {required:?}"
            );
        }
    }

    // -- SidecarCleaner -----------------------------------------------------

    #[test]
    fn sidecar_is_not_ready_when_the_executable_is_missing() {
        let mut cleaner = SidecarCleaner::new(
            PathBuf::from("aethr-definitely-missing-cleaner.exe"),
            manifest_file("Cargo.toml"),
            vec!["-m".to_string(), "{model}".to_string()],
        );

        assert!(!cleaner.is_ready());
        assert_eq!(
            cleaner.clean("Send it.", "Prose"),
            Err(CleanError::NotConfigured)
        );
    }

    #[test]
    fn sidecar_is_not_ready_when_the_model_is_missing_and_apply_is_silent() {
        let rules = "Send it to Mary.";
        let mut cleaner = SidecarCleaner::new(
            std::env::current_exe().expect("test binary path"),
            PathBuf::from("aethr-definitely-missing-model.gguf"),
            Vec::new(),
        );

        assert!(!cleaner.is_ready());

        let cleaned = apply(&mut cleaner, rules, &[], "Prose");
        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
    }

    #[test]
    fn sidecar_expands_the_model_argument() {
        let model = PathBuf::from(r"C:\Aethr\models\qwen3-0.6b.gguf");
        let cleaner = SidecarCleaner::new(
            PathBuf::from(r"C:\Aethr\llama-cli.exe"),
            model,
            vec![
                "-m".to_string(),
                "{model}".to_string(),
                "-m".to_string(),
                "{model}".to_string(),
            ],
        );

        let expanded = cleaner.expand_args();

        assert_eq!(
            expanded,
            vec![
                "-m",
                r"C:\Aethr\models\qwen3-0.6b.gguf",
                "-m",
                r"C:\Aethr\models\qwen3-0.6b.gguf",
            ]
        );
        assert!(expanded.iter().all(|arg| !arg.contains("{model}")));
    }

    #[test]
    fn sidecar_payload_is_prompt_then_separator_then_transcript() {
        let cleaner = SidecarCleaner::new(
            PathBuf::from("cleaner.exe"),
            PathBuf::from("model.gguf"),
            Vec::new(),
        )
        .with_prompt("PROMPT");

        assert_eq!(
            cleaner.stdin_payload("Send it to Mary."),
            "PROMPT\n---\nSend it to Mary."
        );
    }

    #[test]
    fn sidecar_name_comes_from_the_executable() {
        let cleaner = SidecarCleaner::new(
            PathBuf::from("Aethr").join("llama-cli.exe"),
            PathBuf::from("model.gguf"),
            Vec::new(),
        );

        assert_eq!(cleaner.name(), "llama-cli");
    }

    /// `cmd.exe /C more` echoes stdin, so it is a real (if dumb) sidecar: it
    /// proves the stdin/stdout protocol without depending on PowerShell
    /// quoting or any installed model.
    #[cfg(windows)]
    #[test]
    fn windows_sidecar_returns_the_candidate_from_stdin() {
        let Some(exe) = cmd_exe() else {
            return;
        };
        let mut cleaner = SidecarCleaner::new(
            exe,
            manifest_file("Cargo.toml"),
            vec!["/C".to_string(), "more".to_string()],
        )
        .with_timeout(10);

        assert!(cleaner.is_ready(), "cmd.exe should be ready");

        let rules = "Send it to Mary.";
        let candidate = cleaner
            .clean(rules, "Prose")
            .expect("echo sidecar should succeed");

        assert!(
            candidate.contains(rules),
            "transcript did not reach stdin: {candidate:?}"
        );
        assert!(
            candidate.contains(DEFAULT_PROMPT),
            "default prompt did not reach stdin: {candidate:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_sidecar_receives_a_custom_prompt() {
        let Some(exe) = cmd_exe() else {
            return;
        };
        let mut cleaner = SidecarCleaner::new(
            exe,
            manifest_file("Cargo.toml"),
            vec!["/C".to_string(), "more".to_string()],
        )
        .with_timeout(10)
        .with_prompt("PROMPT-SENTINEL");

        assert!(cleaner.is_ready());

        let candidate = cleaner
            .clean("Send it.", "Prose")
            .expect("echo sidecar should succeed");

        assert_eq!(candidate, "PROMPT-SENTINEL\n---\nSend it.");
    }

    #[cfg(windows)]
    #[test]
    fn windows_sidecar_timeout_is_enforced_and_apply_falls_back() {
        let Some(exe) = cmd_exe() else {
            return;
        };
        let mut cleaner = SidecarCleaner::new(
            exe,
            manifest_file("Cargo.toml"),
            vec!["/C".to_string(), "ping -n 6 127.0.0.1 > nul".to_string()],
        )
        .with_timeout(1);

        assert!(cleaner.is_ready());

        let started = Instant::now();
        let result = cleaner.clean("Send it to Mary.", "Prose");
        let elapsed = started.elapsed();

        assert_eq!(result, Err(CleanError::Timeout));
        assert!(
            elapsed >= Duration::from_millis(900),
            "timeout fired early: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(2_500),
            "timeout was not enforced: {elapsed:?}"
        );

        let rules = "Send it to Mary.";
        let started = Instant::now();
        let cleaned = apply(&mut cleaner, rules, &[], "Prose");
        let elapsed = started.elapsed();

        assert_eq!(cleaned.text, rules);
        assert!(!cleaned.llm_used);
        assert_eq!(cleaned.rejected, None);
        assert!(
            elapsed < Duration::from_millis(3_000),
            "fallback was not prompt: {elapsed:?}"
        );
    }
}
