//! The dictation runtime: record → trim → recognise → clean → inject.
//!
//! This is the only place that composes the layers. Everything it calls is
//! testable on its own; this module is deliberately thin and boring.
//!
//! Tier 0 (rules) always runs. Tier 1 (the 0.2.0 LLM) will slot in after
//! `aethr_rules::clean` behind `aethr_diffguard::guard`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use aethr_asr::{Engine, MockAsr, SidecarAsr, Transcript};
use aethr_audio::{speech_bounds, Capture};
use aethr_core::profiles::{self, Profile, ProfileId};
use aethr_core::settings::Settings;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::Shared;

/* ------------------------------------------------------------------ */
/* Recognizer configuration                                            */
/* ------------------------------------------------------------------ */

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AsrConfig {
    /// `sapi` (Windows Speech Recognition via powershell), `mock`, or `sidecar`.
    pub kind: String,
    pub exe: String,
    pub model: String,
    pub args: Vec<String>,
}

impl Default for AsrConfig {
    fn default() -> Self {
        Self {
            kind: "sapi".into(),
            exe: "powershell.exe".into(),
            model: String::new(),
            args: vec![
                "-NoProfile".into(),
                "-ExecutionPolicy".into(),
                "Bypass".into(),
                "-File".into(),
                "{script}".into(),
                "-wav".into(),
                "{wav}".into(),
            ],
        }
    }
}

/// Windows ships a desktop speech recognizer. It is not as accurate as
/// Parakeet, but it is *already installed*, works with the network unplugged,
/// and needs no 600 MB download — which makes it the honest 0.1.0 default.
const SAPI_SCRIPT: &str = r#"param([string]$wav)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine
$parts = New-Object System.Collections.Generic.List[string]
try {
  $engine.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
  $engine.SetInputToWaveFile($wav)
  while ($true) {
    $result = $null
    # At end of file Recognize throws InvalidOperationException ("No audio
    # input is supplied") instead of returning $null, so the loop has to catch
    # that one exception and stop. Any other failure is a real error.
    try { $result = $engine.Recognize() }
    catch [System.InvalidOperationException] { break }
    if ($null -eq $result) { break }
    if ($result.Text) { $parts.Add($result.Text) }
  }
  [Console]::Out.Write(($parts -join ' ').Trim())
}
finally {
  $engine.Dispose()
}
"#;

fn script_path() -> PathBuf {
    let dir = crate::state::persist::data_dir();
    dir.join("sapi-transcribe.ps1")
}

fn ensure_sapi_script() -> Result<PathBuf, String> {
    let path = script_path();
    write_script_if_changed(&path, SAPI_SCRIPT).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Write `body` unless the file already holds exactly that text.
///
/// Rewriting on a content change (rather than only when the file is absent)
/// means an existing install picks up a fixed script instead of running the
/// stale one forever.
fn write_script_if_changed(path: &std::path::Path, body: &str) -> std::io::Result<()> {
    if let Ok(existing) = std::fs::read_to_string(path) {
        if existing == body {
            return Ok(());
        }
    }
    std::fs::write(path, body)
}

pub struct Recorder {
    inner: Arc<Mutex<Pipeline>>,
    /// Serializes lifecycle transitions through the terminal overlay event.
    /// `try_lock` makes a start during finalization reject immediately rather
    /// than unexpectedly starting after the previous take has completed.
    lifecycle: Mutex<()>,
}

impl Recorder {
    pub fn new(engine: Box<dyn Engine>, cleaner: Box<dyn aethr_clean::Cleaner>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Pipeline::new(engine, cleaner))),
            lifecycle: Mutex::new(()),
        }
    }

    pub fn shared(&self) -> Arc<Mutex<Pipeline>> {
        self.inner.clone()
    }

    /// Replace the recogniser without restarting the app.
    pub fn replace_engine(&self, engine: Box<dyn Engine>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.set_engine(engine);
        }
    }
}

/* ------------------------------------------------------------------ */
/* Pipeline                                                            */
/* ------------------------------------------------------------------ */

pub struct Pipeline {
    capture: Option<Capture>,
    engine: Box<dyn Engine>,
    cleaner: Box<dyn aethr_clean::Cleaner>,
    started_at: Option<Instant>,
    level_stop: Option<Arc<AtomicBool>>,
    level_thread: Option<std::thread::JoinHandle<()>>,
    profile: ProfileId,
    app: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub raw: String,
    pub final_text: String,
    pub fixes: Vec<aethr_rules::Fix>,
    pub latency_ms: u32,
    pub duration_ms: u32,
    pub engine: String,
    pub profile: ProfileId,
    pub app: String,
    pub words: u32,
    pub injected: bool,
}

