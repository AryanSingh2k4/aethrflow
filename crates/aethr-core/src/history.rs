//! Dictation history: the silent, local record of what was said (D7, PLAN §9).
//!
//! Privacy rules live here, not in the UI:
//!
//! * Text aimed at a password field is **never** recorded, for every profile
//!   (PLAN §5).
//! * Retention is a hard delete, not a flag. `0` means "keep forever" and is
//!   the only value that disables pruning; pinned entries always survive.
//! * [`JsonStore`] writes through a temporary file and renames it into place,
//!   so a crash mid-save cannot truncate the user's history.
//!
//! The store API is intentionally synchronous and infallible for in-memory
//! mutations; persistence errors are surfaced by [`JsonStore::save`]. The
//! platform layer decides *when* to save (after a dictation, on quit, on a
//! timer) so the hot path never blocks on disk.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use aethr_rules::{Fix, FixKind};
use serde::{Deserialize, Deserializer, Serialize};

use crate::profiles::ProfileId;

/// One stored dictation, mirrored from `types.ts`.
///
/// Serialised with `camelCase` keys. Note that `types.ts` names the cleaned
/// text `final` (not `finalText`), so this struct serialises it as `final` and
/// accepts `finalText` as a deserialisation alias for older/foreign files.
/// `words` is not stored: it is derivable from `final` via [`Dictation::words`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dictation {
    pub id: String,
    pub at: i64,
    pub raw: String,
    #[serde(rename = "final", alias = "finalText")]
    pub final_text: String,
    pub app: String,
    pub profile: ProfileId,
    pub duration_ms: u32,
    pub latency_ms: u32,
    /// `aethr-rules` derives `Serialize` only, so history owns the small
    /// deserialisation shim that maps the wire names back onto its types.
    #[serde(deserialize_with = "deserialize_fixes")]
    pub fixes: Vec<Fix>,
    /// Recogniser that produced this take ("whisper-cli", "powershell", ...).
    /// Optional so history written by older builds still loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
}

/// Mirror of `aethr_rules::FixKind` for deserialisation only.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireFixKind {
    Filler,
    Correction,
    Repetition,
    Number,
    Dictionary,
    Command,
    Punctuation,
}

impl From<WireFixKind> for FixKind {
    fn from(kind: WireFixKind) -> Self {
        match kind {
            WireFixKind::Filler => FixKind::Filler,
            WireFixKind::Correction => FixKind::Correction,
            WireFixKind::Repetition => FixKind::Repetition,
            WireFixKind::Number => FixKind::Number,
            WireFixKind::Dictionary => FixKind::Dictionary,
            WireFixKind::Command => FixKind::Command,
            WireFixKind::Punctuation => FixKind::Punctuation,
        }
    }
}

#[derive(Debug, Deserialize)]
struct WireFix {
    kind: WireFixKind,
    label: String,
    detail: String,
}

fn deserialize_fixes<'de, D>(deserializer: D) -> Result<Vec<Fix>, D::Error>
where
    D: Deserializer<'de>,
{
    let wire = Vec::<WireFix>::deserialize(deserializer)?;
    Ok(wire
        .into_iter()
        .map(|f| Fix {
            kind: f.kind.into(),
            label: f.label,
            detail: f.detail,
        })
        .collect())
}

impl Dictation {
    /// Word count of the final text, matching the `words` field the UI shows.
    ///
    /// Whitespace-delimited; empty text is zero words.
    pub fn words(&self) -> u32 {
        self.final_text.split_whitespace().count() as u32
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Storage abstraction. Implementations are synchronous and owned by the
/// platform layer; the core only needs to read and mutate a list.
pub trait Store {
    fn list(&self) -> Vec<Dictation>;
    fn add(&mut self, d: Dictation);
    /// Returns `true` if an entry with `id` existed and was removed.
    fn delete(&mut self, id: &str) -> bool;
    fn clear(&mut self);
    /// Returns `true` if an entry with `id` existed and its pin state changed.
    fn set_pinned(&mut self, id: &str, pinned: bool) -> bool;
}

/// Volatile store used by the preview/browser build and by tests.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryStore {
    items: Vec<Dictation>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            items: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Consume the store and return its entries.
    pub fn into_inner(self) -> Vec<Dictation> {
        self.items
    }
}

impl Store for MemoryStore {
    fn list(&self) -> Vec<Dictation> {
        self.items.clone()
    }

    fn add(&mut self, d: Dictation) {
        self.items.push(d);
    }

    fn delete(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.id != id);
        self.items.len() != before
    }

    fn clear(&mut self) {
        self.items.clear();
    }

