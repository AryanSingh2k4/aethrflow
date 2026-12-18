//! End-to-end tests for the platform-free domain layer.
//!
//! These exercise the paths the Tauri shell will actually drive: a complete
//! session through injection and undo, and a dictation written to and read
//! back from JSON disk storage with the TypeScript field names.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aethr_core::history::{Dictation, JsonStore, Store};
use aethr_core::profiles::{self, ProfileId};
use aethr_core::session::{Event, Session, State};
use aethr_core::settings::{InjectionMode, RetentionDays, Settings, SettingsPatch, TriggerMode};
use aethr_rules::{Fix, FixKind};

#[test]
fn full_session_idle_to_done_to_undo() {
    let mut session = Session::new();
    assert_eq!(session.state(), State::Idle);
    assert_eq!(session.utterance_id(), 0);

    // Hold the key and speak.
    assert_eq!(
        session.step(Event::Start, 10_000).unwrap(),
        State::Recording
    );
    assert_eq!(session.utterance_id(), 1);
    session.set_raw("um send it to john on tuesday");

    // Release: the ASR stage starts.
    assert_eq!(
        session.step(Event::Release, 12_000).unwrap(),
        State::Transcribing
    );

    // ASR succeeds; the rules tier cleans.
    assert_eq!(session.step(Event::AsrOk, 12_300).unwrap(), State::Cleaning);
    session.set_final(
        "Send it to John on Tuesday.",
        vec![Fix {
            kind: FixKind::Filler,
            label: "1 filler".into(),
            detail: "\u{201c}um\u{201d}".into(),
        }],
    );
    assert_eq!(
        session.step(Event::Cleaned, 12_301).unwrap(),
        State::Injecting
    );

    // Text lands in the target field.
    assert_eq!(session.step(Event::Injected, 12_500).unwrap(), State::Done);
    assert_eq!(session.timings().started_ms, 10_000);
    assert_eq!(session.timings().speech_end_ms, Some(12_000));
    assert_eq!(session.timings().speech_ms(), Some(2_000));
    assert_eq!(session.timings().injected_ms, Some(12_500));
    assert_eq!(session.timings().latency_ms(), Some(500));
    assert_eq!(session.raw_text(), Some("um send it to john on tuesday"));
    assert_eq!(session.final_text(), Some("Send it to John on Tuesday."));

    // Undo restores the raw transcript within the hotkey window.
    assert!(session.can_undo(13_000));
    assert_eq!(session.step(Event::Undo, 13_000).unwrap(), State::Undo);
    assert!(!session.can_undo(13_000));

    // Dismiss returns to rest, and the next utterance increments the id.
    assert_eq!(session.step(Event::Dismiss, 13_100).unwrap(), State::Idle);
    assert_eq!(
        session.step(Event::Start, 20_000).unwrap(),
        State::Recording
    );
    assert_eq!(session.utterance_id(), 2);
}

#[test]
fn skip_clean_session_reaches_done_without_cleaning() {
    let mut session = Session::with_skip_clean(true);
    session.step(Event::Start, 0).unwrap();
    session.step(Event::Release, 400).unwrap();
    assert_eq!(session.step(Event::AsrOk, 500).unwrap(), State::Injecting);
    assert_eq!(session.step(Event::Injected, 550).unwrap(), State::Done);
    assert_eq!(session.timings().latency_ms(), Some(150));
}

#[test]
fn illegal_event_leaves_the_session_untouched() {
    let mut session = Session::new();
    session.step(Event::Start, 0).unwrap();
    let before = session.clone();

    let err = session.step(Event::Injected, 100).unwrap_err();
    assert!(err.to_string().contains("Injecting") || err.to_string().contains("not legal"));
    assert_eq!(session.state(), State::Recording);
    assert_eq!(session.utterance_id(), before.utterance_id());
    assert_eq!(session.timings(), before.timings());
}

#[test]
fn dictation_round_trips_through_json_and_disk() {
    let dictation = Dictation {
        id: "d-42".to_string(),
        at: 1_700_000_000_000,
        raw: "hey um can you send the the report to john on tuesday".to_string(),
        final_text: "Hey, can you send the report to John on Tuesday?".to_string(),
        app: "Slack".to_string(),
        profile: ProfileId::Chat,
        duration_ms: 8_400,
        latency_ms: 640,
        engine: Some("whisper-cli".into()),
        fixes: vec![
            Fix {
                kind: FixKind::Filler,
                label: "1 filler".into(),
                detail: "\u{201c}um\u{201d}".into(),
            },
            Fix {
                kind: FixKind::Repetition,
                label: "1 repeat".into(),
                detail: "\u{201c}the the\u{201d}".into(),
            },
        ],
        pinned: true,
    };

    // In-memory JSON: TypeScript-compatible keys, including the `final` name.
    let json = serde_json::to_string(&dictation).unwrap();
    assert!(json.contains("\"final\":"));
    assert!(json.contains("\"durationMs\":8400"));
    assert!(json.contains("\"latencyMs\":640"));
    assert!(json.contains("\"profile\":\"chat\""));
    let parsed: Dictation = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, dictation);

    // Disk round-trip through the atomic-write store.
    let path = temp_path("integration");
    let _ = fs::remove_file(&path);
    {
        let mut store = JsonStore::open(&path).unwrap();
        store.add_and_save(dictation.clone()).unwrap();
    }
    let reopened = JsonStore::open(&path).unwrap();
    let items = reopened.list();
    assert_eq!(items, vec![dictation.clone()]);

    fs::remove_file(&path).ok();
}

#[test]
fn profile_resolution_and_settings_snapshot_are_consistent() {
    let mut overrides = std::collections::BTreeMap::new();
    overrides.insert("notepad.exe".to_string(), ProfileId::Prose);

    assert_eq!(
        profiles::resolve(r"C:\Program Files\Slack\slack.exe", &overrides),
        ProfileId::Chat
    );
    assert_eq!(
        profiles::resolve(r"C:\Windows\notepad.exe", &overrides),
        ProfileId::Prose,
        "user override wins"
    );
    assert_eq!(
        profiles::resolve(r"C:\Program Files\Unknown\mystery.exe", &overrides),
        ProfileId::Generic,
        "unknown never maps to Code (G5)"
    );

    let mut settings = Settings::default();
    settings.apply_patch(SettingsPatch {
        mode: Some(TriggerMode::Toggle),
        injection: Some(InjectionMode::Paste),
        retention_days: Some(RetentionDays::Forever),
        ..SettingsPatch::default()
    });
    settings.validate().unwrap();
    assert!(
        profiles::to_rule_config(&profiles::Profile::bundled_one(ProfileId::Terminal).unwrap())
            .code_conventions
    );
}

fn temp_path(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "aethr-core-it-{}-{tag}-{nanos}-{n}.json",
        std::process::id()
    ))
}