impl Pipeline {
    pub fn new(engine: Box<dyn Engine>, cleaner: Box<dyn aethr_clean::Cleaner>) -> Self {
        Self {
            capture: None,
            engine,
            cleaner,
            started_at: None,
            level_stop: None,
            level_thread: None,
            profile: ProfileId::Generic,
            app: String::new(),
        }
    }

    pub fn engine_name(&self) -> &str {
        self.engine.name()
    }

    /// Swap the recogniser at runtime, e.g. after Whisper finishes installing.
    pub fn set_engine(&mut self, engine: Box<dyn Engine>) {
        self.engine = engine;
    }

    pub fn engine_ready(&self) -> bool {
        self.engine.is_ready()
    }

    /// Begin capturing. Safe to call twice; the second call is a no-op.
    pub fn begin(
        &mut self,
        profile: ProfileId,
        app: String,
        mic_id: &str,
        handle: &AppHandle,
    ) -> Result<(), String> {
        if self.started_at.is_some() {
            return Ok(());
        }
        // Re-resolve the chosen endpoint for every take. Windows can change
        // its default or invalidate a CPAL stream after a device reconnect.
        let capture = if mic_id.is_empty() {
            Capture::new()
        } else {
            Capture::with_device(mic_id)
        };
        self.capture = Some(capture.map_err(|e| e.to_string())?);
        self.capture
            .as_mut()
            .expect("capture initialised above")
            .start()
            .map_err(|e| e.to_string())?;
        self.started_at = Some(Instant::now());

        // Publish the microphone level while recording, so the bar moves with
        // the user's voice and stays flat in silence.
        self.stop_level();
        let level = self
            .capture
            .as_ref()
            .ok_or("no capture device")?
            .level_watch();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let app_handle = handle.clone();
        let thread = std::thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                let peak = f32::from_bits(level.swap(0, Ordering::SeqCst));
                let _ = app_handle.emit("aethr://level", peak);
                std::thread::sleep(Duration::from_millis(60));
            }
        });
        self.level_stop = Some(stop);
        self.level_thread = Some(thread);
        self.profile = profile;
        self.app = app;
        Ok(())
    }

    /// Stop capturing and produce cleaned text. Does **not** inject — the
    /// caller decides, because injection needs the password-field guard.
    pub fn finish(
        &mut self,
        settings: &Settings,
        terms: &[(String, Vec<String>)],
        snippets: &[(String, String)],
        profiles: &[Profile],
    ) -> Result<Outcome, String> {
        self.stop_level();
        let started = self.started_at.take().ok_or("not recording")?;
        let cap = self.capture.as_mut().ok_or("no capture device")?;
        // Keep capturing for a moment after key-up so the last syllable is not
        // clipped by the release or the device buffer (Hex's release tail).
        let rec = cap
            .stop_with_tail(Duration::from_millis(180))
            .map_err(|e| e.to_string())?;

        if rec.samples.len() < 3_200 {
            return Err("Too short — hold the key a little longer.".into());
        }

        // Trim only leading and trailing silence. Pauses inside the take stay
        // in the clip: the old trim stopped at the first 300 ms pause, which
        // turned "Hello. [pause] My name is Aryan Singh." into "Hello.".
        let samples = match speech_bounds(&rec.samples, 16_000) {
            Some((a, b)) if b > a => rec.samples[a..b].to_vec(),
            _ => {
                // The VAD can miss quiet speech. Only refuse when the clip is
                // essentially silent (~-48 dBFS peak): passing room tone to
                // Whisper makes it invent a sentence, but a quiet microphone
                // still gets its take recognised from the full clip.
                let peak = rec.samples.iter().fold(0f32, |m, x| m.max(x.abs()));
                if peak < 0.004 {
                    return Err("Nothing heard — is the microphone muted?".into());
                }
                rec.samples.clone()
            }
        };

        let t0 = Instant::now();
        let transcript: Transcript = self
            .engine
            .transcribe(&samples)
            .map_err(|e| e.to_string())?;
        let latency = t0.elapsed().as_millis() as u32;

        let text = transcript.text.trim().to_string();
        if text.is_empty() {
            return Err("Nothing heard. Try again, a little closer to the mic.".into());
        }

        // Use the user's saved profile, not the bundled defaults: every toggle
        // in Profiles and every per-app override has to reach this line or the
        // pane is decorative.
        let chosen = profiles
            .iter()
            .find(|p| p.id == self.profile)
            .cloned()
            .or_else(|| Profile::bundled_one(self.profile))
            .or_else(|| Profile::bundled_one(ProfileId::Generic))
            .ok_or("no profile configuration")?;
        let cfg = profiles::to_rule_config(&chosen);

        // Snippets expand before the rules engine sees the text, so a spoken
        // trigger becomes plain prose that the pipeline then formats normally.
        let expanded = expand_snippets(&text, snippets);
        let cleaned = aethr_rules::clean_with_dictionary(&expanded, &cfg, terms);

        // Tier 1 is optional and never trusted: a rejected candidate silently
        // falls back to the rules output.
        let profile_name = format!("{:?}", self.profile).to_lowercase();
        let tier1 = aethr_clean::apply(
            self.cleaner.as_mut(),
            &cleaned.text,
            &cleaned.retracted,
            &profile_name,
        );

        let duration_ms = started.elapsed().as_millis() as u32;
        let words = tier1.text.split_whitespace().count() as u32;

        let _ = settings;

        Ok(Outcome {
            raw: text,
            final_text: tier1.text,
            fixes: cleaned.fixes,
            latency_ms: latency,
            duration_ms,
            engine: transcript.engine,
            profile: self.profile,
            app: self.app.clone(),
            words,
            injected: false,
        })
    }

    /// Stop the level ticker, if one is running.
    fn stop_level(&mut self) {
        if let Some(stop) = self.level_stop.take() {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(handle) = self.level_thread.take() {
            let _ = handle.join();
        }
    }

    pub fn is_recording(&self) -> bool {
        self.started_at.is_some()
    }

    /// Throw away the current take without transcribing or injecting. Used when
    /// a tap turns out to be the first half of a double-tap.
    pub fn cancel(&mut self) {
        self.stop_level();
        if self.started_at.take().is_some() {
            if let Some(cap) = self.capture.as_mut() {
                let _ = cap.stop();
            }
        }
    }
}

