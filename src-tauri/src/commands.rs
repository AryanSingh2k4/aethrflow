//! Tauri commands — the only bridge between the UI and the machine.

use std::sync::MutexGuard;

use aethr_core::profiles::{Profile, ProfileId};
use aethr_core::settings::Settings;
use serde_json::Value;
use tauri::{Emitter, Manager, State};

use crate::state::{persist, AppState, MicDevice, Shared, Snippet, Term};

fn lock<'a>(state: &'a State<'_, Shared>) -> Result<MutexGuard<'a, AppState>, String> {
    state.lock().map_err(|_| "state poisoned".to_string())
}

/// Deep-merge `patch` into `base` so the UI can send partial objects.
fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                merge(b.entry(k).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p,
    }
}

/* ------------------------------------------------------------------ */
/* Settings                                                            */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn get_settings(state: State<'_, Shared>) -> Result<Settings, String> {
    Ok(lock(&state)?.settings.clone())
}

#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    patch: Value,
) -> Result<Settings, String> {
    // Build the candidate first, then validate it, then persist. Nothing
    // invalid ever reaches disk or the hotkey layer.
    let (next, launch_changed) = {
        let mut s = lock(&state)?;
        let mut value = serde_json::to_value(&s.settings).map_err(|e| e.to_string())?;
        merge(&mut value, patch);
        let mut next = serde_json::from_value::<Settings>(value).map_err(|e| e.to_string())?;
        // Caps Lock push-to-talk is the only trigger this build runs. Keep the
        // persisted document honest even if an older caller sends other values.
        next.mode = aethr_core::settings::TriggerMode::PushToTalk;
        next.ptt_key = "CapsLock".into();
        next.validate().map_err(|e| e.to_string())?;
        let launch_changed = s.settings.launch_at_login != next.launch_at_login;
        let retention_changed = s.settings.retention_days.days() != next.retention_days.days();
        persist::replace("settings.json", &mut s.settings, next.clone())?;
        if retention_changed {
            s.prune_history()?;
        }
        (next, launch_changed)
    };

    // Outside the lock: the registry write must never block the UI.
    if launch_changed {
        if let Err(message) = crate::platform::startup::set_enabled(next.launch_at_login) {
            let _ = app.emit("aethr://hotkey-error", message);
        }
    }

    // Applied outside the lock: rebinding waits for the hotkey thread to confirm.
    crate::apply_hotkeys(&app);
    // Every window that shows a key hint needs to re-read it.
    let _ = app.emit("aethr://settings-changed", ());

    Ok(next)
}

/* ------------------------------------------------------------------ */
/* Profiles                                                            */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn get_profiles(state: State<'_, Shared>) -> Result<Vec<Profile>, String> {
    Ok(lock(&state)?.profiles.clone())
}

#[tauri::command]
pub fn update_profile(
    state: State<'_, Shared>,
    id: String,
    patch: Value,
) -> Result<Vec<Profile>, String> {
    let pid: ProfileId = serde_json::from_value(Value::String(id)).map_err(|e| e.to_string())?;
    let mut s = lock(&state)?;
    let mut profiles = s.profiles.clone();
    if let Some(p) = profiles.iter_mut().find(|p| p.id == pid) {
        let mut value = serde_json::to_value(&*p).map_err(|e| e.to_string())?;
        merge(&mut value, patch);
        *p = serde_json::from_value(value).map_err(|e| e.to_string())?;
    }
    persist::replace("profiles.json", &mut s.profiles, profiles)?;
    Ok(s.profiles.clone())
}

/* ------------------------------------------------------------------ */
/* History                                                             */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn list_dictations(
    state: State<'_, Shared>,
) -> Result<Vec<aethr_core::history::Dictation>, String> {
    let mut s = lock(&state)?;
    s.prune_history()?;
    Ok(s.dictations.clone())
}

#[tauri::command]
pub fn delete_dictation(state: State<'_, Shared>, id: String) -> Result<(), String> {
    lock(&state)?.edit_history(|rows| rows.retain(|d| d.id != id))
}

#[tauri::command]
pub fn pin_dictation(state: State<'_, Shared>, id: String, pinned: bool) -> Result<(), String> {
    lock(&state)?.edit_history(|rows| {
        if let Some(d) = rows.iter_mut().find(|d| d.id == id) {
            d.pinned = pinned;
        }
    })
}

