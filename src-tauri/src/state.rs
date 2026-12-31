//! Aethr Flow — application state.

use std::collections::BTreeMap;
use std::sync::Mutex;

use aethr_core::history::Dictation;
use aethr_core::profiles::{self, Profile, ProfileId};
use aethr_core::settings::Settings;
use serde::{Deserialize, Serialize};

/* ------------------------------------------------------------------ */
/* Terms & snippets (UI-owned for 0.x; they feed the rules dictionary) */
/* ------------------------------------------------------------------ */

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Term {
    pub id: String,
    pub term: String,
    #[serde(default)]
    pub sounds_like: Vec<String>,
    #[serde(default)]
    pub uses: u32,
    #[serde(default)]
    pub learned: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub trigger: String,
    pub expansion: String,
    #[serde(default)]
    pub uses: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/* ------------------------------------------------------------------ */

pub struct AppState {
    pub settings: Settings,
    pub profiles: Vec<Profile>,
    pub dictations: Vec<Dictation>,
    pub terms: Vec<Term>,
    pub snippets: Vec<Snippet>,
    /// exe (lowercase, basename) → forced profile. Beats detection (G5).
    pub app_overrides: BTreeMap<String, ProfileId>,
    /// exe (basename) → last seen epoch ms, for the Apps pane.
    pub known_apps: BTreeMap<String, i64>,
}

impl AppState {
    pub fn load() -> Self {
        // The application chrome became dark-neutral. Existing installs carry
        // the old "paper" choice, which would hide the redesign, so reset once.
        let design_marker = persist::data_dir().join("design-v3");
        let fresh_design = !design_marker.exists();

        let mut settings =
            persist::load::<Settings>("settings.json").unwrap_or_else(|_| Settings::default());

        if fresh_design {
            settings.theme = aethr_core::settings::Theme::Ink;
            let _ = persist::save("settings.json", &settings);
            let _ = std::fs::write(&design_marker, b"1");
        }

        // The About page and the Home footer read this from settings. A file
        // written by an older build must not keep claiming the old version.
        let build_version = env!("CARGO_PKG_VERSION").to_string();
        if settings.version != build_version {
            settings.version = build_version;
            let _ = persist::save("settings.json", &settings);
        }

        // Repair keys that a previous build could save wrongly. Onboarding used
        // to store `{ mods: [], key: "Right Ctrl" }` as the *toggle* hotkey;
        // with an unknown key name that silently became a bare spacebar. Fix it
        // on load, before anything registers. The trigger mode is left alone:
        // Caps Lock push-to-talk is what this build runs.
        let toggle_ok = !settings.hotkey.mods.is_empty()
            && crate::platform::key_to_vk(&settings.hotkey.key).is_some();
        if !toggle_ok {
            settings.hotkey = aethr_core::settings::Hotkey {
                mods: vec![
                    aethr_core::settings::HotkeyMod::Ctrl,
                    aethr_core::settings::HotkeyMod::Shift,
                ],
                key: "Space".into(),
            };
            let _ = persist::save("settings.json", &settings);
        }
        if crate::platform::key_to_vk(&settings.ptt_key).is_none() || settings.ptt_key == "LeftAlt"
        {
            // A lone Alt opens the menu bar in most apps, which steals focus
            // mid-dictation. F8 is the better fallback for keyboards without a
            // Right Ctrl key.
            settings.ptt_key = aethr_core::settings::default_ptt_key();
            if settings.ptt_key == "RightCtrl" {
                // Respect a keyboard that may not have one: F8 is safer.
                settings.ptt_key = "F8".into();
            }
            let _ = persist::save("settings.json", &settings);
        }

        // Caps Lock became the gesture trigger (hold / double-tap / tap). Move
        // existing installs onto it once, and keep the mode that uses it.
        let caps_marker = persist::data_dir().join("caps-trigger");
        if !caps_marker.exists() {
            settings.ptt_key = "CapsLock".into();
            settings.mode = aethr_core::settings::TriggerMode::PushToTalk;
            let _ = persist::save("settings.json", &settings);
            let _ = std::fs::write(&caps_marker, b"1");
        }

        // Caps Lock push-to-talk is the only trigger this build runs. Normalise
        // *every* load so a stale file (an old "toggle" install) and a reset
        // ("Delete everything" on an older version) both land here, with the
        // persisted document matching what the hook actually does.
        if settings.mode != aethr_core::settings::TriggerMode::PushToTalk
            || settings.ptt_key != "CapsLock"
        {
            settings.mode = aethr_core::settings::TriggerMode::PushToTalk;
            settings.ptt_key = "CapsLock".into();
            let _ = persist::save("settings.json", &settings);
        }

        let mut bundled = profiles::bundled();
        if let Ok(saved) = persist::load::<Vec<Profile>>("profiles.json") {
            // Merge by id so a release that adds a profile still surfaces it.
            for s in saved {
                if let Some(slot) = bundled.iter_mut().find(|p| p.id == s.id) {
                    *slot = s;
                }
            }
        }

        let apps = persist::load::<AppsFile>("apps.json").unwrap_or_default();

        let dictations = load_history(settings.retention_days.days());
        Self {
            settings,
            profiles: bundled,
            dictations,
            terms: persist::load("terms.json").unwrap_or_default(),
            snippets: persist::load("snippets.json").unwrap_or_default(),
            app_overrides: apps.overrides,
            known_apps: apps.known,
        }
    }

    pub fn resolve_profile(&self, exe: &str) -> ProfileId {
        let key = basename(exe);
        if let Some(forced) = self.app_overrides.get(&key) {
            return *forced;
        }
        profiles::resolve(exe, &BTreeMap::new())
    }

    pub fn remember_app(&mut self, app: &str, at: i64) {
        let key = basename(app);
        if key.is_empty() {
            return;
        }
        self.known_apps.insert(key, at);
    }

    pub fn save_apps(&self) -> Result<(), String> {
        let file = AppsFile {
            overrides: self.app_overrides.clone(),
            known: self.known_apps.clone(),
        };
        persist::save("apps.json", &file)
    }

    pub fn replace_apps(
        &mut self,
        overrides: BTreeMap<String, ProfileId>,
        known: BTreeMap<String, i64>,
    ) -> Result<(), String> {
        let next = AppsFile { overrides, known };
        persist::save("apps.json", &next)?;
        self.app_overrides = next.overrides;
        self.known_apps = next.known;
        Ok(())
    }

    /// Enforce expiry even when a tray session spans multiple days.
    pub fn prune_history(&mut self) -> Result<(), String> {
        let before = self.dictations.len();
        aethr_core::history::prune(
            &mut self.dictations,
            now_ms(),
            self.settings.retention_days.days(),
        );
        if before != self.dictations.len() {
            persist::save("history.json", &self.dictations)?;
        }
        Ok(())
    }

    pub fn edit_history(&mut self, edit: impl FnOnce(&mut Vec<Dictation>)) -> Result<(), String> {
        let mut rows = self.dictations.clone();
        edit(&mut rows);
        aethr_core::history::prune(&mut rows, now_ms(), self.settings.retention_days.days());
        persist::replace("history.json", &mut self.dictations, rows)
    }

    // Keep a new take available for recovery in this session if disk I/O fails.
    pub fn record(&mut self, row: Dictation) -> Result<(), String> {
        self.dictations.insert(0, row);
        aethr_core::history::prune(
            &mut self.dictations,
            now_ms(),
            self.settings.retention_days.days(),
        );
        persist::save("history.json", &self.dictations)
    }
}

pub type Shared = Mutex<AppState>;

#[derive(Default, Serialize, Deserialize)]
struct AppsFile {
    #[serde(default)]
    overrides: BTreeMap<String, ProfileId>,
    #[serde(default)]
    known: BTreeMap<String, i64>,
}

/// Lowercased executable basename without `.exe`.
pub fn basename(exe: &str) -> String {
    let name = exe
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(exe)
        .to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

/// Load history and apply the user's retention window immediately, so a
/// "delete after 30 days" promise is honoured on launch rather than only when
/// the UI happens to be open.
fn load_history(days: u16) -> Vec<Dictation> {
    let mut rows: Vec<Dictation> = persist::load("history.json").unwrap_or_default();
    let before = rows.len();
    aethr_core::history::prune(&mut rows, now_ms(), days);
    if rows.len() != before {
        // Write the pruned list back: otherwise expired entries stay on disk
        // until the next dictation, which breaks the retention promise.
        let _ = persist::save("history.json", &rows);
    }
    rows
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/* ------------------------------------------------------------------ */
/* Stats — derived, never stored.                                      */
/* ------------------------------------------------------------------ */

pub use aethr_core::history::Stats;

pub fn compute_stats(dictations: &[Dictation], now_ms: i64) -> Stats {
    use chrono::{Datelike, Local, TimeZone};

    aethr_core::history::compute_stats(dictations, now_ms, |timestamp| {
        Local
            .timestamp_millis_opt(timestamp)
            .single()
            .map(|t| t.num_days_from_ce())
    })
}

/* ------------------------------------------------------------------ */
/* Persistence — plain JSON next to the app data. No database server.  */
/* ------------------------------------------------------------------ */

pub mod persist {
    use std::fs;
    use std::path::PathBuf;

    use serde::de::DeserializeOwned;
    use serde::Serialize;

    // Each test thread gets a fresh data directory, including on a developer's
    // Windows machine with real dictations in APPDATA.
    #[cfg(test)]
    pub fn data_dir() -> PathBuf {
        thread_local! {
            static DIR: tempfile::TempDir = tempfile::tempdir().expect("test data directory");
        }
        DIR.with(|dir| dir.path().to_owned())
    }

    #[cfg(not(test))]
    pub fn data_dir() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join("Aethr Flow");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn load<T: DeserializeOwned>(name: &str) -> Result<T, String> {
        let path = data_dir().join(name);
        let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }

    pub fn save<T: Serialize>(name: &str, value: &T) -> Result<(), String> {
        let dir = data_dir();
        let path = dir.join(name);
        let tmp = dir.join(format!(".{name}.tmp"));
        let raw = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        fs::write(&tmp, raw)
            .and_then(|()| fs::rename(&tmp, &path))
            .map_err(|e| {
                let _ = fs::remove_file(&tmp);
                format!("Could not save {name}: {e}")
            })
    }

    /// Only publish a user edit to readers once the file has been replaced.
    pub fn replace<T: Serialize>(name: &str, current: &mut T, next: T) -> Result<(), String> {
        save(name, &next)?;
        *current = next;
        Ok(())
    }

    pub fn history_path() -> PathBuf {
        data_dir().join("history.json")
    }
}

// Silence: kept for the 0.2.0 history pane "reveal in explorer" action.
#[allow(dead_code)]
fn _keep_history_path() -> std::path::PathBuf {
    persist::history_path()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aethr_core::settings::RetentionDays;

    fn take(id: &str, at: i64) -> Dictation {
        Dictation {
            id: id.into(),
            at,
            raw: "hello".into(),
            final_text: "Hello.".into(),
            app: "Editor".into(),
            profile: ProfileId::Generic,
            duration_ms: 500,
            latency_ms: 100,
            fixes: Vec::new(),
            engine: None,
            pinned: false,
        }
    }

    #[test]
    fn forever_survives_more_than_500_takes_and_a_restart() {
        let mut state = AppState::load();
        state.settings.retention_days = RetentionDays::Forever;
        persist::save("settings.json", &state.settings).unwrap();
        state.dictations = (0..500).map(|i| take(&i.to_string(), 0)).collect();
        state.record(take("new", now_ms())).unwrap();
        let reloaded = AppState::load();
        assert_eq!(reloaded.dictations.len(), 501);
        assert_eq!(reloaded.dictations.first().unwrap().id, "new");
    }

    #[test]
    fn retention_applies_while_running_and_immediately_after_unpin() {
        let mut state = AppState::load();
        state.settings.retention_days = RetentionDays::Seven;
        state.dictations = vec![
            take("expired", 0),
            Dictation {
                pinned: true,
                ..take("pinned", 0)
            },
        ];
        state.record(take("new", now_ms())).unwrap();
        assert_eq!(state.dictations.len(), 2);
        state.edit_history(|rows| rows[1].pinned = false).unwrap();
        let disk: Vec<Dictation> = persist::load("history.json").unwrap();
        assert_eq!(disk.len(), 1);
        assert_eq!(disk[0].id, "new");
    }

    #[test]
    fn failed_deletion_keeps_the_previously_saved_history_visible() {
        let mut state = AppState::load();
        state.record(take("keep", now_ms())).unwrap();
        // A directory at the temporary file path fails even with elevated permissions.
        std::fs::create_dir(persist::data_dir().join(".history.json.tmp")).unwrap();
        assert!(state.edit_history(Vec::clear).is_err());
        assert_eq!(state.dictations.len(), 1);
        assert_eq!(state.dictations, AppState::load().dictations);
    }
}
