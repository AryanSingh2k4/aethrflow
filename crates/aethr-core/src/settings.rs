//! User settings: the exact TypeScript `Settings` shape, defaults, validation
//! and partial updates.
//!
//! Everything serialises as `camelCase`, matching `types.ts` and
//! `DEFAULT_SETTINGS` in `src/lib/mock.ts`. Defaults here must stay
//! byte-compatible with that file — a round-trip test parses the TypeScript
//! defaults as a JSON literal.
//!
//! Validation is deliberately conservative: the core refuses settings the
//! platform cannot honour (no modifier, empty key, nonsense retention,
//! malformed version) instead of quietly starting with a broken hotkey. The
//! UI should call [`Settings::validate`] after [`Settings::apply_patch`].

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A hotkey modifier. Serialises lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HotkeyMod {
    Ctrl,
    Alt,
    Shift,
    /// The Windows key.
    Win,
}

/// A global hotkey, e.g. `{ mods: ["ctrl", "shift"], key: "Space" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub mods: Vec<HotkeyMod>,
    pub key: String,
}

/// How the hotkey behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TriggerMode {
    /// Hold to record, release to transcribe.
    #[default]
    PushToTalk,
    /// Press once to start, again to stop.
    Toggle,
}

/// Convenience alias for the hotkey's behaviour selector.
pub type Mode = TriggerMode;

/// How text reaches the target field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum InjectionMode {
    /// `SendInput` unicode typing (default; no clipboard side effects).
    #[default]
    Type,
    /// Clipboard paste with clipboard restoration (fallback).
    Paste,
}

/// UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Dark. The default: this is an application, not a document.
    #[default]
    Ink,
    /// Light.
    Paper,
    /// Follow the operating system's light/dark preference.
    System,
}

/// Product edition. 0.x is always the free beta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    #[default]
    Beta,
}

/// History retention. Serialises as the number of days the UI uses.
///
/// `Forever` is `0`, matching `DEFAULT_SETTINGS`'s `retentionDays: 0` meaning
/// "off". The set is closed on purpose: retention interacts with privacy copy
/// and storage estimates, so arbitrary values are rejected at deserialisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RetentionDays {
    Seven,
    #[default]
    Thirty,
    Ninety,
    Forever,
}

impl RetentionDays {
    pub const ALLOWED: [u16; 4] = [7, 30, 90, 0];

    pub const fn days(self) -> u16 {
        match self {
            RetentionDays::Seven => 7,
            RetentionDays::Thirty => 30,
            RetentionDays::Ninety => 90,
            RetentionDays::Forever => 0,
        }
    }

    pub const fn from_days(days: u16) -> Option<Self> {
        match days {
            7 => Some(RetentionDays::Seven),
            30 => Some(RetentionDays::Thirty),
            90 => Some(RetentionDays::Ninety),
            0 => Some(RetentionDays::Forever),
            _ => None,
        }
    }
}

/// Convenience alias for the closed retention set.
pub type Retention = RetentionDays;

impl Serialize for RetentionDays {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u16(self.days())
    }
}

impl<'de> Deserialize<'de> for RetentionDays {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let days = u16::deserialize(deserializer)?;
        Self::from_days(days).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "retentionDays must be one of 0, 7, 30, 90 (got {days})"
            ))
        })
    }
}

/// Default push-to-talk key. A single physical key, no modifiers.
pub fn default_ptt_key() -> String {
    "CapsLock".to_string()
}

/// The complete settings document. Mirrors `Settings` in `types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub hotkey: Hotkey,
    pub mode: TriggerMode,
    /// Capture device id from list_devices; empty means the system default.
    #[serde(default)]
    pub mic_id: String,

    /// Physical key used for push-to-talk, independent of `hotkey`. A single
    /// key, no modifiers — e.g. `RightCtrl`, `F8`, `CapsLock`.
    #[serde(default = "default_ptt_key")]
    pub ptt_key: String,
    pub launch_at_login: bool,
    pub sound: bool,
    pub injection: InjectionMode,
    pub theme: Theme,
    pub retention_days: RetentionDays,
    pub show_overlay_previews: bool,
    pub auto_dictionary: bool,
    pub edition: Edition,
    pub version: String,
}

impl Default for Settings {
    /// Exactly `DEFAULT_SETTINGS` from `src/lib/mock.ts`.
    fn default() -> Self {
        Self {
            hotkey: Hotkey {
                mods: vec![HotkeyMod::Ctrl, HotkeyMod::Shift],
                key: "Space".to_string(),
            },
            mode: TriggerMode::PushToTalk,
            ptt_key: default_ptt_key(),
            mic_id: String::new(),
            launch_at_login: true,
            sound: false,
            injection: InjectionMode::Type,
            theme: Theme::Ink,
            retention_days: RetentionDays::Thirty,
            show_overlay_previews: true,
            auto_dictionary: true,
            edition: Edition::Beta,
            version: "0.1.11".to_string(),
        }
    }
}

