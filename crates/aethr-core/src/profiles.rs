//! App profiles: the "context awareness" L0 layer (PLAN §5).
//!
//! A profile is *data*, not a code path. The foreground executable is mapped
//! to a [`ProfileId`], the profile's booleans become a
//! [`aethr_rules::RuleConfig`], and the same rules pipeline runs everywhere.
//!
//! Two invariants matter more than the table itself:
//!
//! * **G5 — context never surprises.** Unknown apps resolve to
//!   [`ProfileId::Generic`], never to a formatting-heavy profile. In
//!   particular, unknown must never map to [`ProfileId::Code`].
//! * **User overrides win.** A per-app override always beats the bundled
//!   table, and matching is case-insensitive on the executable basename.

use std::collections::BTreeMap;

use aethr_rules::{ProfileTag, RuleConfig};
use serde::{Deserialize, Serialize};

/// The active writing context, mirrored from `types.ts`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum ProfileId {
    Chat,
    Email,
    Prose,
    Code,
    Terminal,
    Search,
    /// Conservative fallback for anything we do not recognise.
    #[default]
    Generic,
}

impl ProfileId {
    /// All profiles in the order the settings UI displays them.
    pub const ALL: [ProfileId; 7] = [
        ProfileId::Chat,
        ProfileId::Email,
        ProfileId::Prose,
        ProfileId::Code,
        ProfileId::Terminal,
        ProfileId::Search,
        ProfileId::Generic,
    ];

    /// Stable identifier string (matches the serde representation).
    pub const fn as_str(self) -> &'static str {
        match self {
            ProfileId::Chat => "chat",
            ProfileId::Email => "email",
            ProfileId::Prose => "prose",
            ProfileId::Code => "code",
            ProfileId::Terminal => "terminal",
            ProfileId::Search => "search",
            ProfileId::Generic => "generic",
        }
    }
}

/// How much polish the cleanup applies. Mirrored from `types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    Formal,
    Casual,
    /// Serialises as `"very-casual"`.
    VeryCasual,
    Literal,
}

/// A complete profile: copy plus behaviour toggles.
///
/// Field names serialise as `camelCase` to match the TypeScript interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: ProfileId,
    pub label: String,
    pub blurb: String,
    pub apps: Vec<String>,
    pub tone: Tone,
    pub enabled: bool,
    pub auto_caps: bool,
    pub auto_punctuation: bool,
    pub number_conversion: bool,
    pub structural_commands: bool,
    pub code_conventions: bool,
    pub fillers: bool,
}

impl Profile {
    /// The seven bundled profiles, in settings-UI order.
    ///
    /// Copy and defaults are identical to `DEFAULT_PROFILES` in
    /// `src/lib/mock.ts`; keep the two in sync.
    pub fn bundled() -> Vec<Profile> {
        bundled()
    }

    /// Look up one bundled profile by id.
    pub fn bundled_one(id: ProfileId) -> Option<Profile> {
        bundled().into_iter().find(|p| p.id == id)
    }
}

/// The seven bundled profiles, in settings-UI order.
///
/// Copy and defaults are identical to `DEFAULT_PROFILES` in
/// `src/lib/mock.ts`; keep the two in sync.
pub fn bundled() -> Vec<Profile> {
    vec![
        Profile {
            id: ProfileId::Chat,
            label: "Chat".into(),
            blurb: "Casual, short, no paragraphs unless asked.".into(),
            apps: strings(["Slack", "Teams", "Discord", "WhatsApp"]),
            tone: Tone::Casual,
            enabled: true,
            auto_caps: true,
            auto_punctuation: true,
            number_conversion: true,
            structural_commands: false,
            code_conventions: false,
            fillers: true,
        },
        Profile {
            id: ProfileId::Email,
            label: "Email".into(),
            blurb: "Formal, full sentences, greeting capitalised.".into(),
            apps: strings(["Outlook", "Gmail", "Thunderbird"]),
            tone: Tone::Formal,
            enabled: true,
            auto_caps: true,
            auto_punctuation: true,
            number_conversion: true,
            structural_commands: true,
            code_conventions: false,
            fillers: true,
        },
        Profile {
            id: ProfileId::Prose,
            label: "Prose".into(),
            blurb: "Documents and notes. Paragraph commands on.".into(),
            apps: strings(["Word", "Obsidian", "Notion", "Google Docs"]),
            tone: Tone::Casual,
            enabled: true,
            auto_caps: true,
            auto_punctuation: true,
            number_conversion: true,
            structural_commands: true,
            code_conventions: false,
            fillers: true,
        },
        Profile {
            id: ProfileId::Code,
            label: "Code".into(),
            blurb: "Casing preserved. Spoken symbols become syntax.".into(),
            apps: strings(["VS Code", "JetBrains", "Zed", "Sublime Text"]),
            tone: Tone::Literal,
            enabled: true,
            auto_caps: false,
            auto_punctuation: false,
            number_conversion: false,
            structural_commands: true,
            code_conventions: true,
            fillers: true,
        },
        Profile {
            id: ProfileId::Terminal,
            label: "Terminal".into(),
            blurb: "Never auto-enters. Only \u{201c}execute\u{201d} presses Enter.".into(),
            apps: strings(["Windows Terminal", "PowerShell", "Command Prompt"]),
            tone: Tone::Literal,
            enabled: true,
            auto_caps: false,
            auto_punctuation: false,
            number_conversion: false,
            structural_commands: false,
            code_conventions: true,
            fillers: false,
        },
        Profile {
            id: ProfileId::Search,
            label: "Search".into(),
            blurb: "One line, no punctuation, no numbers.".into(),
            apps: strings(["Explorer", "Browser omnibox"]),
            tone: Tone::Literal,
            enabled: true,
            auto_caps: false,
            auto_punctuation: false,
            number_conversion: false,
            structural_commands: false,
            code_conventions: false,
            fillers: true,
        },
        Profile {
            id: ProfileId::Generic,
            label: "Generic".into(),
            blurb: "Everything else. Sensible defaults, never guesses.".into(),
            apps: Vec::new(),
            tone: Tone::Casual,
            enabled: true,
            auto_caps: true,
            auto_punctuation: true,
            number_conversion: true,
            structural_commands: true,
            code_conventions: false,
            fillers: true,
        },
    ]
}