#[tauri::command]
pub fn clear_history(state: State<'_, Shared>) -> Result<(), String> {
    persist::replace("history.json", &mut lock(&state)?.dictations, Vec::new())
}

/// The Privacy pane's "Delete everything": history, vocabulary, snippets,
/// per-app overrides, profile edits and settings. Downloaded models are left
/// alone — they are expensive to fetch and contain nothing personal.
#[tauri::command]
pub fn delete_everything(app: tauri::AppHandle, state: State<'_, Shared>) -> Result<(), String> {
    // Keep an in-flight take from restoring history just after it was cleared.
    let recorder = app.state::<crate::pipeline::Recorder>();
    let _idle = recorder.idle_for_reset()?;
    {
        let mut s = lock(&state)?;
        persist::replace("history.json", &mut s.dictations, Vec::new())?;
        persist::replace("terms.json", &mut s.terms, Vec::new())?;
        persist::replace("snippets.json", &mut s.snippets, Vec::new())?;
        persist::replace(
            "profiles.json",
            &mut s.profiles,
            aethr_core::profiles::bundled(),
        )?;
        s.replace_apps(Default::default(), Default::default())?;
        // Preserve the user's choice about starting at login. A reset should
        // never opt someone into automatic startup.
        let settings = Settings {
            launch_at_login: s.settings.launch_at_login,
            ..Settings::default()
        };
        persist::replace("settings.json", &mut s.settings, settings)?;
    }

    let data_dir = persist::data_dir();
    for name in [
        "overlay-hidden",
        "asr.json",
        "clean.json",
        "startup-error.txt",
    ] {
        match std::fs::remove_file(data_dir.join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Could not remove {name}: {e}")),
        }
    }
    recorder.reset_engines(&app)?;
    app.state::<crate::OverlayVisibility>()
        .0
        .store(true, std::sync::atomic::Ordering::SeqCst);

    // The trigger may have changed with the settings reset.
    crate::apply_hotkeys(&app);
    let _ = app.emit("aethr://settings-changed", ());
    // A reset install must not be stuck with an invisible bar.
    crate::reveal_overlay(&app, "idle");
    let _ = app.emit("aethr://overlay-shown", ());
    Ok(())
}

#[tauri::command]
pub fn export_history(state: State<'_, Shared>) -> Result<String, String> {
    let mut s = lock(&state)?;
    s.prune_history()?;
    serde_json::to_string_pretty(&s.dictations).map_err(|e| e.to_string())
}

/* ------------------------------------------------------------------ */
/* Vocabulary                                                          */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn list_terms(state: State<'_, Shared>) -> Result<Vec<Term>, String> {
    Ok(lock(&state)?.terms.clone())
}

#[tauri::command]
pub fn add_term(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    term: String,
    sounds_like: Option<Vec<String>>,
) -> Result<Vec<Term>, String> {
    let terms = {
        let mut s = lock(&state)?;
        let term = term.trim().to_string();
        if term.is_empty() {
            return Ok(s.terms.clone());
        }
        let next = Term {
            id: format!("t-{}", now_id()),
            term,
            sounds_like: sounds_like.unwrap_or_default(),
            uses: 0,
            learned: false,
        };
        let mut terms = s.terms.clone();
        terms.insert(0, next);
        persist::replace("terms.json", &mut s.terms, terms)?;
        s.terms.clone()
    };
    // The recogniser carries the vocabulary as a prompt; rebuild it.
    reload_engine(&app);
    Ok(terms)
}

#[tauri::command]
pub fn remove_term(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    id: String,
) -> Result<Vec<Term>, String> {
    let terms = {
        let mut s = lock(&state)?;
        let mut terms = s.terms.clone();
        terms.retain(|t| t.id != id);
        persist::replace("terms.json", &mut s.terms, terms)?;
        s.terms.clone()
    };
    reload_engine(&app);
    Ok(terms)
}

/* ------------------------------------------------------------------ */
/* Snippets                                                            */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn list_snippets(state: State<'_, Shared>) -> Result<Vec<Snippet>, String> {
    Ok(lock(&state)?.snippets.clone())
}