/* ------------------------------------------------------------------ */
/* Snippets                                                            */
/* ------------------------------------------------------------------ */

/// Replace spoken triggers with their expansion, longest trigger first so a
/// short trigger can never eat a longer one that contains it.
///
/// Matching is case-insensitive and phrase-based. Non-ASCII text where
/// lowercasing changes length is passed through untouched rather than risking
/// a bad splice.
pub fn expand_snippets(text: &str, snippets: &[(String, String)]) -> String {
    let mut ordered: Vec<&(String, String)> = snippets
        .iter()
        .filter(|(trigger, expansion)| !trigger.trim().is_empty() && !expansion.is_empty())
        .collect();
    ordered.sort_by_key(|(trigger, _)| std::cmp::Reverse(trigger.chars().count()));

    let mut out = text.to_string();
    for (trigger, expansion) in ordered {
        out = replace_ci(&out, trigger.trim(), expansion);
    }
    out
}

fn replace_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_hay = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();

    // Lowercasing can change byte length (e.g. Turkish İ); refuse rather than
    // splice at the wrong offset.
    if lower_hay.len() != haystack.len() || lower_needle.len() != needle.len() {
        return haystack.to_string();
    }

    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    while let Some(found) = lower_hay[cursor..].find(&lower_needle) {
        let start = cursor + found;
        out.push_str(&haystack[cursor..start]);
        out.push_str(replacement);
        cursor = start + needle.len();
    }
    out.push_str(&haystack[cursor..]);
    out
}

/* ------------------------------------------------------------------ */
/* Engine selection                                                    */
/* ------------------------------------------------------------------ */