/// A partial update, as sent by the settings UI (`Partial<Settings>`).
///
/// Every field is optional; absent fields keep their current value. A nested
/// `hotkey` is replaced wholesale (the UI always sends both mods and key
/// together).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    pub hotkey: Option<Hotkey>,
    pub mode: Option<TriggerMode>,
    pub ptt_key: Option<String>,
    pub mic_id: Option<String>,
    pub launch_at_login: Option<bool>,
    pub sound: Option<bool>,
    pub injection: Option<InjectionMode>,
    pub theme: Option<Theme>,
    pub retention_days: Option<RetentionDays>,
    pub show_overlay_previews: Option<bool>,
    pub auto_dictionary: Option<bool>,
    pub edition: Option<Edition>,
    pub version: Option<String>,
}

impl Settings {
    /// Merge a patch into these settings. Does not validate; call
    /// [`Settings::validate`] afterwards.
    pub fn apply_patch(&mut self, patch: SettingsPatch) {
        if let Some(v) = patch.hotkey {
            self.hotkey = v;
        }
        if let Some(v) = patch.mode {
            self.mode = v;
        }
        if let Some(v) = patch.ptt_key {
            self.ptt_key = v;
        }
        if let Some(v) = patch.mic_id {
            self.mic_id = v;
        }
        if let Some(v) = patch.launch_at_login {
            self.launch_at_login = v;
        }
        if let Some(v) = patch.sound {
            self.sound = v;
        }
        if let Some(v) = patch.injection {
            self.injection = v;
        }
        if let Some(v) = patch.theme {
            self.theme = v;
        }
        if let Some(v) = patch.retention_days {
            self.retention_days = v;
        }
        if let Some(v) = patch.show_overlay_previews {
            self.show_overlay_previews = v;
        }
        if let Some(v) = patch.auto_dictionary {
            self.auto_dictionary = v;
        }
        if let Some(v) = patch.edition {
            self.edition = v;
        }
        if let Some(v) = patch.version {
            self.version = v;
        }
    }

    /// Reject settings the platform cannot run.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.hotkey.mods.is_empty() {
            return Err(SettingsError::InvalidHotkey(
                "at least one modifier is required".to_string(),
            ));
        }
        if self.hotkey.key.trim().is_empty() {
            return Err(SettingsError::InvalidHotkey(
                "the key must not be empty".to_string(),
            ));
        }
        if self.ptt_key.trim().is_empty() {
            return Err(SettingsError::InvalidHotkey(
                "the push-to-talk key must not be empty".to_string(),
            ));
        }
        if RetentionDays::from_days(self.retention_days.days()).is_none() {
            return Err(SettingsError::InvalidRetention(self.retention_days.days()));
        }
        if !is_semverish(&self.version) {
            return Err(SettingsError::InvalidVersion(self.version.clone()));
        }
        Ok(())
    }
}

/// Settings validation failures. Messages are safe to show in the UI.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    #[error("invalid hotkey: {0}")]
    InvalidHotkey(String),
    #[error("invalid retention: {0} days (allowed: 0, 7, 30, 90)")]
    InvalidRetention(u16),
    #[error("invalid version: {0:?} (expected x.y.z)")]
    InvalidVersion(String),
}