#[tauri::command]
pub fn add_snippet(
    state: State<'_, Shared>,
    trigger: String,
    expansion: String,
) -> Result<Vec<Snippet>, String> {
    let mut s = lock(&state)?;
    let trigger = trigger.trim().to_string();
    if trigger.is_empty() || expansion.trim().is_empty() {
        return Ok(s.snippets.clone());
    }
    let mut snippets = s.snippets.clone();
    snippets.insert(
        0,
        Snippet {
            id: format!("s-{}", now_id()),
            trigger,
            expansion,
            uses: 0,
        },
    );
    persist::replace("snippets.json", &mut s.snippets, snippets)?;
    Ok(s.snippets.clone())
}

#[tauri::command]
pub fn remove_snippet(state: State<'_, Shared>, id: String) -> Result<Vec<Snippet>, String> {
    let mut s = lock(&state)?;
    let mut snippets = s.snippets.clone();
    snippets.retain(|x| x.id != id);
    persist::replace("snippets.json", &mut s.snippets, snippets)?;
    Ok(s.snippets.clone())
}

/* ------------------------------------------------------------------ */
/* Stats & devices                                                     */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn get_stats(state: State<'_, Shared>) -> Result<crate::state::Stats, String> {
    let mut s = lock(&state)?;
    s.prune_history()?;
    Ok(crate::state::compute_stats(&s.dictations, now_ms()))
}