/// Build the recogniser from saved settings plus the live vocabulary.
pub fn build_engine_for(app: &tauri::AppHandle) -> Box<dyn Engine> {
    use tauri::Manager;
    // Keep the fallback script current even when Whisper is installed: a later
    // broken-Whisper launch must not pick up the old EOF-throwing version.
    let _ = ensure_sapi_script();
    let cfg: AsrConfig = crate::state::persist::load("asr.json").unwrap_or_default();
    let terms: Vec<String> = app
        .try_state::<Shared>()
        .and_then(|state| {
            state
                .lock()
                .ok()
                .map(|s| s.terms.iter().map(|t| t.term.clone()).collect())
        })
        .unwrap_or_default();
    build_engine(&cfg, &terms)
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CleanerConfig {
    pub kind: String,
    pub exe: String,
    pub model: String,
    pub args: Vec<String>,
}

impl Default for CleanerConfig {
    fn default() -> Self {
        Self {
            kind: "none".into(),
            exe: String::new(),
            model: String::new(),
            args: Vec::new(),
        }
    }
}

/// Tier 1 is off unless the user points it at a binary. There is no bundled
/// model in 0.1.0, and a missing cleaner is not an error to surface.
pub fn build_cleaner() -> Box<dyn aethr_clean::Cleaner> {
    let cfg: CleanerConfig = crate::state::persist::load("clean.json").unwrap_or_default();
    if cfg.kind == "sidecar" && !cfg.exe.is_empty() {
        Box::new(
            aethr_clean::SidecarCleaner::new(
                PathBuf::from(&cfg.exe),
                PathBuf::from(&cfg.model),
                cfg.args,
            )
            .with_timeout(8),
        )
    } else {
        Box::new(aethr_clean::NoopCleaner)
    }
}

fn powershell_path() -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    PathBuf::from(root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe")
}

/// True when a whisper.cpp binary and at least one ggml model are present.
pub fn whisper_installed() -> bool {
    whisper_available().is_some()
}

fn whisper_available() -> Option<(PathBuf, PathBuf)> {
    let dir = crate::state::persist::data_dir().join("models");

    // whisper.cpp's Windows build ships `whisper-cli.exe`; older zips ship
    // `main.exe`. Accept both.
    let exe = ["whisper-cli.exe", "main.exe"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())?;

    // Any ggml model in the folder, preferring the most accurate one present.
    // tiny.en is fast but rough; base.en and small.en are dramatically better
    // and still real-time on a modern CPU.
    let mut models: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            name.starts_with("ggml-") && name.ends_with(".bin")
        })
        .collect();

    fn rank(path: &PathBuf) -> u8 {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name.contains("large") {
            0
        } else if name.contains("medium") {
            1
        } else if name.contains("base") {
            // Base is the default: on a real dictation clip it is roughly 3x
            // faster than small and, on names, at least as accurate. Users who
            // want small can delete base and it will be picked up instead.
            2
        } else if name.contains("small") {
            3
        } else if name.contains("tiny") {
            4
        } else {
            5
        }
    }

    models.sort_by_key(rank);
    Some((exe, models.into_iter().next()?))
}

/// Seed term that must always survive the prompt: Whisper mangles the product
/// name when it is not in the decoder's context.
const PRODUCT_NAME: &str = "Aethr Flow";
/// How many user vocabulary terms the prompt carries, before the product name.
const MAX_PROMPT_TERMS: usize = 40;

/// Build the whisper.cpp `--prompt` value: the product name plus the user's
/// vocabulary, deduped case-insensitively.
///
/// `Vocabulary: Aethr Flow, term1, term2.` — whisper.cpp treats the prompt as
/// ordinary leading text, so a plain list works better than instructions.
fn vocabulary_prompt(terms: &[String]) -> String {
    let mut seen = std::collections::HashSet::new();
    seen.insert(PRODUCT_NAME.to_lowercase());
    let mut list: Vec<&str> = vec![PRODUCT_NAME];

    for term in terms {
        if list.len() > MAX_PROMPT_TERMS {
            break;
        }
        let term = term.trim();
        if term.is_empty() || !seen.insert(term.to_lowercase()) {
            continue;
        }
        list.push(term);
    }

    format!("Vocabulary: {}.", list.join(", "))
}

/// Build the recognizer using the current vocabulary as a Whisper prompt.
///
/// Names are where dictation fails first, and a prompt is the cheapest fix
/// available: it biases the decoder toward "Aryan Singh" instead of "Adrian
/// Sting" without any extra cost at inference time.
pub fn build_engine(cfg: &AsrConfig, terms: &[String]) -> Box<dyn Engine> {
    // A user-supplied whisper.cpp binary beats the built-in recogniser on
    // accuracy. Drop `whisper-cli.exe` next to the downloaded model and it is
    // picked up automatically — no setting to find.
    if cfg.kind != "mock" {
        if let Some((exe, model)) = whisper_available() {
            let mut args: Vec<String> = vec![
                "-m".into(),
                "{model}".into(),
                "-f".into(),
                "{wav}".into(),
                "-nt".into(),
                "-otxt".into(),
                "-of".into(),
                "{out}".into(),
                // Never auto-detect on a short clip.
                "-l".into(),
                "en".into(),
            ];

            // Always seed the prompt with the product name, then whatever the
            // user added, so the app name stops coming back as "Aether Flow".
            args.push("--prompt".into());
            args.push(vocabulary_prompt(terms));

            return Box::new(SidecarAsr::new(exe, model, args));
        }
    }

    match cfg.kind.as_str() {
        "sidecar" if !cfg.exe.is_empty() && !cfg.model.is_empty() => {
            let args = cfg
                .args
                .iter()
                .map(|a| a.replace("{model}", &cfg.model))
                .map(|a| if a == "{script}" { script_path().to_string_lossy().to_string() } else { a })
                .collect::<Vec<_>>();
            Box::new(SidecarAsr::new(
                PathBuf::from(&cfg.exe),
                PathBuf::from(&cfg.model),
                args,
            ))
        }
        "sapi" => {
            let Ok(script) = ensure_sapi_script() else {
                return Box::new(MockAsr::new());
            };
            let args = cfg
                .args
                .iter()
                .map(|a| {
                    a.replace("{script}", &script.to_string_lossy())
                        .replace("{model}", &cfg.model)
                })
                .collect::<Vec<_>>();
            Box::new(SidecarAsr::new(
                powershell_path(),
                PathBuf::from(&script),
                args,
            ))
        }
        _ => Box::new(MockAsr::new()),
    }
}