    fn set_pinned(&mut self, id: &str, pinned: bool) -> bool {
        match self.items.iter_mut().find(|d| d.id == id) {
            Some(d) => {
                d.pinned = pinned;
                true
            }
            None => false,
        }
    }
}

/// Errors from loading or saving history.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("failed to read history at {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to write history at {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid history JSON at {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to encode history for {path}: {source}")]
    Encode {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

/// File-backed history. Loads once at [`JsonStore::open`], mutates in memory,
/// and writes atomically on [`JsonStore::save`].
#[derive(Debug, Clone)]
pub struct JsonStore {
    path: PathBuf,
    items: Vec<Dictation>,
}

impl JsonStore {
    /// Open (or create in memory) the store at `path`.
    ///
    /// A missing file is not an error: that is the first run. A present but
    /// unreadable/corrupt file *is* an error, so the caller can back it up
    /// rather than silently erasing data.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        let items = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|source| StoreError::Parse {
                path: path.clone(),
                source,
            })?,
            Err(source) if source.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(source) => {
                return Err(StoreError::Read {
                    path: path.clone(),
                    source,
                })
            }
        };
        Ok(Self { path, items })
    }

    /// Alias for [`JsonStore::open`].
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        Self::open(path)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Serialise to JSON and replace the file via a same-directory temp file
    /// plus rename. If anything fails the previous file is left intact.
    pub fn save(&self) -> Result<(), StoreError> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| StoreError::Write {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
        }

        let bytes =
            serde_json::to_vec_pretty(&self.items).map_err(|source| StoreError::Encode {
                path: self.path.clone(),
                source,
            })?;

        let mut tmp_os = self.path.clone().into_os_string();
        tmp_os.push(".tmp");
        let tmp = PathBuf::from(tmp_os);

        fs::write(&tmp, &bytes).map_err(|source| StoreError::Write {
            path: tmp.clone(),
            source,
        })?;

        // `fs::rename` replaces an existing destination on Windows and Unix.
        if let Err(source) = fs::rename(&tmp, &self.path) {
            // Best-effort cleanup; the original file is still untouched.
            let _ = fs::remove_file(&tmp);
            return Err(StoreError::Write {
                path: self.path.clone(),
                source,
            });
        }
        Ok(())
    }

    /// Add and persist in one step. The hot path should prefer `add` during a
    /// session and a debounced `save`.
    pub fn add_and_save(&mut self, d: Dictation) -> Result<(), StoreError> {
        self.add(d);
        self.save()
    }
}

impl Store for JsonStore {
    fn list(&self) -> Vec<Dictation> {
        self.items.clone()
    }

    fn add(&mut self, d: Dictation) {
        self.items.push(d);
    }

    fn delete(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.id != id);
        self.items.len() != before
    }

    fn clear(&mut self) {
        self.items.clear();
    }

    fn set_pinned(&mut self, id: &str, pinned: bool) -> bool {
        match self.items.iter_mut().find(|d| d.id == id) {
            Some(d) => {
                d.pinned = pinned;
                true
            }
            None => false,
        }
    }
}

/// Whether a dictation should be written to history.
///
/// A password target is **always** refused, regardless of profile (PLAN §5).
/// Every other target is recorded: history is local, encrypted at rest by the
/// OS profile boundary, and never transmitted (G4). The profile argument is
/// part of the contract so future policies (e.g. an enterprise "no history"
/// profile) can be added without changing call sites.
pub fn should_record(_profile: ProfileId, target_is_password: bool) -> bool {
    !target_is_password
}

/// Drop unpinned entries older than `retention_days`.
///
/// `0` keeps everything forever. Pinned entries are never pruned. The cutoff
/// is inclusive: an entry exactly `retention_days` old is kept.
pub fn prune(dictations: &mut Vec<Dictation>, now_ms: i64, retention_days: u16) {
    if retention_days == 0 {
        return;
    }
    let window_ms = i64::from(retention_days).saturating_mul(86_400_000);
    let cutoff = now_ms.saturating_sub(window_ms);
    dictations.retain(|d| d.pinned || d.at >= cutoff);
}

#[derive(Clone, Debug, Default, Serialize)]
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

