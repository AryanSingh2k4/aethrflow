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

        let mut settings = persist::load::<Settings>("settings.json")
            .unwrap_or_else(|_| Settings::default());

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
        if crate::platform::key_to_vk(&settings.ptt_key).is_none()
            || settings.ptt_key == "LeftAlt"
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

        Self {
            settings,
            profiles: bundled,
            dictations: load_history(),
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

    pub fn save_apps(&self) {
        let file = AppsFile {
            overrides: self.app_overrides.clone(),
            known: self.known_apps.clone(),
        };
        let _ = persist::save("apps.json", &file);
    }

    pub fn save_settings(&self) {
        let _ = persist::save("settings.json", &self.settings);
    }

    pub fn save_profiles(&self) {
        let _ = persist::save("profiles.json", &self.profiles);
    }

    pub fn save_history(&self) {
        let _ = persist::save("history.json", &self.dictations);
    }

    pub fn save_terms(&self) {
        let _ = persist::save("terms.json", &self.terms);
    }

    pub fn save_snippets(&self) {
        let _ = persist::save("snippets.json", &self.snippets);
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
fn load_history() -> Vec<Dictation> {
    let mut rows: Vec<Dictation> = persist::load("history.json").unwrap_or_default();
    let days = persist::load::<Settings>("settings.json")
        .map(|s| s.retention_days.days())
        .unwrap_or_else(|_| Settings::default().retention_days.days());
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

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub words_today: u64,
    pub words_week: u64,
    pub time_saved_min: u64,
    pub streak_days: u32,
    pub avg_latency_ms: u32,
    pub corrections_fixed: u64,
    pub acceptance_rate: f64,
}

const TYPING_WPM: u64 = 40;

pub fn compute_stats(dictations: &[Dictation], now_ms: i64) -> Stats {
    let day = 86_400_000i64;
    let today_start = now_ms - (now_ms % day);
    let week_start = today_start - 6 * day;

    let mut words_today = 0u64;
    let mut words_week = 0u64;
    let mut latency_sum = 0u64;
    let mut latency_n = 0u64;
    let mut corrections = 0u64;
    let mut days_with_activity: Vec<i64> = Vec::new();

    for d in dictations {
        let w = d.words() as u64;
        if d.at >= today_start {
            words_today += w;
        }
        if d.at >= week_start {
            words_week += w;
        }
        latency_sum += d.latency_ms as u64;
        latency_n += 1;
        corrections += d.fixes.len() as u64;
        days_with_activity.push(d.at - (d.at % day));
    }

    // Consecutive days ending today (or yesterday, so a morning check-in
    // before the first dictation doesn't show a broken streak).
    days_with_activity.sort_unstable();
    days_with_activity.dedup();
    let mut streak = 0u32;
    let mut cursor = today_start;
    loop {
        if days_with_activity.binary_search(&cursor).is_ok() {
            streak += 1;
            cursor -= day;
        } else if streak == 0 && cursor == today_start {
            cursor -= day; // allow "yesterday" to keep the streak alive
            if days_with_activity.binary_search(&cursor).is_err() {
                break;
            }
        } else {
            break;
        }
    }

    let words_week_f = words_week as f64;
    Stats {
        words_today,
        words_week,
        time_saved_min: words_week.saturating_mul(60) / TYPING_WPM.max(1),
        streak_days: streak,
        avg_latency_ms: if latency_n == 0 {
            0
        } else {
            (latency_sum / latency_n) as u32
        },
        corrections_fixed: corrections,
        acceptance_rate: if words_week_f == 0.0 {
            0.0
        } else {
            ((words_week_f - corrections as f64) / words_week_f).clamp(0.0, 1.0)
        },
    }
}

/* ------------------------------------------------------------------ */
/* Persistence — plain JSON next to the app data. No database server.  */
/* ------------------------------------------------------------------ */

pub mod persist {
    use std::fs;
    use std::path::PathBuf;

    use serde::de::DeserializeOwned;
    use serde::Serialize;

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
        fs::write(&tmp, raw).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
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