/* ------------------------------------------------------------------ */
/* Event plumbing                                                      */
/* ------------------------------------------------------------------ */

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayEvent<'a> {
    phase: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<ProfileId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixes: Option<&'a [aethr_rules::Fix]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latency_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    elevated: Option<bool>,
}

fn overlay(app: &AppHandle, ev: OverlayEvent<'_>) {
    crate::resize_overlay(app, ev.phase);
    let _ = app.emit("aethr://dictation", ev);
}

fn show_bar(app: &AppHandle, phase: &str) {
    crate::maybe_reveal_overlay(app, phase);
}

/* ------------------------------------------------------------------ */
/* Commands used by the hotkey loop and by the UI                      */
/* ------------------------------------------------------------------ */

pub fn start(app: &AppHandle) -> bool {
    let rec = app.state::<Recorder>();
    let Ok(_lifecycle) = rec.lifecycle.try_lock() else {
        return false;
    };
    let recorder = rec.shared();

    // An already active take belongs to its original caller. Reject a duplicate
    // start so a PTT tap cannot later cancel a toggle/UI recording.
    if recorder
        .lock()
        .map(|guard| guard.is_recording())
        .unwrap_or(false)
    {
        return false;
    }

    let ctx = crate::platform::context::foreground_exe();
    // Detection is a guess; the user's per-app override is the truth, and a
    // profile the user switched off must not be selected automatically.
    let (profile, sound) = {
        let state = app.state::<Shared>();
        let guard = state.lock();
        match guard.as_ref() {
            Ok(s) => {
                let id = ctx
                    .as_deref()
                    .map(|p| profiles::resolve(p, &s.app_overrides))
                    .unwrap_or(ProfileId::Generic);
                let enabled = s
                    .profiles
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.enabled)
                    .unwrap_or(true);
                (
                    if enabled { id } else { ProfileId::Generic },
                    s.settings.sound,
                )
            }
            Err(_) => (ProfileId::Generic, false),
        }
    };
    let app_name = ctx
        .as_deref()
        .map(|p| {
            PathBuf::from(p)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string())
        })
        .unwrap_or_else(|| "Unknown".into());

    if crate::platform::context::foreground_is_elevated() {
        show_bar(app, "error");
        overlay(
            app,
            OverlayEvent {
                phase: "error",
                profile: Some(profile),
                app: Some(&app_name),
                text: None,
                fixes: None,
                latency_ms: None,
                message: Some("This window is elevated — Windows blocks input here."),
                elevated: Some(true),
            },
        );
        return false;
    }

    let mut guard = match recorder.lock() {
        Ok(g) => g,
        Err(_) => return false,
    };

    let mic_id = app
        .state::<Shared>()
        .lock()
        .map(|s| s.settings.mic_id.clone())
        .unwrap_or_default();

    if let Err(err) = guard.begin(profile, app_name.clone(), &mic_id, app) {
        show_bar(app, "error");
        overlay(
            app,
            OverlayEvent {
                phase: "error",
                profile: Some(profile),
                app: Some(&app_name),
                text: None,
                fixes: None,
                latency_ms: None,
                message: Some(&err),
                elevated: None,
            },
        );
        return false;
    }

    show_bar(app, "recording");
    if sound {
        crate::platform::feedback::cue(true);
    }
    overlay(
        app,
        OverlayEvent {
            phase: "recording",
            profile: Some(profile),
            app: Some(&app_name),
            text: None,
            fixes: None,
            latency_ms: None,
            message: None,
            elevated: None,
        },
    );
    true
}