fn strings<const N: usize>(items: [&str; N]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

/// Bundled executable table. Names are lowercase and have no `.exe` suffix.
///
/// Browsers are deliberately absent: `chrome.exe` / `msedge.exe` cannot tell
/// us whether the user is in the omnibox or a page, so they fall through to
/// [`ProfileId::Generic`] rather than guessing and silently reformatting.
const BUNDLED_APPS: &[(&str, ProfileId)] = &[
    // Chat
    ("slack", ProfileId::Chat),
    ("teams", ProfileId::Chat),
    ("ms-teams", ProfileId::Chat),
    ("discord", ProfileId::Chat),
    ("whatsapp", ProfileId::Chat),
    // Email
    ("outlook", ProfileId::Email),
    ("olk", ProfileId::Email),
    ("thunderbird", ProfileId::Email),
    // Prose
    ("winword", ProfileId::Prose),
    ("notion", ProfileId::Prose),
    ("obsidian", ProfileId::Prose),
    // Code
    ("code", ProfileId::Code),
    ("cursor", ProfileId::Code),
    ("zed", ProfileId::Code),
    ("sublime_text", ProfileId::Code),
    ("idea64", ProfileId::Code),
    ("pycharm64", ProfileId::Code),
    ("webstorm64", ProfileId::Code),
    ("clion64", ProfileId::Code),
    ("goland64", ProfileId::Code),
    ("rider64", ProfileId::Code),
    ("datagrip64", ProfileId::Code),
    ("rubymine64", ProfileId::Code),
    ("phpstorm64", ProfileId::Code),
    ("studio64", ProfileId::Code),
    // Terminal
    ("windowsterminal", ProfileId::Terminal),
    ("powershell", ProfileId::Terminal),
    ("pwsh", ProfileId::Terminal),
    ("cmd", ProfileId::Terminal),
    // Search
    ("explorer", ProfileId::Search),
];

/// Resolve a foreground executable path to a profile.
///
/// * Only the basename is considered; directories are ignored.
/// * Matching is case-insensitive and a trailing `.exe` is optional.
/// * `overrides` (user per-app choices) are checked before the bundled table.
///   Keys are treated the same way as paths: basename, lowercase, `.exe`
///   optional.
/// * Anything unrecognised resolves to [`ProfileId::Generic`] — never Code.
pub fn resolve(exe_path: &str, overrides: &BTreeMap<String, ProfileId>) -> ProfileId {
    let base = basename(exe_path);
    if base.is_empty() {
        return ProfileId::Generic;
    }

    // Exact-key hit first (the common, cheap case), then a normalised scan so
    // "Slack.EXE" and "C:\...\slack.exe" stored as override keys both work.
    if let Some(id) = overrides.get(&base) {
        return *id;
    }
    if let Some(id) = overrides
        .iter()
        .find(|(key, _)| basename(key) == base)
        .map(|(_, id)| *id)
    {
        return id;
    }

    BUNDLED_APPS
        .iter()
        .find(|(name, _)| *name == base)
        .map(|(_, id)| *id)
        .unwrap_or(ProfileId::Generic)
}

/// Map a profile onto the rules engine's per-profile configuration.
///
/// This is a pure projection: the profile owns the policy, the rules engine
/// owns the implementation. G6 is encoded in the bundled profiles
/// (`number_conversion == false` for Code, Terminal and Search).
pub fn to_rule_config(p: &Profile) -> RuleConfig {
    RuleConfig {
        profile: match p.id {
            ProfileId::Chat => ProfileTag::Chat,
            ProfileId::Email => ProfileTag::Email,
            ProfileId::Prose => ProfileTag::Prose,
            ProfileId::Code => ProfileTag::Code,
            ProfileId::Terminal => ProfileTag::Terminal,
            ProfileId::Search => ProfileTag::Search,
            ProfileId::Generic => ProfileTag::Generic,
        },
        auto_caps: p.auto_caps,
        auto_punctuation: p.auto_punctuation,
        number_conversion: p.number_conversion,
        structural_commands: p.structural_commands,
        code_conventions: p.code_conventions,
        strip_fillers: p.fillers,
    }
}

/// Lowercase executable basename with a trailing `.exe` removed.
fn basename(path: &str) -> String {
    // Windows paths, POSIX paths, and quoted paths all appear in the wild.
    let trimmed = path.trim().trim_matches(|c| c == '"' || c == '\'');
    let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    normalise_exe(file)
}

fn normalise_exe(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    if s.len() > 4 && s.ends_with(".exe") {
        s.truncate(s.len() - 4);
    }
    // A bare ".exe" is not a name.
    if s == ".exe" {
        s.clear();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_has_all_seven_in_order() {
        let profiles = Profile::bundled();
        assert_eq!(profiles.len(), 7);
        let ids: Vec<_> = profiles.iter().map(|p| p.id).collect();
        assert_eq!(ids, ProfileId::ALL);
    }

    #[test]
    fn bundled_copy_matches_mock_ts() {
        let profiles = Profile::bundled();
        let prose = &profiles[2];
        assert_eq!(prose.label, "Prose");
        assert_eq!(prose.blurb, "Documents and notes. Paragraph commands on.");
        assert_eq!(prose.apps, ["Word", "Obsidian", "Notion", "Google Docs"]);
        assert_eq!(prose.tone, Tone::Casual);

        let terminal = &profiles[4];
        assert_eq!(terminal.label, "Terminal");
        assert_eq!(
            terminal.blurb,
            "Never auto-enters. Only \u{201c}execute\u{201d} presses Enter."
        );
        assert!(!terminal.fillers);
        assert!(!terminal.structural_commands);
    }

    #[test]
    fn g6_number_conversion_off_in_literal_profiles() {
        for p in Profile::bundled() {
            let expects_numbers = !matches!(
                p.id,
                ProfileId::Code | ProfileId::Terminal | ProfileId::Search
            );
            assert_eq!(
                p.number_conversion, expects_numbers,
                "G6 violated for {:?}",
                p.id
            );
        }
    }

    #[test]
    fn resolve_is_case_insensitive() {
        let none = BTreeMap::new();
        assert_eq!(resolve("SLACK.EXE", &none), ProfileId::Chat);
        assert_eq!(resolve("Slack.exe", &none), ProfileId::Chat);
        assert_eq!(resolve("sLaCk", &none), ProfileId::Chat);
        assert_eq!(resolve("WINWORD.EXE", &none), ProfileId::Prose);
    }

    #[test]
    fn resolve_accepts_full_paths_and_optional_exe() {
        let none = BTreeMap::new();
        assert_eq!(
            resolve(r"C:\Program Files\Slack\slack.exe", &none),
            ProfileId::Chat
        );
        assert_eq!(
            resolve(r"C:\Program Files\Microsoft VS Code\Code.EXE", &none),
            ProfileId::Code
        );
        assert_eq!(resolve("/usr/bin/zed", &none), ProfileId::Code);
        assert_eq!(resolve("winword", &none), ProfileId::Prose);
    }

    #[test]
    fn resolve_bundled_table() {
        let none = BTreeMap::new();
        assert_eq!(resolve("ms-teams.exe", &none), ProfileId::Chat);
        assert_eq!(resolve("outlook.exe", &none), ProfileId::Email);
        assert_eq!(resolve("obsidian.exe", &none), ProfileId::Prose);
        assert_eq!(resolve("sublime_text.exe", &none), ProfileId::Code);
        assert_eq!(resolve("pycharm64.exe", &none), ProfileId::Code);
        assert_eq!(resolve("WindowsTerminal.exe", &none), ProfileId::Terminal);
        assert_eq!(resolve("powershell.exe", &none), ProfileId::Terminal);
        assert_eq!(resolve("cmd.exe", &none), ProfileId::Terminal);
        assert_eq!(resolve("explorer.exe", &none), ProfileId::Search);
    }

    #[test]
    fn browsers_resolve_to_generic_without_field_signals() {
        let none = BTreeMap::new();
        assert_eq!(resolve("chrome.exe", &none), ProfileId::Generic);
        assert_eq!(resolve("msedge.exe", &none), ProfileId::Generic);
        assert_eq!(resolve("firefox.exe", &none), ProfileId::Generic);
    }

    #[test]
    fn unknown_never_maps_to_code_g5() {
        let none = BTreeMap::new();
        for exe in [
            "notepad.exe",
            "steam.exe",
            "acrord32.exe",
            "excel.exe",
            "unknown",
            "",
            ".exe",
            r"C:\some\random\thing.exe",
        ] {
            assert_eq!(
                resolve(exe, &none),
                ProfileId::Generic,
                "unknown executable {exe:?} must fall back to Generic"
            );
        }
    }

    #[test]
    fn override_beats_bundled_table_case_insensitively() {
        let mut overrides = BTreeMap::new();
        overrides.insert("slack.exe".to_string(), ProfileId::Code);
        assert_eq!(
            resolve(r"C:\Users\me\AppData\Local\slack\Slack.EXE", &overrides),
            ProfileId::Code
        );

        // An unknown app can be promoted by the user too.
        let mut overrides = BTreeMap::new();
        overrides.insert("MyEditor".to_string(), ProfileId::Code);
        assert_eq!(
            resolve(r"C:\tools\myeditor.exe", &overrides),
            ProfileId::Code
        );

        // Full-path override keys are normalised to their basename.
        let mut overrides = BTreeMap::new();
        overrides.insert(
            r"C:\Program Files\Vendor\thing.exe".to_string(),
            ProfileId::Terminal,
        );
        assert_eq!(
            resolve(r"D:\other\THING.exe", &overrides),
            ProfileId::Terminal
        );
    }

    #[test]
    fn to_rule_config_maps_every_boolean() {
        for p in Profile::bundled() {
            let cfg = to_rule_config(&p);
            assert_eq!(cfg.auto_caps, p.auto_caps);
            assert_eq!(cfg.auto_punctuation, p.auto_punctuation);
            assert_eq!(cfg.number_conversion, p.number_conversion);
            assert_eq!(cfg.structural_commands, p.structural_commands);
            assert_eq!(cfg.code_conventions, p.code_conventions);
            assert_eq!(cfg.strip_fillers, p.fillers);
        }

        let terminal = Profile::bundled_one(ProfileId::Terminal).unwrap();
        let terminal_cfg = to_rule_config(&terminal);
        assert_eq!(terminal_cfg.profile, ProfileTag::Terminal);
        assert!(!terminal_cfg.structural_commands);
        assert!(terminal_cfg.code_conventions);

        let prose = Profile::bundled_one(ProfileId::Prose).unwrap();
        let prose_cfg = to_rule_config(&prose);
        assert_eq!(prose_cfg.profile, ProfileTag::Prose);
        assert!(prose_cfg.structural_commands);
        assert!(!prose_cfg.code_conventions);
    }

    #[test]
    fn profile_id_serde_is_snake_case() {
        assert_eq!(
            serde_json::to_string(&ProfileId::Generic).unwrap(),
            "\"generic\""
        );
        let parsed: ProfileId = serde_json::from_str("\"terminal\"").unwrap();
        assert_eq!(parsed, ProfileId::Terminal);
    }

    #[test]
    fn tone_serde_is_kebab_case() {
        assert_eq!(
            serde_json::to_string(&Tone::VeryCasual).unwrap(),
            "\"very-casual\""
        );
        let parsed: Tone = serde_json::from_str("\"literal\"").unwrap();
        assert_eq!(parsed, Tone::Literal);
    }

    #[test]
    fn profile_serde_uses_camel_case_and_round_trips() {
        let p = Profile::bundled_one(ProfileId::Code).unwrap();
        let value = serde_json::to_value(&p).unwrap();
        assert_eq!(value["autoCaps"], false);
        assert_eq!(value["structuralCommands"], true);
        assert!(value.get("auto_caps").is_none());

        let back: Profile = serde_json::from_value(value).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn empty_path_is_generic() {
        assert_eq!(resolve("", &BTreeMap::new()), ProfileId::Generic);
        assert_eq!(resolve("   ", &BTreeMap::new()), ProfileId::Generic);
        assert_eq!(resolve("\"\"", &BTreeMap::new()), ProfileId::Generic);
    }
}