/// `x.y.z` where each component is non-empty ASCII digits.
fn is_semverish(version: &str) -> bool {
    let version = version.trim();
    let mut parts = version.split('.');
    let (Some(major), Some(minor), Some(patch), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    [major, minor, patch]
        .into_iter()
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Mirrors `DEFAULT_SETTINGS` in `src/lib/mock.ts`. The trigger default is
    /// push-to-talk: Caps Lock is the only launch gesture.
    const DEFAULTS_JSON: &str = r#"{
        "hotkey": { "mods": ["ctrl", "shift"], "key": "Space" },
        "mode": "push-to-talk",
        "pttKey": "CapsLock",
        "micId": "",
        "launchAtLogin": true,
        "sound": false,
        "injection": "type",
        "theme": "ink",
        "retentionDays": 30,
        "showOverlayPreviews": true,
        "autoDictionary": true,
        "edition": "beta",
        "version": "0.1.11"
    }"#;

    #[test]
    fn default_matches_ts_literal_round_trip() {
        let expected: Value = serde_json::from_str(DEFAULTS_JSON).unwrap();
        let defaults = Settings::default();

        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);

        let parsed: Settings = serde_json::from_str(DEFAULTS_JSON).unwrap();
        assert_eq!(parsed, defaults);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn field_names_are_camel_case() {
        let value = serde_json::to_value(Settings::default()).unwrap();
        for key in [
            "launchAtLogin",
            "retentionDays",
            "showOverlayPreviews",
            "autoDictionary",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert!(value.get("launch_at_login").is_none());
    }

    #[test]
    fn retention_serialises_as_numbers_and_rejects_others() {
        assert_eq!(serde_json::to_string(&RetentionDays::Forever).unwrap(), "0");
        assert_eq!(serde_json::to_string(&RetentionDays::Seven).unwrap(), "7");
        assert_eq!(serde_json::to_string(&RetentionDays::Ninety).unwrap(), "90");

        for days in [0u16, 7, 30, 90] {
            let parsed: RetentionDays = serde_json::from_str(&days.to_string()).unwrap();
            assert_eq!(parsed.days(), days);
        }
        assert!(serde_json::from_str::<RetentionDays>("15").is_err());
        assert!(serde_json::from_str::<RetentionDays>("-1").is_err());
    }

    #[test]
    fn validate_rejects_hotkey_without_modifier() {
        let mut s = Settings::default();
        s.hotkey.mods.clear();
        assert!(matches!(s.validate(), Err(SettingsError::InvalidHotkey(_))));
    }

    #[test]
    fn validate_rejects_empty_key() {
        for key in ["", "   "] {
            let mut s = Settings::default();
            s.hotkey.key = key.to_string();
            assert!(matches!(s.validate(), Err(SettingsError::InvalidHotkey(_))));
        }
    }

    #[test]
    fn validate_version_is_semverish() {
        for good in ["0.1.9", "1.0.0", "10.20.30", " 0.1.0 "] {
            let s = Settings {
                version: good.to_string(),
                ..Settings::default()
            };
            assert!(s.validate().is_ok(), "{good:?} should be accepted");
        }
        for bad in ["", "0.1", "0.1.0.0", "v0.1.0", "0..0", "a.b.c", "0.1.x"] {
            let s = Settings {
                version: bad.to_string(),
                ..Settings::default()
            };
            assert!(
                matches!(s.validate(), Err(SettingsError::InvalidVersion(_))),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn apply_patch_updates_only_present_fields() {
        let mut s = Settings::default();
        let patch: SettingsPatch = serde_json::from_value(json!({
            "sound": true,
            "retentionDays": 90,
            "version": "0.2.0"
        }))
        .unwrap();

        s.apply_patch(patch);
        assert!(s.sound);
        assert_eq!(s.retention_days, RetentionDays::Ninety);
        assert_eq!(s.version, "0.2.0");

        // Untouched fields keep their defaults.
        assert!(s.launch_at_login);
        assert_eq!(s.mode, TriggerMode::PushToTalk);
        assert_eq!(s.injection, InjectionMode::Type);
        assert_eq!(s.theme, Theme::Ink);
        assert_eq!(
            s.hotkey,
            Hotkey {
                mods: vec![HotkeyMod::Ctrl, HotkeyMod::Shift],
                key: "Space".into()
            }
        );
        assert!(s.validate().is_ok());
    }

    #[test]
    fn empty_patch_is_a_no_op() {
        let mut s = Settings::default();
        let before = s.clone();
        s.apply_patch(SettingsPatch::default());
        assert_eq!(s, before);
    }

    #[test]
    fn patch_deserialises_partial_and_ignores_unknown() {
        let patch: SettingsPatch = serde_json::from_str(
            r#"{ "theme": "ink", "hotkey": { "mods": ["alt"], "key": "F9" }, "future": 1 }"#,
        )
        .unwrap();
        assert_eq!(patch.theme, Some(Theme::Ink));
        assert_eq!(
            patch.hotkey,
            Some(Hotkey {
                mods: vec![HotkeyMod::Alt],
                key: "F9".into()
            })
        );
    }

    #[test]
    fn enums_serialise_as_ts_literals() {
        assert_eq!(
            serde_json::to_string(&TriggerMode::PushToTalk).unwrap(),
            "\"push-to-talk\""
        );
        assert_eq!(
            serde_json::to_string(&InjectionMode::Paste).unwrap(),
            "\"paste\""
        );
        assert_eq!(serde_json::to_string(&Theme::Paper).unwrap(), "\"paper\"");
        assert_eq!(
            serde_json::to_string(&Theme::System).unwrap(),
            "\"system\""
        );
        assert_eq!(serde_json::to_string(&Edition::Beta).unwrap(), "\"beta\"");
        assert_eq!(serde_json::to_string(&HotkeyMod::Win).unwrap(), "\"win\"");
    }

    #[test]
    fn default_trigger_is_caps_lock_push_to_talk() {
        let defaults = Settings::default();
        assert_eq!(defaults.mode, TriggerMode::PushToTalk);
        assert_eq!(defaults.ptt_key, "CapsLock");
    }

    #[test]
    fn legacy_toggle_file_still_deserialises() {
        // Settings files written by older builds must keep loading.
        let legacy: Settings = serde_json::from_str(
            &DEFAULTS_JSON.replace("\"push-to-talk\"", "\"toggle\""),
        )
        .unwrap();
        assert_eq!(legacy.mode, TriggerMode::Toggle);
    }
}