pub fn stop(app: &AppHandle) -> bool {

    let rec = app.state::<Recorder>();
    let Ok(_lifecycle) = rec.lifecycle.try_lock() else {
        return false;
    };
    let shared = rec.shared();

    // Push-to-talk can deliver a key-up without a matching key-down (the
    // window was elevated, or the app started mid-hold). Stay silent rather
    // than replacing a useful message with "not recording".
    {
        let guard = shared.lock();
        let recording = guard.map(|g| g.is_recording()).unwrap_or(false);
        if !recording {
            return false;
        }
    }

    let (settings, terms, snippets, profiles) = match app.state::<Shared>().lock() {
        Ok(s) => (
            s.settings.clone(),
            s.terms
                .iter()
                .map(|t| (t.term.clone(), t.sounds_like.clone()))
                .collect::<Vec<_>>(),
            s.snippets
                .iter()
                .map(|x| (x.trigger.clone(), x.expansion.clone()))
                .collect::<Vec<_>>(),
            s.profiles.clone(),
        ),
        Err(_) => (Settings::default(), Vec::new(), Vec::new(), Vec::new()),
    };

    overlay(
        app,
        OverlayEvent {
            phase: "transcribing",
            profile: None,
            app: None,
            text: None,
            fixes: None,
            latency_ms: None,
            message: None,
            elevated: None,
        },
    );

    let result = std::thread::spawn({
        let recorder = shared.clone();
        let settings = settings.clone();
        let terms = terms.clone();
        let snippets = snippets.clone();
        let profiles = profiles.clone();
        move || {
            let mut guard = recorder.lock().map_err(|_| "recorder poisoned".to_string())?;
            guard.finish(&settings, &terms, &snippets, &profiles)
        }
    })
    .join()
    .unwrap_or_else(|_| Err("transcription thread failed".into()));


    match result {
        Ok(mut outcome) => {
            // Password fields: never inject, never store (PLAN §5 guardrail).
            if crate::platform::inject::is_password_field() {
                overlay(
                    app,
                    OverlayEvent {
                        phase: "error",
                        profile: Some(outcome.profile),
                        app: Some(&outcome.app),
                        text: None,
                        fixes: None,
                        latency_ms: None,
                        message: Some("That's a password field — Aethr won't type here."),
                        elevated: None,
                    },
                );
                return true;
            }

            overlay(
                app,
                OverlayEvent {
                    phase: "cleaning",
                    profile: Some(outcome.profile),
                    app: Some(&outcome.app),
                    text: None,
                    fixes: None,
                    latency_ms: None,
                    message: None,
                    elevated: None,
                },
            );

            let mode = match settings.injection {
                aethr_core::settings::InjectionMode::Paste => "paste",
                _ => "type",
            };
            let injection_error =
                match crate::platform::inject::inject(&outcome.final_text, mode) {
                    Ok(()) => {
                        outcome.injected = true;
                        if settings.sound {
                            crate::platform::feedback::cue(false);
                        }
                        None
                    }
                    Err(err) => Some(err),
                };

            // Persist before deciding how to report an injection failure. A
            // finished transcript must survive a window that refuses input.
            if let Ok(mut state) = app.state::<Shared>().lock() {
                let dictation = aethr_core::history::Dictation {
                    id: format!("d-{}", now_id()),                    at: now_ms(),
                    raw: outcome.raw.clone(),
                    final_text: outcome.final_text.clone(),
                    app: outcome.app.clone(),
                    profile: outcome.profile,
                    duration_ms: outcome.duration_ms,
                    latency_ms: outcome.latency_ms,
                    fixes: outcome.fixes.clone(),
                    engine: Some(outcome.engine.clone()),
                    pinned: false,
                };
                state.dictations.insert(0, dictation);
                if state.dictations.len() > 500 {
                    // Keep the newest 500, but never drop a pinned take.
                    let mut seen = 0usize;
                    state.dictations.retain(|d| {
                        seen += 1;
                        d.pinned || seen <= 500
                    });
                }
                state.remember_app(&outcome.app, now_ms());
                state.save_history();
                state.save_apps();
            }

            if let Some(err) = injection_error {
                // Never lose the text: put it on the clipboard as well, and the
                // history row above is already on disk.
                let copied = crate::platform::inject::copy_text(&outcome.final_text).is_ok();
                let message = if copied {
                    format!("{err} The text is on your clipboard and in History.")
                } else {
                    format!("{err} The text is saved in History.")
                };
                overlay(
                    app,
                    OverlayEvent {
                        phase: "error",
                        profile: Some(outcome.profile),
                        app: Some(&outcome.app),
                        text: None,
                        fixes: None,
                        latency_ms: None,
                        message: Some(&message),
                        elevated: None,
                    },
                );
                return true;
            }

            // The bar draws the scribble from the raw words, so send those just
            // before the final text (events arrive in order).
            let _ = app.emit("aethr://dictation-raw", outcome.raw.clone());

            overlay(
                app,
                OverlayEvent {
                    phase: "done",
                    profile: Some(outcome.profile),
                    app: Some(&outcome.app),
                    text: Some(&outcome.final_text),
                    fixes: Some(&outcome.fixes),
                    latency_ms: Some(outcome.latency_ms),
                    message: None,
                    elevated: None,
                },
            );
        }
        Err(err) => overlay(
            app,
            OverlayEvent {
                phase: "error",
                profile: None,
                app: None,
                text: None,
                fixes: None,
                latency_ms: None,
                message: Some(&err),
                elevated: None,
            },
        ),
    }
    true
}