/// The caller maps each instant to its local calendar day. Offsets can change
/// during the week, so dividing Unix timestamps by 24 hours is insufficient.
pub fn compute_stats(
    rows: &[Dictation],
    now_ms: i64,
    local_day: impl Fn(i64) -> Option<i32>,
) -> Stats {
    let Some(today) = local_day(now_ms) else {
        return Stats::default();
    };
    let mut stats = Stats::default();
    let mut active = std::collections::HashSet::new();
    let mut latency = 0u64;
    let mut count = 0u64;
    let mut weekly_fixes = 0u64;
    let mut speaking_ms = 0u64;
    for row in rows.iter().filter(|row| row.at <= now_ms) {
        let Some(day) = local_day(row.at) else {
            continue;
        };
        let age = today.saturating_sub(day);
        active.insert(age);
        let words = u64::from(row.words());
        let fixes = row.fixes.len() as u64;
        if age == 0 {
            stats.words_today += words;
        }
        if (0..7).contains(&age) {
            stats.words_week += words;
            weekly_fixes += fixes;
            speaking_ms += u64::from(row.duration_ms);
        }
        latency += u64::from(row.latency_ms);
        count += 1;
        stats.corrections_fixed += fixes;
    }

    // A morning check-in can count a streak ending yesterday.
    let mut age = i32::from(!active.contains(&0));
    while active.contains(&age) {
        stats.streak_days += 1;
        age += 1;
    }
    stats.avg_latency_ms = latency.checked_div(count).unwrap_or(0) as u32;
    let typing_ms = stats.words_week.saturating_mul(60_000) / TYPING_WPM;
    stats.time_saved_min = typing_ms.saturating_sub(speaking_ms) / 60_000;
    if stats.words_week > 0 {
        stats.acceptance_rate =
            stats.words_week.saturating_sub(weekly_fixes) as f64 / stats.words_week as f64;
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use aethr_rules::FixKind;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn fix() -> Fix {
        Fix {
            kind: FixKind::Filler,
            label: "1 filler".into(),
            detail: "\u{201c}um\u{201d}".into(),
        }
    }

    fn dictation(id: &str, at: i64) -> Dictation {
        Dictation {
            id: id.to_string(),
            at,
            raw: "um hello there".to_string(),
            final_text: "Hello there.".to_string(),
            app: "Slack".to_string(),
            profile: ProfileId::Chat,
            duration_ms: 1_500,
            latency_ms: 400,
            fixes: vec![fix()],
            engine: None,
            pinned: false,
        }
    }

    #[test]
    fn stats_use_local_days_and_minutes_after_speaking_time() {
        const DAY: i64 = 86_400_000;
        let local_day = |ms: i64| Some(((ms + 5 * 3_600_000) / DAY) as i32);
        let now = 10 * DAY + 20 * 3_600_000;
        let yesterday = Dictation {
            final_text: "word ".repeat(80),
            duration_ms: 60_000,
            ..dictation("last", now - 2 * 3_600_000)
        };
        let stats = compute_stats(
            &[
                dictation("old", now - 7 * DAY),
                yesterday,
                dictation("future", now + DAY),
            ],
            now,
            local_day,
        );
        assert_eq!(stats.words_today, 0);
        assert_eq!(stats.words_week, 80);
        assert_eq!(stats.streak_days, 1);
        assert_eq!(stats.time_saved_min, 1);
        assert_eq!(stats.acceptance_rate, 79.0 / 80.0);
        assert_eq!(stats.corrections_fixed, 2);
    }

    #[test]
    fn stats_handle_slow_dictation_duplicate_days_and_empty_history() {
        let day = |ms: i64| Some(ms as i32);
        let rows = [
            dictation("a", 2),
            dictation("b", 2),
            Dictation {
                duration_ms: 100_000,
                ..dictation("c", 1)
            },
        ];
        let stats = compute_stats(&rows, 2, day);
        assert_eq!(stats.time_saved_min, 0);
        assert_eq!(stats.words_today, 4);
        assert_eq!(stats.streak_days, 2);
        assert_eq!(compute_stats(&[], 2, day).avg_latency_ms, 0);
    }

    fn temp_path(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "aethr-core-test-{}-{tag}-{nanos}-{n}.json",
            std::process::id()
        ))
    }

    #[test]
    fn memory_store_crud() {
        let mut store = MemoryStore::new();
        assert!(store.is_empty());

        store.add(dictation("d-1", 100));
        store.add(dictation("d-2", 200));
        assert_eq!(store.len(), 2);
        assert_eq!(store.list().len(), 2);

        assert!(store.set_pinned("d-2", true));
        assert!(!store.set_pinned("missing", true));
        assert!(store.list()[1].pinned);

        assert!(store.delete("d-1"));
        assert!(!store.delete("d-1"));
        assert_eq!(store.len(), 1);

        store.clear();
        assert!(store.is_empty());
        assert!(store.list().is_empty());
    }

    #[test]
    fn dictation_json_uses_ts_field_names() {
        let d = dictation("d-1", 1_700_000_000_000);
        let value = serde_json::to_value(&d).unwrap();

        assert_eq!(value["final"], "Hello there.");
        assert!(value.get("finalText").is_none());
        assert!(value.get("final_text").is_none());
        assert_eq!(value["durationMs"], 1_500);
        assert_eq!(value["latencyMs"], 400);
        assert_eq!(value["profile"], "chat");
        assert_eq!(value["fixes"][0]["kind"], "filler");
        // `pinned: false` and an unknown engine are optional and omitted.
        assert!(value.get("pinned").is_none());
        assert!(value.get("engine").is_none());

        let back: Dictation = serde_json::from_value(value).unwrap();
        assert_eq!(back, d);

        let pinned = Dictation {
            pinned: true,
            ..dictation("d-2", 0)
        };
        let value = serde_json::to_value(&pinned).unwrap();
        assert_eq!(value["pinned"], true);
    }

    #[test]
    fn dictation_accepts_final_text_alias() {
        let json = r#"{
            "id": "d-1",
            "at": 1,
            "raw": "raw",
            "finalText": "Final.",
            "app": "Slack",
            "profile": "chat",
            "durationMs": 10,
            "latencyMs": 5,
            "fixes": []
        }"#;
        let d: Dictation = serde_json::from_str(json).unwrap();
        assert_eq!(d.final_text, "Final.");
        assert!(!d.pinned);
        assert!(d.engine.is_none());
    }

    #[test]
    fn dictation_keeps_the_recogniser_that_made_it() {
        let d = Dictation {
            engine: Some("whisper-cli".into()),
            ..dictation("d-1", 0)
        };
        let value = serde_json::to_value(&d).unwrap();
        assert_eq!(value["engine"], "whisper-cli");
        let back: Dictation = serde_json::from_value(value).unwrap();
        assert_eq!(back.engine.as_deref(), Some("whisper-cli"));
    }

    #[test]
    fn word_count_is_derived() {
        let d = dictation("d-1", 0);
        assert_eq!(d.words(), 2);
        let empty = Dictation {
            final_text: "  ".into(),
            ..dictation("d-2", 0)
        };
        assert_eq!(empty.words(), 0);
    }

    #[test]
    fn json_store_round_trips_atomically() {
        let path = temp_path("roundtrip");
        let _ = fs::remove_file(&path);

        {
            let mut store = JsonStore::open(&path).unwrap();
            assert!(store.is_empty());
            store.add(dictation("d-1", 100));
            store.add(dictation("d-2", 200));
            assert!(store.set_pinned("d-2", true));
            store.save().unwrap();
        }

        assert!(path.exists());
        let reopened = JsonStore::open(&path).unwrap();
        let items = reopened.list();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "d-1");
        assert!(items[1].pinned);

        // The temp file must not linger.
        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        assert!(!PathBuf::from(tmp).exists());

        fs::remove_file(&path).ok();
    }

    #[test]
    fn json_store_missing_file_is_empty_not_error() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);
        let store = JsonStore::open(&path).unwrap();
        assert!(store.is_empty());
    }

    #[test]
    fn json_store_reports_corrupt_file() {
        let path = temp_path("corrupt");
        fs::write(&path, b"{not json").unwrap();
        let err = JsonStore::open(&path).unwrap_err();
        assert!(matches!(err, StoreError::Parse { .. }));
        fs::remove_file(&path).ok();
    }

    #[test]
    fn should_record_never_records_password_fields() {
        for profile in ProfileId::ALL {
            assert!(!should_record(profile, true));
            assert!(should_record(profile, false));
        }
    }

    #[test]
    fn prune_removes_old_unpinned_but_keeps_pinned() {
        const DAY: i64 = 86_400_000;
        let now = 100 * DAY;

        let mut items = vec![
            dictation("old", now - 10 * DAY),
            dictation("edge", now - 7 * DAY),
            dictation("new", now - DAY),
            Dictation {
                pinned: true,
                ..dictation("pinned-old", now - 30 * DAY)
            },
        ];
        prune(&mut items, now, 7);

        let ids: Vec<_> = items.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["edge", "new", "pinned-old"]);
    }

    #[test]
    fn prune_zero_days_keeps_everything() {
        const DAY: i64 = 86_400_000;
        let mut items = vec![dictation("ancient", 0), dictation("new", 100 * DAY)];
        prune(&mut items, 100 * DAY, 0);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn prune_handles_negative_clock() {
        let mut items = vec![dictation("a", -100)];
        prune(&mut items, 0, 7);
        assert_eq!(items.len(), 1, "entries in the future are not pruned");
    }
}