/// Record ~1.2 s and report the level. This is the honest answer to
/// "is the microphone actually working?" — the app otherwise only discovers it
/// when a dictation comes back empty.
#[tauri::command]
pub async fn test_mic(app: tauri::AppHandle, mic_id: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let mut capture = match mic_id.as_deref() {
            Some(id) if !id.is_empty() => aethr_audio::Capture::with_device(id),
            _ => aethr_audio::Capture::new(),
        }
        .map_err(|e| e.to_string())?;

        capture.start().map_err(|e| e.to_string())?;

        // Publish a live level while the sample runs, so the meter moves with
        // the user's voice instead of sitting at zero until the end.
        let level = capture.level_watch();
        let started = std::time::Instant::now();
        let window = std::time::Duration::from_millis(1200);
        while started.elapsed() < window {
            let peak = f32::from_bits(level.swap(0, std::sync::atomic::Ordering::SeqCst));
            let _ = app.emit("aethr://mic-level", peak);
            std::thread::sleep(std::time::Duration::from_millis(60));
        }

        let rec = capture.stop().map_err(|e| e.to_string())?;
        // Settle the meter after the sample window.
        let _ = app.emit("aethr://mic-level", 0.0f32);

        let peak = rec.samples.iter().fold(0f32, |m, x| m.max(x.abs()));
        let dbfs = if peak > 0.0 {
            20.0 * peak.log10()
        } else {
            -120.0
        };
        let device = if rec.device_rate > 0 {
            format!("{} Hz", rec.device_rate)
        } else {
            "unknown".into()
        };

        Ok(serde_json::json!({
            "peak": peak,
            "dbfs": dbfs,
            "durationMs": rec.duration_ms,
            "samples": rec.samples.len(),
            "device": device,
            // Below -55 dBFS is silence, not a quiet room.
            "silent": peak < 0.0018,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn list_mics() -> Result<Vec<MicDevice>, String> {
    // No fabricated fallback: an empty list is the truth when Windows reports
    // no input devices, and it lets the UI show its "no microphone" state.
    let out: Vec<MicDevice> = aethr_audio::list_devices()
        .unwrap_or_default()
        .into_iter()
        .map(|device| MicDevice {
            id: device.id,
            name: device.name,
            is_default: device.is_default,
        })
        .collect();
    Ok(out)
}

/* ------------------------------------------------------------------ */
/* Output preview                                                      */
/* ------------------------------------------------------------------ */

/// Result of running text through the real rule pipeline for one profile.
/// Nothing is recorded and nothing is injected: this is the "Try it" box.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputPreview {
    pub raw: String,
    /// Text after snippet triggers were replaced (equals `raw` when none matched).
    pub expanded: String,
    #[serde(rename = "final")]
    pub final_text: String,
    pub fixes: Vec<aethr_rules::Fix>,
}

#[tauri::command]
pub fn preview_output(
    state: State<'_, Shared>,
    text: String,
    profile: Option<String>,
) -> Result<OutputPreview, String> {
    let s = lock(&state)?;
    let pid: ProfileId = profile
        .as_deref()
        .and_then(|p| serde_json::from_value(Value::String(p.to_string())).ok())
        .unwrap_or(ProfileId::Generic);
    let chosen = s
        .profiles
        .iter()
        .find(|p| p.id == pid)
        .cloned()
        .or_else(|| Profile::bundled_one(pid))
        .or_else(|| Profile::bundled_one(ProfileId::Generic))
        .ok_or_else(|| "no profile configuration".to_string())?;
    let cfg = aethr_core::profiles::to_rule_config(&chosen);
    let terms: Vec<(String, Vec<String>)> = s
        .terms
        .iter()
        .map(|t| (t.term.clone(), t.sounds_like.clone()))
        .collect();
    let snippets: Vec<(String, String)> = s
        .snippets
        .iter()
        .map(|x| (x.trigger.clone(), x.expansion.clone()))
        .collect();

    let expanded = crate::pipeline::expand_snippets(&text, &snippets);
    let cleaned = aethr_rules::clean_with_dictionary(&expanded, &cfg, &terms);
    Ok(OutputPreview {
        raw: text,
        expanded,
        final_text: cleaned.text,
        fixes: cleaned.fixes,
    })
}

/* ------------------------------------------------------------------ */
/* Re-paste                                                            */
/* ------------------------------------------------------------------ */

/// Type an existing dictation again at the cursor. `id = None` means the
/// newest take (same path as the global Ctrl+Alt+V shortcut). Nothing new is
/// added to history.
///
/// This command is called from History. Settings is in front while the button
/// is clicked, so hide it first (close-to-tray behaviour), wait for Windows to
/// reactivate the app behind it, and only then inject. Without that the text
/// would land inside Aethr's own webview.
#[tauri::command]
pub async fn paste_dictation(app: tauri::AppHandle, id: Option<String>) -> Result<(), String> {
    use tauri::Manager;

    if let Some(win) = app.get_webview_window("settings") {
        let focused = win.is_focused().unwrap_or(false);
        let visible = win.is_visible().unwrap_or(false);
        if focused && visible {
            let _ = win.hide();
        }
    }

    tauri::async_runtime::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
        while crate::platform::context::foreground_is_self() && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if crate::platform::context::foreground_is_self() {
            return Err(
                "Settings is still in front — click the app you want to paste into and try again."
                    .into(),
            );
        }
        crate::pipeline::paste_dictation(&app, id.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/* ------------------------------------------------------------------ */
/* Context                                                             */
/* ------------------------------------------------------------------ */

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundContext {
    pub exe: Option<String>,
    pub profile: aethr_core::profiles::ProfileId,
    pub elevated: bool,
}

/// Which app is in front, which profile it maps to, and whether Windows will
/// drop our input. The overlay uses this to explain itself instead of failing
/// silently (PLAN §5 guardrails, D5).
#[tauri::command]
pub fn get_context(state: State<'_, Shared>) -> ForegroundContext {
    let exe = crate::platform::context::foreground_exe();
    let profile = match exe.as_deref() {
        Some(path) => state
            .lock()
            .map(|s| s.resolve_profile(path))
            .unwrap_or(aethr_core::profiles::ProfileId::Generic),
        None => aethr_core::profiles::ProfileId::Generic,
    };
    ForegroundContext {
        exe,
        profile,
        elevated: crate::platform::context::foreground_is_elevated(),
    }
}

/* ------------------------------------------------------------------ */
/* Dictation                                                           */
/* ------------------------------------------------------------------ */

// These four are async on purpose. Tauri runs synchronous commands on the main
// thread, which also pumps every window: a synchronous `stop` froze the whole
// app for the length of the ASR pass (up to the 60 s sidecar timeout).
#[tauri::command]
pub async fn start_dictation(app: tauri::AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || crate::pipeline::start(&app))
        .await
        .unwrap_or(false)
}

#[tauri::command]
pub async fn stop_dictation(app: tauri::AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || crate::pipeline::stop(&app))
        .await
        .unwrap_or(false)
}

#[tauri::command]
pub async fn cancel_dictation(app: tauri::AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || crate::pipeline::cancel(&app))
        .await
        .unwrap_or(false)
}

#[tauri::command]
pub fn is_recording(app: tauri::AppHandle) -> bool {
    use tauri::Manager;
    app.try_state::<crate::pipeline::Recorder>()
        .and_then(|rec| rec.shared().lock().ok().map(|g| g.is_recording()))
        .unwrap_or(false)
}

/* ------------------------------------------------------------------ */
/* Models                                                              */
/* ------------------------------------------------------------------ */

/// Hashing installed models reads hundreds of megabytes, so it runs on a
/// worker thread instead of Tauri's main thread (which pumps the UI).
#[tauri::command]
pub async fn model_status() -> Vec<aethr_models::ModelStatus> {
    tauri::async_runtime::spawn_blocking(|| aethr_models::status(&models_dir()))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub fn model_runtime(app: tauri::AppHandle) -> Value {
    use tauri::Manager;

    // The UI asks for this as soon as a window mounts, which can be before the
    // recorder is registered. Never panic on that race; report "starting".
    let Some(rec) = app.try_state::<crate::pipeline::Recorder>() else {
        return serde_json::json!({
            "engine": "starting",
            "ready": false,
            "whisper": false,
            "message": "Aethr is still starting."
        });
    };

    let shared = rec.shared();
    let guard = match shared.lock() {
        Ok(g) => g,
        Err(_) => {
            return serde_json::json!({
                "engine": "unknown", "ready": false,
                "message": "The recorder could not start."
            })
        }
    };
    let engine = guard.engine_name().to_string();
    let ready = guard.engine_ready();
    let whisper = crate::pipeline::whisper_installed();
    // The SAPI sidecar reports its executable stem ("powershell"); the UI and
    // the onboarding checklist mean "the Windows recogniser" when they say
    // "windows-speech".
    let engine = if engine == "powershell" {
        "windows-speech".to_string()
    } else {
        engine
    };
    let message = if whisper {
        "Whisper is ready. Nothing is downloaded, nothing is sent.".to_string()
    } else if ready {
        "Using the built-in Windows recogniser. Whisper is more accurate — install it in Models."
            .to_string()
    } else {
        "No recognizer is available on this account. Download a model in Models, or install a Windows speech language pack."
            .to_string()
    };
    serde_json::json!({
        "engine": engine,
        "ready": ready,
        "whisper": whisper,
        "message": message
    })
}

#[tauri::command]
pub async fn download_models(app: tauri::AppHandle) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let dir = models_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dl = aethr_models::HttpDownloader;

        for spec in aethr_models::manifest().into_iter().filter(|s| s.required) {
            install_one(&handle, &dl, &spec, &dir)?;
        }

        // Activate what we just installed, without asking the user to restart.
        reload_engine(&handle);
        let _ = handle.emit("aethr://models-ready", ());
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Download one model on demand — the Models pane's per-row action.
#[tauri::command]
pub async fn download_model(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let dir = models_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dl = aethr_models::HttpDownloader;

        let spec = aethr_models::manifest()
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("unknown model {id}"))?;

        install_one(&handle, &dl, &spec, &dir)?;
        reload_engine(&handle);
        let _ = handle.emit("aethr://models-ready", ());
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn install_one(
    handle: &tauri::AppHandle,
    dl: &aethr_models::HttpDownloader,
    spec: &aethr_models::ModelSpec,
    dir: &std::path::Path,
) -> Result<(), String> {
    let id = spec.id;
    let progress = &mut |p: aethr_models::Progress| {
        let _ = handle.emit(
            "aethr://model-progress",
            serde_json::json!({
                "id": id,
                "downloaded": p.downloaded,
                "total": p.total,
            }),
        );
    };

    if spec.filename.ends_with(".zip") {
        aethr_models::install_zip(spec, dir, dl, progress).map_err(|e| format!("{id}: {e}"))?;
    } else {
        aethr_models::install(spec, dir, dl, progress).map_err(|e| format!("{id}: {e}"))?;
    }
    Ok(())
}

/// Rebuild the recogniser from whatever is on disk now.
fn reload_engine(handle: &tauri::AppHandle) {
    if let Some(rec) = handle.try_state::<crate::pipeline::Recorder>() {
        rec.replace_engine(crate::pipeline::build_engine_for(handle));
    }
}

#[tauri::command]
pub fn open_models_folder(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = models_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

fn models_dir() -> std::path::PathBuf {
    crate::state::persist::data_dir().join("models")
}

/* ------------------------------------------------------------------ */
/* Apps & overrides                                                    */
/* ------------------------------------------------------------------ */

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownApp {
    pub exe: String,
    pub profile: aethr_core::profiles::ProfileId,
    pub last_seen: i64,
    /// True when this exe has a user-chosen profile in `app_overrides`.
    pub overridden: bool,
}

#[tauri::command]
pub fn known_apps(state: State<'_, Shared>) -> Result<Vec<KnownApp>, String> {
    let s = lock(&state)?;
    let mut rows: Vec<KnownApp> = s
        .known_apps
        .iter()
        .map(|(exe, last_seen)| KnownApp {
            exe: exe.clone(),
            profile: s.resolve_profile(exe),
            last_seen: *last_seen,
            overridden: s.app_overrides.contains_key(exe),
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.last_seen));
    Ok(rows)
}

#[tauri::command]
pub fn set_app_override(
    state: State<'_, Shared>,
    exe: String,
    profile: Option<String>,
) -> Result<(), String> {
    let key = crate::state::basename(&exe);
    let mut s = lock(&state)?;
    let mut overrides = s.app_overrides.clone();
    match profile {
        Some(p) => {
            let id: aethr_core::profiles::ProfileId =
                serde_json::from_value(Value::String(p)).map_err(|e| e.to_string())?;
            overrides.insert(key, id);
        }
        None => {
            overrides.remove(&key);
        }
    }
    let known = s.known_apps.clone();
    s.replace_apps(overrides, known)
}

/// Clear every per-app override in one go. Known apps stay, so the Apps pane
/// keeps its list and simply shows them back on automatic detection.
#[tauri::command]
pub fn clear_app_overrides(state: State<'_, Shared>) -> Result<(), String> {
    let mut s = lock(&state)?;
    let known = s.known_apps.clone();
    s.replace_apps(Default::default(), known)
}

#[tauri::command]
pub fn data_dir_path() -> String {
    crate::state::persist::data_dir()
        .to_string_lossy()
        .to_string()
}

/* ------------------------------------------------------------------ */
/* Runtime                                                             */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn open_settings(app: tauri::AppHandle, pane: Option<String>) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
    if let Some(pane) = pane {
        let _ = app.emit("aethr://navigate", pane);
    }
    Ok(())
}

#[tauri::command]
pub fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    // Only web and mail links leave the app. A renderer that can call this
    // command must not be able to hand Windows `file:` or `javascript:`.
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:"))
    {
        return Err(format!("Refusing to open unsupported URL: {trimmed}"));
    }

    app.opener()
        .open_url(trimmed.to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn set_overlay_phase(app: tauri::AppHandle, phase: String) -> Result<(), String> {
    // The webview owns the visual phase after the Rust event has settled (e.g.
    // "done" -> "idle" on a timer). It has to tell us so the native window
    // shrinks and goes click-through at the same moment.
    crate::resize_overlay(&app, &phase);
    Ok(())
}

#[tauri::command]
pub fn set_overlay_visible(app: tauri::AppHandle, visible: bool) -> Result<(), String> {
    use tauri::Manager;
    if visible {
        crate::reveal_overlay(&app, "idle");
        let _ = app.emit("aethr://overlay-shown", ());
    } else {
        let marker = persist::data_dir().join("overlay-hidden");
        std::fs::write(marker, b"1").map_err(|e| e.to_string())?;
        app.state::<crate::OverlayVisibility>()
            .0
            .store(false, std::sync::atomic::Ordering::SeqCst);
        if let Some(win) = app.get_webview_window("overlay") {
            win.hide().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// First run is done: drop the marker, reveal the app, retire the welcome window.
#[tauri::command]
pub fn complete_onboarding(app: tauri::AppHandle) -> Result<(), String> {
    let marker = crate::state::persist::data_dir().join("onboarded");
    std::fs::write(marker, b"1").map_err(|e| e.to_string())?;

    let win = app
        .get_webview_window("settings")
        .ok_or("Settings unavailable")?;
    win.show().map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    if let Some(welcome) = app.get_webview_window("onboarding") {
        welcome.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn inject_text(text: String) -> Result<(), String> {
    // Same guard as the dictation path: a compromised renderer must not be
    // able to type into a password box.
    if crate::platform::inject::is_password_field() {
        return Err("That's a password field — Aethr won't type here.".into());
    }
    crate::platform::inject::type_text(&text)
}

/* ------------------------------------------------------------------ */

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{seq}", now_ms())
}