pub fn cancel(app: &AppHandle) -> bool {
    let rec = app.state::<Recorder>();
    let Ok(_lifecycle) = rec.lifecycle.try_lock() else {
        return false;
    };
    let shared = rec.shared();
    let was_recording = if let Ok(mut guard) = shared.lock() {
        let active = guard.is_recording();
        guard.cancel();
        active
    } else {
        return false;
    };
    if !was_recording {
        return false;
    }
    overlay(
        app,
        OverlayEvent {
            phase: "idle",
            profile: None,
            app: None,
            text: None,
            fixes: None,
            latency_ms: None,
            message: None,
            elevated: None,
        },
    );
    true
}

pub fn toggle(app: &AppHandle) {
    let rec = app.state::<Recorder>();
    let shared = rec.shared();
    // Release the recorder lock before calling start/stop: both acquire it
    // themselves, so keeping this guard alive deadlocks every toggle press.
    let recording = shared
        .lock()
        .map(|guard| guard.is_recording())
        .unwrap_or(false);
    if recording {
        stop(app);
    } else {
        start(app);
    }
}

/// One re-paste at a time: typing into the focused app while another paste is
/// halfway through would interleave the two transcripts.
static PASTING: AtomicBool = AtomicBool::new(false);
/// Holding the global shortcut can make Windows repeat WM_HOTKEY; only the
/// first press in this window should do anything.
static LAST_SHORTCUT_PASTE: Mutex<Option<Instant>> = Mutex::new(None);

struct PasteInFlight;
impl Drop for PasteInFlight {
    fn drop(&mut self) {
        PASTING.store(false, Ordering::SeqCst);
    }
}

/// Insert an existing dictation at the cursor again, without recording a new
/// history row. `id = None` means the newest take (Ctrl+Alt+V).
///
/// Same guardrails as a fresh take: never an elevated window, never a password
/// field, and if typing fails the text is put on the clipboard instead.
pub fn paste_dictation(app: &AppHandle, id: Option<&str>) -> Result<(), String> {
    if PASTING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(());
    }
    let _in_flight = PasteInFlight;

    // Never type over a take that is still being recorded; the shortcut was
    // almost certainly meant for the text on screen, not mid-dictation.
    if app
        .state::<Recorder>()
        .shared()
        .lock()
        .map(|guard| guard.is_recording())
        .unwrap_or(false)
    {
        return Ok(());
    }

    let report_error = |message: String, profile: ProfileId, app_name: &str| -> Result<(), String> {
        show_bar(app, "error");
        overlay(
            app,
            OverlayEvent {
                phase: "error",
                profile: Some(profile),
                app: Some(app_name),
                text: None,
                fixes: None,
                latency_ms: None,
                message: Some(&message),
                elevated: None,
            },
        );
        Err(message)
    };

    let (text, profile, app_name) = {
        let state = app.state::<Shared>();
        let guard = state.lock().map_err(|_| "state unavailable".to_string())?;
        let row = match id {
            Some(id) => guard.dictations.iter().find(|d| d.id == id),
            // Skip empty takes so a burst of silence never hides the last
            // usable dictation behind an error.
            None => guard
                .dictations
                .iter()
                .filter(|d| !d.final_text.trim().is_empty())
                .max_by_key(|d| d.at),
        };
        match row {
            Some(d) if !d.final_text.trim().is_empty() => (
                d.final_text.clone(),
                d.profile,
                d.app.clone(),
            ),
            Some(_) => {
                return report_error(
                    "That dictation is empty — nothing to paste.".to_string(),
                    ProfileId::Generic,
                    "Aethr Flow",
                );
            }
            None if id.is_some() => {
                return report_error(
                    "That dictation is no longer in History.".to_string(),
                    ProfileId::Generic,
                    "Aethr Flow",
                );
            }
            None => {
                return report_error(
                    "Nothing to paste yet — dictate something first.".to_string(),
                    ProfileId::Generic,
                    "Aethr Flow",
                );
            }
        }
    };

    if crate::platform::context::foreground_is_elevated() {
        return report_error(
            "This window is elevated — Windows blocks input here.".into(),
            profile,
            &app_name,
        );
    }
    if crate::platform::inject::is_password_field() {
        return report_error(
            "That's a password field — Aethr won't type here.".into(),
            profile,
            &app_name,
        );
    }

    let settings = app
        .state::<Shared>()
        .lock()
        .map(|s| s.settings.clone())
        .unwrap_or_default();
    let mode = match settings.injection {
        aethr_core::settings::InjectionMode::Paste => "paste",
        _ => "type",
    };

    match crate::platform::inject::inject(&text, mode) {
        Ok(()) => {
            if settings.sound {
                crate::platform::feedback::cue(false);
            }
            Ok(())
        }
        Err(err) => {
            let copied = crate::platform::inject::copy_text(&text).is_ok();
            let message = if copied {
                format!("{err} The text is on your clipboard.")
            } else {
                err
            };
            report_error(message, profile, &app_name)
        }
    }
}

/// Ctrl+Alt+V (and the tray item): paste the newest dictation again.
pub fn paste_last(app: &AppHandle) -> Result<(), String> {
    if let Ok(mut last) = LAST_SHORTCUT_PASTE.lock() {
        let now = Instant::now();
        if last
            .map(|at| now.duration_since(at) < Duration::from_millis(350))
            .unwrap_or(false)
        {
            return Ok(());
        }
        *last = Some(now);
    }
    paste_dictation(app, None)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_id() -> String {
    // Full epoch milliseconds plus a process-local counter. The old
    // `% 100_000_000` repeated every 27.8 hours, so deleting one entry could
    // delete yesterday's row with the same id.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{seq}", now_ms())
}

#[cfg(test)]
mod tests {
    use super::{now_id, vocabulary_prompt, write_script_if_changed};

    #[test]
    fn prompt_always_carries_the_product_name() {
        assert_eq!(vocabulary_prompt(&[]), "Vocabulary: Aethr Flow.");
        assert_eq!(
            vocabulary_prompt(&["".into(), "   ".into()]),
            "Vocabulary: Aethr Flow."
        );
    }

    #[test]
    fn prompt_adds_user_terms_deduped_case_insensitively() {
        let terms = vec![
            "Kubernetes".to_string(),
            "kubernetes".to_string(),
            "gRPC".to_string(),
            "Aethr Flow".to_string(),
            "aer flow".to_string(),
        ];
        assert_eq!(
            vocabulary_prompt(&terms),
            "Vocabulary: Aethr Flow, Kubernetes, gRPC, aer flow."
        );
    }

    #[test]
    fn prompt_caps_user_terms_at_forty() {
        let terms: Vec<String> = (0..60).map(|i| format!("term{i}")).collect();
        let prompt = vocabulary_prompt(&terms);
        let listed: Vec<&str> = prompt
            .trim_start_matches("Vocabulary: ")
            .trim_end_matches('.')
            .split(", ")
            .collect();
        assert_eq!(listed.len(), 41, "product name + 40 user terms");
        assert_eq!(listed[0], "Aethr Flow");
        assert_eq!(listed[1], "term0");
        assert_eq!(listed[40], "term39");
        assert!(!prompt.contains("term40"));
    }

    #[test]
    fn a_stale_sapi_script_is_replaced() {
        let dir = std::env::temp_dir().join(format!("aethr-sapi-script-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sapi-transcribe.ps1");

        std::fs::write(&path, "the old loop that throws at EOF").expect("seed stale script");
        write_script_if_changed(&path, "the fixed script").expect("rewrite");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "the fixed script"
        );

        // Writing identical content is a no-op and keeps the file readable.
        write_script_if_changed(&path, "the fixed script").expect("rewrite same");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "the fixed script"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ids_are_unique_even_inside_one_millisecond() {
        let first = now_id();
        let second = now_id();
        assert_ne!(first, second, "two takes in the same ms must not collide");
    }
}
