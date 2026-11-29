//! # aethr-rules — Tier 0 cleanup
//!
//! Deterministic, dependency-free text cleanup. This crate is the whole
//! reliability story: it must be fast (<1ms for an utterance), pure, and never
//! invent words.
//!
//! Contract lives in `PLAN.md` §4 / §8. Golden rules G1/G2/G6 are invariants
//! this crate is responsible for enforcing:
//!
//! * **G1 — never invent.** Every emitted word comes from the input, from a
//!   sanctioned format conversion (number/time/email/URL/identifier), or from
//!   the user's dictionary.
//! * **G2 — never destroy.** Only fillers, stutters, spoken command words and
//!   explicitly retracted spans may be deleted. When unsure, keep.
//! * **G6 — ambiguous transforms stay as spoken.** Number conversion is a
//!   per-profile toggle and is off in Code / Terminal / Search.
//!
//! The pipeline is a sequence of pure functions over a token stream. Tokens
//! remember their byte range in the *input* so the engine can report
//! [`Cleanup::retracted`] for the 0.2.0 diff guard.

#![forbid(unsafe_code)]
#![deny(clippy::todo)]

use serde::Serialize;
use std::ops::Range;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// The destination context. Profiles are data (a [`RuleConfig`]), never
/// separate code paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileTag {
    Chat,
    Email,
    Prose,
    Code,
    Terminal,
    Search,
    Generic,
}

/// Per-profile switches consumed by the single pipeline.
///
/// The bundled table follows `PLAN.md` §5. The important footguns:
///
/// * Code / Terminal / Search have `number_conversion: false` (G6).
/// * Code / Terminal have `auto_caps` and `auto_punctuation` off, so casing
///   and line structure the user spoke are preserved.
/// * Terminal has `structural_commands: false`; "new paragraph" is literal
///   text there, never a newline (a newline is Enter = execution).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleConfig {
    pub profile: ProfileTag,
    pub auto_caps: bool,
    pub auto_punctuation: bool,
    pub number_conversion: bool,
    pub structural_commands: bool,
    pub code_conventions: bool,
    pub strip_fillers: bool,
}

impl RuleConfig {
    /// Bundled profile defaults (`PLAN.md` §5).
    pub fn for_profile(profile: ProfileTag) -> Self {
        let (
            auto_caps,
            auto_punctuation,
            number_conversion,
            structural_commands,
            code_conventions,
            strip_fillers,
        ) = match profile {
            // Casual, fillers stripped, paragraphs only on command.
            ProfileTag::Chat => (true, true, true, true, false, true),
            // Formal, full sentences.
            ProfileTag::Email => (true, true, true, true, false, true),
            // Default rule set + paragraph commands.
            ProfileTag::Prose => (true, true, true, true, false, true),
            // Casing preserved; spoken casing/symbol conventions.
            ProfileTag::Code => (false, false, false, false, true, true),
            // Code-like, structural commands OFF, words pass through.
            ProfileTag::Terminal => (false, false, false, false, true, true),
            // Single line, no punctuation.
            ProfileTag::Search => (false, false, false, false, false, true),
            // Sensible defaults.
            ProfileTag::Generic => (true, true, true, true, false, true),
        };

        Self {
            profile,
            auto_caps,
            auto_punctuation,
            number_conversion,
            structural_commands,
            code_conventions,
            strip_fillers,
        }
    }
}

/// A category of edit the engine made. Serialised in snake_case.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    Filler,
    Correction,
    Repetition,
    Number,
    Dictionary,
    Command,
    Punctuation,
}

/// One human-readable edit report entry.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Fix {
    pub kind: FixKind,
    pub label: String,
    pub detail: String,
}

/// Result of a cleanup pass.
pub struct Cleanup {
    pub text: String,
    pub fixes: Vec<Fix>,
    /// Byte ranges of the *input* the engine judged retractable. The 0.2.0
    /// diff guard consumes this; 0.1.0 just reports it.
    pub retracted: Vec<Range<usize>>,
}

/// Clean a transcript with the default (empty) dictionary.
///
/// # Rule order
///
/// 1. normalise whitespace
/// 2. explicit retraction cues (`scratch that`, ...)
/// 3. non-cancel cues (`actually`, `wait`, ...)
/// 4. fillers (when `strip_fillers`)
/// 5. stutter collapse
/// 6. numbers / times / emails / URLs (when `number_conversion`)
/// 7. spoken punctuation commands (when `structural_commands`)
/// 8. spoken code conventions (when `code_conventions`)
/// 9. custom dictionary
/// 10. sentence cleanup (when `auto_caps` / `auto_punctuation`)
///
/// # Precedence (`period` / `dot` / `semicolon`)
///
/// `structural_commands` and `code_conventions` can both claim the same
/// spoken word. The resolution is deterministic: **if `code_conventions` is
/// on, symbol words win and rule 7 does not fire at all.** Code/Terminal want
/// `foo.bar`, not `foo.bar.`. If `structural_commands` is on and
/// `code_conventions` is off, rule 7 wins and `dot` is not a symbol word.
///
/// A further Terminal-specific guard: because a newline in a terminal is
/// Enter, if `structural_commands` is off and the utterance contains a
/// structural newline phrase (`new line` / `new paragraph`), the code-symbol
/// pass is skipped for the whole utterance so the text stays literal.
///
/// Never panics, never slices on a non-char boundary, and is deterministic.
pub fn clean(input: &str, cfg: &RuleConfig) -> Cleanup {
    clean_internal(input, cfg, &[])
}

/// Clean a transcript with a user dictionary.
///
/// Each entry is `(canonical_term, sounds_like_variants)`. Matching is
/// case-insensitive and whole-word (including multi-word entries). The
/// canonical form is emitted exactly as supplied.
///
/// Never panics. Dictionary entries are data: they cannot make the engine
/// invent arbitrary text, only rewrite a matched span to the user's spelling.
pub fn clean_with_dictionary(
    input: &str,
    cfg: &RuleConfig,
    dict: &[(String, Vec<String>)],
) -> Cleanup {
    clean_internal(input, cfg, dict)
}

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TK {
    Word,
    Punct {
        /// No space before this mark (it attaches to the previous token).
        tight_before: bool,
        /// No space after this mark (the next token attaches to it).
        tight_after: bool,
    },
    Newline,
}

#[derive(Clone, Debug)]
struct Tok {
    kind: TK,
    text: String,
    /// Byte range in the *original input*.
    src: Option<Range<usize>>,
}

impl Tok {
    fn word(text: impl Into<String>, src: Option<Range<usize>>) -> Self {
        Self {
            kind: TK::Word,
            text: text.into(),
            src,
        }
    }

    fn punct(
        text: impl Into<String>,
        tight_before: bool,
        tight_after: bool,
        src: Option<Range<usize>>,
    ) -> Self {
        Self {
            kind: TK::Punct {
                tight_before,
                tight_after,
            },
            text: text.into(),
            src,
        }
    }

    fn newline(src: Option<Range<usize>>) -> Self {
        Self {
            kind: TK::Newline,
            text: "\n".into(),
            src,
        }
    }

    fn is_word(&self) -> bool {
        matches!(self.kind, TK::Word)
    }

    fn is_newline(&self) -> bool {
        matches!(self.kind, TK::Newline)
    }

    fn is_punct(&self, mark: &str) -> bool {
        matches!(self.kind, TK::Punct { .. }) && self.text == mark
    }

    fn lower(&self) -> String {
        self.text.to_lowercase()
    }
}

#[derive(Default)]
struct Ctx {
    fixes: Vec<Fix>,
    retracted: Vec<Range<usize>>,
}

impl Ctx {
    fn fix(&mut self, kind: FixKind, label: &str, detail: impl Into<String>) {
        self.fixes.push(Fix {
            kind,
            label: label.to_string(),
            detail: short(&detail.into()),
        });
    }

    fn retract(&mut self, span: Option<Range<usize>>) {
        if let Some(r) = span {
            if r.start < r.end {
                self.retracted.push(r);
            }
        }
    }
}

fn short(s: &str) -> String {
    const MAX: usize = 48;
    if s.chars().count() <= MAX {
        return s.to_string();
    }
    let mut out: String = s.chars().take(MAX).collect();
    out.push('…');
    out
}

/// Tokenise without ever slicing inside a character.
///
/// Punctuation glue is derived from the input's own adjacency. Sentence
/// closers (`. , ; : ! ?`) always attach to the previous token; openers
/// (`( [ {`) always attach to the next; everything else keeps whether the
/// speaker/ASR put it tight against its neighbours (so `3.14`, `a=b` and
/// `email@host` survive).
fn tokenize(input: &str) -> Vec<Tok> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < chars.len() {
        let (byte, ch) = chars[i];

        if ch == '\n' {
            out.push(Tok::newline(Some(byte..byte + 1)));
            i += 1;
            continue;
        }
        if ch.is_whitespace() {
            // Spaces, tabs, CR, NBSP: normalised away. Newlines were handled.
            i += 1;
            continue;
        }

        if ch.is_alphanumeric() {
            let start = byte;
            let mut end = byte + ch.len_utf8();
            let mut text = String::new();
            text.push(ch);
            let mut j = i + 1;
            while j < chars.len() {
                let (b2, c2) = chars[j];
                if c2.is_alphanumeric() {
                    text.push(c2);
                    end = b2 + c2.len_utf8();
                    j += 1;
                } else if (c2 == '\'' || c2 == '\u{2019}')
                    && j + 1 < chars.len()
                    && chars[j + 1].1.is_alphanumeric()
                {
                    // Apostrophe inside a word: don't, it's, O'Brien.
                    text.push(c2);
                    end = b2 + c2.len_utf8();
                    j += 1;
                } else {
                    break;
                }
            }
            out.push(Tok::word(text, Some(start..end)));
            i = j;
            continue;
        }

        // A punctuation mark. Look at the actual neighbours in the input.
        let prev = if i > 0 { Some(chars[i - 1].1) } else { None };
        let next = if i + 1 < chars.len() {
            Some(chars[i + 1].1)
        } else {
            None
        };
        let (tight_before, tight_after) = punct_glue(ch, prev, next);
        out.push(Tok::punct(
            ch.to_string(),
            tight_before,
            tight_after,
            Some(byte..byte + ch.len_utf8()),
        ));
        i += 1;
    }

    out
}

fn punct_glue(ch: char, prev: Option<char>, next: Option<char>) -> (bool, bool) {
    let prev_tight = prev.map(|p| !p.is_whitespace()).unwrap_or(false);
    let next_tight = next.map(|p| !p.is_whitespace()).unwrap_or(false);

    match ch {
        // Closers keep the input's own adjacency. `cd ..` and `3.14` must
        // survive; normal ASR already glues `.` and `,` to words.
        '.' | ',' | ';' | ':' | '!' | '?' | '%' | ')' | ']' | '}' | '»' | '›' => {
            (prev_tight, next_tight)
        }
        // Openers: always hug the next token.
        '(' | '[' | '{' | '«' | '‹' => (prev_tight, true),
        // Curly quotes behave according to position.
        '\u{201C}' | '\u{2018}' => (prev_tight, true),
        '\u{201D}' | '\u{2019}' => (true, next_tight),
        // ASCII quote and apostrophe are ambiguous: preserve adjacency.
        '"' | '\'' => (prev_tight, next_tight),
        // Tight operators/identifiers keep the user's spacing; when spoken
        // through code conventions we create them tight-both explicitly.
        '-' | '_' | '/' | '\\' | '@' | '#' | '&' | '+' | '*' | '=' | '~' | '|' | '^' | '$' => {
            (prev_tight, next_tight)
        }
        // Everything else (emoji, CJK punctuation, RTL marks, unknown): honour
        // the input's adjacency rather than guessing.
        _ => (prev_tight, next_tight),
    }
}

/// Render tokens with canonical spacing. Never panics and never trims inside
/// a word.
fn render(toks: &[Tok]) -> String {
    let mut out = String::new();
    let mut prev_tight_after = true;

    for tok in toks {
        match tok.kind {
            TK::Newline => {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push('\n');
                prev_tight_after = true;
            }
            TK::Word => {
                if !out.is_empty() && !prev_tight_after && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push_str(&tok.text);
                prev_tight_after = false;
            }
            TK::Punct {
                tight_before,
                tight_after,
            } => {
                if !tight_before && !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push_str(&tok.text);
                prev_tight_after = tight_after;
            }
        }
    }

    out
}

fn is_clause_start(toks: &[Tok], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    match toks[i - 1].kind {
        TK::Newline => true,
        TK::Punct { .. } => matches!(toks[i - 1].text.as_str(), "." | "!" | "?" | "," | ";" | ":"),
        TK::Word => false,
    }
}

fn span_of(toks: &[Tok], start: usize, end: usize) -> Option<Range<usize>> {
    let mut lo: Option<usize> = None;
    let mut hi: Option<usize> = None;
    for t in toks.get(start..end)? {
        if let Some(r) = &t.src {
            lo = Some(lo.map_or(r.start, |v| v.min(r.start)));
            hi = Some(hi.map_or(r.end, |v| v.max(r.end)));
        }
    }
    lo.zip(hi).map(|(a, b)| a..b)
}

fn remove_span(
    toks: &mut Vec<Tok>,
    start: usize,
    end: usize,
    ctx: &mut Ctx,
) -> Option<Range<usize>> {
    if start >= end || end > toks.len() {
        return None;
    }
    let span = span_of(toks, start, end);
    ctx.retract(span.clone());
    toks.drain(start..end);
    span
}

// ---------------------------------------------------------------------------
// 1. Normalise
// ---------------------------------------------------------------------------

/// Whitespace only: drop space/tab/CR runs, trim leading/trailing blank
/// newlines. Word content is untouched.
fn normalise(mut toks: Vec<Tok>) -> Vec<Tok> {
    let mut start = 0usize;
    while start < toks.len() && toks[start].is_newline() {
        start += 1;
    }
    let mut end = toks.len();
    while end > start && toks[end - 1].is_newline() {
        end -= 1;
    }
    if end < toks.len() {
        toks.truncate(end);
    }
    if start > 0 {
        toks.drain(..start);
    }
    toks
}

// ---------------------------------------------------------------------------
// 2. Explicit retraction
// ---------------------------------------------------------------------------

const CANCEL_CUES: &[&[&str]] = &[
    &["scratch", "that"],
    &["never", "mind", "that"],
    &["forget", "that"],
    &["strike", "that"],
];

fn words_match(toks: &[Tok], start: usize, words: &[&str]) -> bool {
    if start + words.len() > toks.len() {
        return false;
    }
    for (k, w) in words.iter().enumerate() {
        let t = &toks[start + k];
        if !t.is_word() || t.lower() != *w {
            return false;
        }
    }
    true
}

/// Explicit cancel cues delete from **utterance start** through the cue.
///
/// Must never delete a cue-shaped phrase that is part of normal speech: the
/// words must be consecutive whole word tokens, and only the exact cues above
/// are recognised. A comma or full stop immediately after the cue is consumed
/// with it.
fn apply_retraction(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    // Every cue deletes from the utterance start, so the *last* cue decides the
    // surviving text. Find it in one pass (O(n)) and delete the prefix once.
    let mut last_end = 0usize;
    let mut labels: Vec<&'static str> = Vec::new();

    for i in 0..toks.len() {
        for cue in CANCEL_CUES {
            if words_match(toks, i, cue) {
                let mut end = i + cue.len();
                // Consume a trailing comma or period that belonged to the cue.
                while end < toks.len() && (toks[end].is_punct(",") || toks[end].is_punct(".")) {
                    end += 1;
                }
                last_end = last_end.max(end);
                labels.push(cue[0]);
            }
        }
    }

    if last_end == 0 {
        return;
    }

    // Delete from utterance start (byte 0) through the cue + punctuation.
    if let Some(mut r) = remove_span(toks, 0, last_end, ctx) {
        r.start = 0;
        ctx.retract(Some(r));
    }
    for label in labels {
        ctx.fix(FixKind::Correction, "retraction", label);
    }
}

// ---------------------------------------------------------------------------
// 3. Non-cancel cues
// ---------------------------------------------------------------------------

const WAIT_COMPLEMENTS: &[&str] = &[
    "for", "until", "till", "on", "up", "here", "there", "a", "an", "the", "your", "my",
];

const I_MEAN_COMPLEMENTS: &[&str] = &[
    "it",
    "that",
    "this",
    "them",
    "him",
    "her",
    "me",
    "you",
    "us",
    "business",
    "nothing",
    "something",
    "what",
    "well",
    "no",
    "yes",
];

fn next_is_comma(toks: &[Tok], i: usize) -> bool {
    toks.get(i).map(|t| t.is_punct(",")).unwrap_or(false)
}

fn prev_is_comma(toks: &[Tok], i: usize) -> bool {
    i > 0 && toks[i - 1].is_punct(",")
}

/// Non-cancel cues keep both clauses and remove only the cue word(s).
///
/// Must never destroy a real verb phrase: `wait for me`, `I mean it`,
/// `sorry for the delay` all survive because the cue is only claimed at a
/// clause edge with comma evidence (or, for `wait`, when it is not followed by
/// a complement).
fn apply_non_cancel_cues(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }

        let lower = toks[i].lower();
        let mut claim: Option<(usize, usize, &'static str)> = None; // (end, words, label)

        match lower.as_str() {
            "actually" => {
                let at_start = is_clause_start(toks, i);
                if (next_is_comma(toks, i + 1) || prev_is_comma(toks, i))
                    && (at_start || prev_is_comma(toks, i) || next_is_comma(toks, i + 1))
                {
                    claim = Some((i + 1, 1, "actually"));
                }
            }
            "wait" => {
                let edge = is_clause_start(toks, i)
                    || prev_is_comma(toks, i)
                    || next_is_comma(toks, i + 1);
                let complement = toks
                    .get(i + 1)
                    .filter(|t| t.is_word())
                    .map(|t| WAIT_COMPLEMENTS.contains(&t.lower().as_str()))
                    .unwrap_or(false);
                if edge && !complement {
                    claim = Some((i + 1, 1, "wait"));
                }
            }
            "sorry" => {
                if next_is_comma(toks, i + 1) {
                    claim = Some((i + 1, 1, "sorry"));
                }
            }
            "no" => {
                if words_match(toks, i, &["no", "sorry"]) {
                    let edge = is_clause_start(toks, i) || prev_is_comma(toks, i);
                    let following_ok = match toks.get(i + 2) {
                        None => true,
                        Some(t) => t.is_word() || t.is_punct(",") || t.is_punct("."),
                    };
                    if edge && following_ok {
                        claim = Some((i + 2, 2, "no sorry"));
                    }
                }
            }
            "i" if words_match(toks, i, &["i", "mean"]) => {
                let complement = toks
                    .get(i + 2)
                    .filter(|t| t.is_word())
                    .map(|t| I_MEAN_COMPLEMENTS.contains(&t.lower().as_str()))
                    .unwrap_or(false);
                let at_start = is_clause_start(toks, i);
                if !complement
                    && (next_is_comma(toks, i + 2) || prev_is_comma(toks, i))
                    && !(at_start && !next_is_comma(toks, i + 2))
                {
                    claim = Some((i + 2, 2, "i mean"));
                }
            }
            _ => {}
        }

        let Some((word_end, _words, label)) = claim else {
            i += 1;
            continue;
        };

        let mut end = word_end;
        if prev_is_comma(toks, i) {
            // Keep the comma before the cue; consume a comma after it.
            if next_is_comma(toks, end) {
                end += 1;
            }
        } else if i == 0 && next_is_comma(toks, end) {
            // Leading cue: consume its comma.
            end += 1;
        }

        remove_span(toks, i, end, ctx);
        cleanup_double_punctuation(toks);
        ctx.fix(FixKind::Correction, "cue", label);
        // Do not advance: the next token may be another cue.
    }
}

/// After a deletion, two commas can end up adjacent, or a comma can sit next
/// to a full stop. Keep exactly one sensible separator.
fn cleanup_double_punctuation(toks: &mut Vec<Tok>) {
    let mut i = 0usize;
    while i + 1 < toks.len() {
        let a = &toks[i];
        let b = &toks[i + 1];
        if matches!(a.kind, TK::Punct { .. }) && matches!(b.kind, TK::Punct { .. }) {
            let pair = (a.text.as_str(), b.text.as_str());
            if matches!(pair, (",", ",") | (";", ";") | (",", ";") | (";", ",")) {
                toks.remove(i);
                continue;
            }
            if matches!(pair, (",", ".") | (",", "!") | (",", "?")) {
                toks.remove(i);
                continue;
            }
        }
        i += 1;
    }
}

// ---------------------------------------------------------------------------
// 4. Fillers
// ---------------------------------------------------------------------------

const HESITATIONS: &[&str] = &["um", "uh", "erm", "hmm"];
const MULTI_FILLERS: &[&[&str]] = &[&["you", "know"], &["sort", "of"], &["kind", "of"]];

const VERB_COMPLEMENTS: &[&str] = &[
    // Verb complements: "sort of works" keeps.
    "works", "work", "worked", "working", "seems", "seemed", "looks", "looked", "feels", "felt",
    "sounds", "sounded", "is", "was", "are", "were", "gets", "got", "makes", "made", "does", "did",
    "can", "could", "would", "should", "acts", "runs", "helps", "like",
    // Real objects: "you know the answer" must survive.
    "the", "a", "an", "this", "that", "these", "those", "it", "them", "him", "her", "me", "you",
    "us", "what", "how", "why", "when", "where", "who", "which", "my", "your", "his", "our",
    "their", "its",
];

/// Fillers. Only runs when `strip_fillers`.
///
/// Hesitation sounds (`um`, `uh`, `erm`, `hmm`) are never semantic, so they are
/// removed wherever they stand alone. Multi-word fillers (`you know`, `sort
/// of`, `kind of`) are only removed at a clause edge, and `sort of / kind of`
/// are kept when the next word is a verb complement (`sort of works`). `like`
/// is deliberately not a filler: mid-clause it is semantic.
fn apply_fillers(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }
        let lower = toks[i].lower();

        if HESITATIONS.contains(&lower.as_str()) {
            let mut end = i + 1;
            // A comma that belonged to the hesitation (leading or trailing).
            if i == 0 && next_is_comma(toks, end) {
                end += 1;
            }
            remove_span(toks, i, end, ctx);
            cleanup_double_punctuation(toks);
            ctx.fix(FixKind::Filler, "filler", lower);
            continue;
        }

        let mut matched: Option<usize> = None;
        for phrase in MULTI_FILLERS {
            if words_match(toks, i, phrase) {
                matched = Some(phrase.len());
                break;
            }
        }
        if let Some(len) = matched {
            let edge = is_clause_start(toks, i)
                || toks
                    .get(i + len)
                    .map(|t| t.is_punct(",") || t.is_punct("."))
                    .unwrap_or(false);
            let complement = toks
                .get(i + len)
                .filter(|t| t.is_word())
                .map(|t| VERB_COMPLEMENTS.contains(&t.lower().as_str()))
                .unwrap_or(false);

            if edge && !complement {
                let mut end = i + len;
                if i == 0 && next_is_comma(toks, end) {
                    end += 1;
                }
                remove_span(toks, i, end, ctx);
                cleanup_double_punctuation(toks);
                ctx.fix(FixKind::Filler, "filler", lower);
                continue;
            }
        }

        i += 1;
    }
}

// ---------------------------------------------------------------------------
// 5. Stutters
// ---------------------------------------------------------------------------

/// Function words that are safe to collapse when repeated adjacently even
/// mid-clause. Grammatical doubles such as `had had` and `that that` are
/// deliberately excluded.
const STUTTER_WORDS: &[&str] = &[
    "i", "we", "you", "he", "she", "it", "they", "me", "my", "our", "your", "their", "his", "her",
    "its", "us", "them", "the", "a", "an", "this", "these", "those", "is", "was", "are", "were",
    "am", "be", "been", "being", "do", "does", "did", "have", "has", "can", "could", "will",
    "would", "should", "shall", "may", "might", "must", "and", "but", "so", "because", "if",
    "when", "while", "for", "to", "of", "in", "on", "at", "with", "from", "as",
];

/// A two-word stutter is only collapsed when it looks like a false start
/// (pronoun/determiner + auxiliary): `we should we should`, not
/// `hello world hello world`, which is real content.
const STUTTER_PAIR_SECOND: &[&str] = &[
    "is", "are", "was", "were", "am", "be", "been", "do", "does", "did", "have", "has", "had",
    "can", "could", "will", "would", "should", "shall", "may", "might", "must", "to", "of", "in",
    "on", "at", "the", "a", "an", "and", "but", "so",
];

/// Collapse repeated 1–2 word sequences at a clause edge, plus repeated common
/// function words anywhere (`I I think`, `we we should`).
///
/// Must never collapse across punctuation or a newline, and must keep
/// emphatic pairs the speaker separated (`very, very` — the comma splits the
/// tokens, so they are not adjacent). When in doubt, keep.
fn apply_stutters(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }

        // Repeated two-word sequence at the start of a clause.
        if is_clause_start(toks, i)
            && i + 3 < toks.len()
            && toks[i].is_word()
            && toks[i + 1].is_word()
            && toks[i + 2].is_word()
            && toks[i + 3].is_word()
            && toks[i].lower() == toks[i + 2].lower()
            && toks[i + 1].lower() == toks[i + 3].lower()
            && (STUTTER_WORDS.contains(&toks[i].lower().as_str())
                || STUTTER_PAIR_SECOND.contains(&toks[i].lower().as_str()))
            && STUTTER_PAIR_SECOND.contains(&toks[i + 1].lower().as_str())
        {
            let detail = format!("{} {}", toks[i].text, toks[i + 1].text);
            remove_span(toks, i + 2, i + 4, ctx);
            ctx.fix(FixKind::Repetition, "stutter", detail);
            continue;
        }

        // Single word repeated. Safe everywhere for function words; safe at a
        // clause edge for any word (the plan's "the the" case).
        if i + 1 < toks.len() && toks[i].is_word() && toks[i + 1].is_word() {
            let a = toks[i].lower();
            let b = toks[i + 1].lower();
            // Only function words: "I I", "the the", "we we". Arbitrary
            // repeated content ("slash slash", "very very") is kept — it is
            // either emphatic or meaningful, and keeping it is idempotent.
            if a == b && STUTTER_WORDS.contains(&a.as_str()) {
                let detail = toks[i].text.clone();
                remove_span(toks, i + 1, i + 2, ctx);
                ctx.fix(FixKind::Repetition, "stutter", detail);
                continue;
            }
        }

        i += 1;
    }
}

// ---------------------------------------------------------------------------
// 6. Numbers, times, emails, URLs
// ---------------------------------------------------------------------------

fn small_value(w: &str) -> Option<u64> {
    Some(match w {
        "zero" | "oh" => 0,
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        _ => return None,
    })
}

fn tens_value(w: &str) -> Option<u64> {
    Some(match w {
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

fn scale_value(w: &str) -> Option<u64> {
    Some(match w {
        "hundred" => 100,
        "thousand" => 1_000,
        "million" => 1_000_000,
        "billion" => 1_000_000_000,
        _ => return None,
    })
}

fn is_number_word(w: &str) -> bool {
    small_value(w).is_some() || tens_value(w).is_some()
}

fn is_number_token(w: &str) -> bool {
    is_number_word(w) || scale_value(w).is_some()
}

fn parse_small(words: &[&str], i: usize) -> Option<(u64, usize)> {
    let w = *words.get(i)?;
    if let Some(t) = tens_value(w) {
        if let Some(u) = words.get(i + 1).and_then(|n| small_value(n)) {
            if (1..=9).contains(&u) {
                return Some((t + u, i + 2));
            }
        }
        return Some((t, i + 1));
    }
    small_value(w).map(|v| (v, i + 1))
}

fn parse_group(words: &[&str], i: usize) -> Option<(u64, usize)> {
    let (mut value, mut j) = parse_small(words, i)?;
    if words.get(j) == Some(&"hundred") {
        value = value.saturating_mul(100);
        j += 1;
        if words.get(j) == Some(&"and") && parse_small(words, j + 1).is_some() {
            j += 1;
        }
        if let Some((rest, k)) = parse_small(words, j) {
            if rest < 100 {
                value = value.saturating_add(rest);
                j = k;
            }
        }
    }
    Some((value, j))
}

/// Parse a complete run of number words. Returns `None` for non-numeric or
/// ambiguous runs (`five six`, `twenty thirty`) rather than inventing a value.
fn parse_number_words(words: &[&str]) -> Option<u64> {
    if words.is_empty() {
        return None;
    }
    let mut total = 0u64;
    let mut i = 0usize;
    let mut groups = 0usize;

    while i < words.len() {
        let (group, j) = parse_group(words, i)?;
        groups += 1;
        if let Some(scale) = words.get(j).and_then(|w| scale_value(w)) {
            total = total.saturating_add(group.max(1).saturating_mul(scale));
            i = j + 1;
            continue;
        }
        total = total.saturating_add(group);
        i = j;
        if i != words.len() {
            // Leftover unparsed number words: reject rather than mis-total.
            return None;
        }
    }

    if groups == 0 {
        None
    } else {
        Some(total)
    }
}

fn format_number(v: u64) -> String {
    let s = v.to_string();
    let len = s.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn word_at(toks: &[Tok], i: usize) -> Option<String> {
    toks.get(i).filter(|t| t.is_word()).map(|t| t.lower())
}

/// Convert a time starting at `i`: returns `(hour, minute, pm?, end_index)`.
fn parse_time_at(toks: &[Tok], i: usize) -> Option<(u64, u64, Option<bool>, usize)> {
    let hour = word_at(toks, i).and_then(|w| small_value(&w))?;
    if hour > 12 {
        return None;
    }
    let minute_word = word_at(toks, i + 1)?;

    let (minute, mut j) = if minute_word == "o" || minute_word == "oh" {
        let unit = word_at(toks, i + 2).and_then(|w| small_value(&w))?;
        if unit > 9 {
            return None;
        }
        (unit, i + 3)
    } else if let Some(tens) = tens_value(&minute_word) {
        if let Some(unit) = word_at(toks, i + 2).and_then(|w| small_value(&w)) {
            if (1..=9).contains(&unit) {
                (tens + unit, i + 3)
            } else {
                (tens, i + 2)
            }
        } else {
            (tens, i + 2)
        }
    } else if let Some(v) = small_value(&minute_word) {
        if (10..60).contains(&v) {
            (v, i + 2)
        } else {
            return None;
        }
    } else if minute_word == "o'clock" || minute_word == "oclock" {
        (0, i + 2)
    } else {
        return None;
    };

    if minute >= 60 {
        return None;
    }

    let mut meridiem = None;
    if let Some(w) = word_at(toks, j) {
        if w == "am" || w == "a" {
            if w == "a" {
                if word_at(toks, j + 1).as_deref() == Some("m") {
                    meridiem = Some(false);
                    j += 2;
                }
            } else {
                meridiem = Some(false);
                j += 1;
            }
        } else if w == "pm" || w == "p" {
            if w == "p" {
                if word_at(toks, j + 1).as_deref() == Some("m") {
                    meridiem = Some(true);
                    j += 2;
                }
            } else {
                meridiem = Some(true);
                j += 1;
            }
        }
    }

    Some((hour, minute, meridiem, j))
}

const TLDS: &[&str] = &[
    "com", "org", "net", "io", "dev", "co", "ai", "app", "me", "info", "edu", "gov", "uk", "us",
    "de", "fr", "ca", "au", "in",
];

const URL_STOPWORDS: &[&str] = &[
    "the", "a", "an", "this", "that", "these", "those", "my", "your", "his", "her", "its", "our",
    "their", "i", "you", "we", "they", "he", "she", "it", "and", "or", "but", "is", "are", "was",
    "were", "be", "been", "of", "to", "in", "on", "at", "for", "with", "from", "as", "by", "so",
    "if", "then", "than", "not", "no", "yes", "do", "does", "did", "can", "could", "will", "would",
    "should", "may", "might", "must", "have", "has", "had", "about", "into", "over", "under",
    "more", "most", "less", "least", "some", "any", "all", "both", "each", "every",
];

/// Try to read an email address `word (dot word)* at word (dot word)+` at `i`.
fn parse_email_at(toks: &[Tok], i: usize) -> Option<(String, usize)> {
    if !toks.get(i).map(|t| t.is_word()).unwrap_or(false) {
        return None;
    }
    let mut parts: Vec<String> = vec![toks[i].lower()];
    let mut j = i + 1;

    // Local part: word (dot word)*
    while word_at(toks, j).as_deref() == Some("dot") {
        let next = word_at(toks, j + 1)?;
        parts.push(".".into());
        parts.push(next);
        j += 2;
    }

    if word_at(toks, j).as_deref() != Some("at") {
        return None;
    }
    j += 1;

    // Domain: word (dot word)+, ending in a known TLD.
    let mut domain: Vec<String> = vec![word_at(toks, j)?];
    j += 1;
    while word_at(toks, j).as_deref() == Some("dot") {
        let next = word_at(toks, j + 1)?;
        domain.push(".".into());
        domain.push(next);
        j += 2;
    }

    if domain.len() < 3 || !TLDS.contains(&domain.last()?.as_str()) {
        return None;
    }

    let mut out: String = parts.concat();
    out.push('@');
    out.push_str(&domain.concat());
    Some((out, j))
}

/// Try to read a URL `word (dot word)+` at `i`.
fn parse_url_at(toks: &[Tok], i: usize) -> Option<(String, usize)> {
    let first = word_at(toks, i)?;
    if URL_STOPWORDS.contains(&first.as_str()) && first != "www" {
        return None;
    }
    let mut parts = vec![first.clone()];
    let mut j = i + 1;
    while word_at(toks, j).as_deref() == Some("dot") {
        let next = word_at(toks, j + 1)?;
        parts.push(".".into());
        parts.push(next);
        j += 2;
    }
    // Need at least one dot and a known TLD at the end.
    if parts.len() < 3 || !TLDS.contains(&parts.last()?.as_str()) {
        return None;
    }
    let out: String = parts.concat();
    Some((out, j))
}

/// Numbers, times, emails and URLs. Only runs when `number_conversion`.
///
/// Must never guess: ambiguous number words (`five six`) are left alone, a
/// bare single number word stays spoken, and domain/address recognition
/// requires the full `word at word dot tld` (or `word dot tld`) shape.
fn apply_numbers(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }

        // Email first: it contains an `at` that must not be read as anything else.
        if let Some((email, end)) = parse_email_at(toks, i) {
            let span = span_of(toks, i, end);
            ctx.retract(span.clone());
            let tok = Tok::word(email.clone(), span);
            toks.splice(i..end, std::iter::once(tok));
            ctx.fix(FixKind::Number, "email", email);
            i += 1;
            continue;
        }

        // URL (`aethr dot com`).
        if let Some((url, end)) = parse_url_at(toks, i) {
            let span = span_of(toks, i, end);
            ctx.retract(span.clone());
            let tok = Tok::word(url.clone(), span);
            toks.splice(i..end, std::iter::once(tok));
            ctx.fix(FixKind::Number, "url", url);
            i += 1;
            continue;
        }

        // Time.
        if let Some((hour, minute, meridiem, end)) = parse_time_at(toks, i) {
            let span = span_of(toks, i, end);
            let text = match meridiem {
                Some(true) => format!("{hour}:{minute:02} PM"),
                Some(false) => format!("{hour}:{minute:02} AM"),
                None => format!("{hour}:{minute:02}"),
            };
            ctx.retract(span.clone());
            let tok = Tok::word(text.clone(), span);
            toks.splice(i..end, std::iter::once(tok));
            ctx.fix(FixKind::Number, "time", text);
            i += 1;
            continue;
        }

        // Cardinal number run.
        let mut end = i;
        let mut words: Vec<String> = Vec::new();
        while end < toks.len() && toks[end].is_word() {
            let w = toks[end].lower();
            if is_number_token(&w) || (w == "and" && !words.is_empty()) {
                words.push(w);
                end += 1;
            } else {
                break;
            }
        }
        // Trim a trailing `and`, which cannot end a number.
        while words.last().map(|w| w.as_str()) == Some("and") {
            words.pop();
            end -= 1;
        }
        let numeric_count = words.iter().filter(|w| is_number_token(w)).count();
        let word_refs: Vec<&str> = words.iter().map(|w| w.as_str()).collect();
        if numeric_count >= 2 {
            if let Some(value) = parse_number_words(&word_refs) {
                let text = format_number(value);
                let span = span_of(toks, i, end);
                ctx.retract(span.clone());
                let tok = Tok::word(text.clone(), span);
                toks.splice(i..end, std::iter::once(tok));
                ctx.fix(FixKind::Number, "number", text);
                i += 1;
                continue;
            }
        }

        i += 1;
    }
}

// ---------------------------------------------------------------------------
// 7. Structural commands
// ---------------------------------------------------------------------------

const STRUCTURAL_PHRASES: &[&[&str]] = &[
    &["new", "paragraph"],
    &["new", "line"],
    &["question", "mark"],
    &["exclamation", "mark"],
    &["open", "paren"],
    &["close", "paren"],
    &["in", "quotes"],
    &["quote"],
    &["unquote"],
    &["period"],
    &["comma"],
    &["colon"],
    &["semicolon"],
];

fn capitalise_first(text: &mut String) {
    if let Some((idx, ch)) = text.char_indices().find(|(_, c)| c.is_alphabetic()) {
        if ch.is_lowercase() {
            let up: String = ch.to_uppercase().collect();
            text.replace_range(idx..idx + ch.len_utf8(), &up);
        }
    }
}

fn capitalise_next_word(toks: &mut [Tok], mut i: usize) {
    while i < toks.len() {
        match toks[i].kind {
            TK::Newline => return,
            TK::Word => {
                capitalise_first(&mut toks[i].text);
                return;
            }
            TK::Punct { .. } => i += 1,
        }
    }
}

/// Spoken punctuation and structure. Only runs when `structural_commands` is
/// on *and* `code_conventions` is off (code symbols win otherwise).
///
/// Must never fire in Terminal/Search-style configs: a spoken "new paragraph"
/// there would be Enter, i.e. execution.
fn apply_structural_commands(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }

        // Longest phrases first.
        let phrase_len = STRUCTURAL_PHRASES
            .iter()
            .find(|p| words_match(toks, i, p))
            .map(|p| p.len());

        let Some(len) = phrase_len else {
            i += 1;
            continue;
        };

        // `quote` needs a matching `unquote`; without one, keep the word (G2).
        if words_match(toks, i, &["quote"]) {
            let mut found = None;
            for j in i + 1..toks.len() {
                if toks[j].is_newline() {
                    break;
                }
                if words_match(toks, j, &["unquote"]) {
                    found = Some(j);
                    break;
                }
            }
            if let Some(j) = found {
                let open = Tok::punct("\"", false, true, toks[i].src.clone());
                let close = Tok::punct("\"", true, false, toks[j].src.clone());
                toks[i] = open;
                toks[j] = close;
                ctx.fix(FixKind::Command, "command", "quote");
                i = j + 1;
                continue;
            }
            i += 1;
            continue;
        }

        if words_match(toks, i, &["in", "quotes"]) {
            // Quote until the next existing terminal punctuation, newline, or
            // the end. Spoken punctuation words are left inside the quotes.
            let mut end = i + 2;
            while end < toks.len() {
                if toks[end].is_newline()
                    || toks[end].is_punct(".")
                    || toks[end].is_punct("!")
                    || toks[end].is_punct("?")
                {
                    break;
                }
                end += 1;
            }
            if end > i + 2 {
                let open = Tok::punct("\"", false, true, toks[i].src.clone());
                toks[i] = open;
                toks.remove(i + 1);
                let close_at = end - 1; // one token removed
                toks.insert(close_at, Tok::punct("\"", true, false, None));
                ctx.fix(FixKind::Command, "command", "quotes");
                i = close_at + 1;
                continue;
            }
            i += 2;
            continue;
        }

        let replacement: Option<(String, bool, bool, FixKind)> = match len {
            2 => match (toks[i].lower().as_str(), toks[i + 1].lower().as_str()) {
                ("new", "paragraph") => Some(("\n\n".into(), false, false, FixKind::Command)),
                ("new", "line") => Some(("\n".into(), false, false, FixKind::Command)),
                ("question", "mark") => Some(("?".into(), true, false, FixKind::Punctuation)),
                ("exclamation", "mark") => Some(("!".into(), true, false, FixKind::Punctuation)),
                ("open", "paren") => Some(("(".into(), false, true, FixKind::Command)),
                ("close", "paren") => Some((")".into(), true, false, FixKind::Command)),
                _ => None,
            },
            1 => match toks[i].lower().as_str() {
                "period" => Some((".".into(), true, false, FixKind::Punctuation)),
                "comma" => Some((",".into(), true, false, FixKind::Punctuation)),
                "colon" => Some((":".into(), true, false, FixKind::Punctuation)),
                "semicolon" => Some((";".into(), true, false, FixKind::Punctuation)),
                _ => None,
            },
            _ => None,
        };

        let Some((text, tight_before, tight_after, kind)) = replacement else {
            i += 1;
            continue;
        };

        // A leading separator/newline is meaningless ("comma hello" should not
        // produce `, Hello`). Terminal marks are kept: a bare "period"
        // utterance is still a full stop.
        if i == 0 && (text.starts_with('\n') || matches!(text.as_str(), "," | ";" | ":")) {
            toks.drain(i..i + len);
            ctx.fix(
                kind,
                "command",
                if text.starts_with('\n') {
                    "newline"
                } else {
                    "leading"
                },
            );
            continue;
        }

        let span = span_of(toks, i, i + len);
        ctx.retract(span.clone());
        let terminal = matches!(text.as_str(), "." | "!" | "?");
        let tok = if text.contains('\n') {
            // Each newline is its own token, so rendering is line-based.
            let mut replacement = Vec::new();
            for c in text.chars() {
                replacement.push(Tok::newline(span.clone().map(|r| r.start..r.start)));
                if c != '\n' {
                    replacement.push(Tok::word(c.to_string(), span.clone()));
                }
            }
            replacement
        } else {
            vec![Tok::punct(
                text.clone(),
                tight_before,
                tight_after,
                span.clone(),
            )]
        };

        toks.splice(i..i + len, tok);
        ctx.fix(
            kind,
            "command",
            if text.contains('\n') {
                "newline"
            } else {
                &text
            },
        );
        if terminal {
            capitalise_next_word(toks, i + 1);
        }
        i += 1;
    }
}

fn contains_newline_phrase(toks: &[Tok]) -> bool {
    for i in 0..toks.len() {
        if words_match(toks, i, &["new", "line"]) || words_match(toks, i, &["new", "paragraph"]) {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// 8. Code conventions
// ---------------------------------------------------------------------------

const CODE_SYMBOLS: &[(&[&str], &str, bool)] = &[
    // (spoken words, symbol, space after semicolon/colon)
    (&["open", "paren"], "(", true),
    (&["close", "paren"], ")", true),
    (&["open", "brace"], "{", true),
    (&["close", "brace"], "}", true),
    (&["open", "bracket"], "[", true),
    (&["close", "bracket"], "]", true),
    (&["backslash"], "\\", true),
    (&["underscore"], "_", true),
    (&["semicolon"], ";", false),
    (&["hyphen"], "-", true),
    (&["arrow"], "->", true),
    (&["equals"], "=", true),
    (&["slash"], "/", true),
    (&["colon"], ":", false),
    (&["dash"], "-", true),
    (&["dot"], ".", true),
];

fn is_code_keyword(toks: &[Tok], i: usize) -> bool {
    if !toks.get(i).map(|t| t.is_word()).unwrap_or(false) {
        return false;
    }
    let lower = toks[i].lower();
    if matches!(
        lower.as_str(),
        "camel" | "pascal" | "snake" | "kebab" | "all" | "upper" | "cap"
    ) && toks.get(i + 1).map(|t| t.is_word()).unwrap_or(false)
    {
        let next = toks[i + 1].lower();
        if (lower == "camel" || lower == "pascal" || lower == "snake" || lower == "kebab")
            && next == "case"
        {
            return true;
        }
        if lower == "all" && next == "caps" {
            return true;
        }
        if lower == "upper" && next == "case" {
            return true;
        }
        if lower == "cap" {
            return true;
        }
    }
    CODE_SYMBOLS
        .iter()
        .any(|(words, _, _)| words_match(toks, i, words))
}

fn take_word_run(toks: &[Tok], mut i: usize) -> Vec<String> {
    let mut out = Vec::new();
    while i < toks.len() && toks[i].is_word() && !is_code_keyword(toks, i) {
        out.push(toks[i].text.clone());
        i += 1;
    }
    out
}

fn alnum_only(words: &[String]) -> Vec<String> {
    words
        .iter()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn to_camel(words: &[String]) -> String {
    let clean = alnum_only(words);
    let mut out = String::new();
    for (i, w) in clean.iter().enumerate() {
        let mut chars = w.chars();
        if i == 0 {
            for c in chars {
                out.extend(c.to_lowercase());
            }
        } else {
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
            }
            for c in chars {
                out.push(c);
            }
        }
    }
    out
}

fn to_pascal(words: &[String]) -> String {
    let clean = alnum_only(words);
    let mut out = String::new();
    for w in clean {
        let mut chars = w.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
        }
        for c in chars {
            out.push(c);
        }
    }
    out
}

fn to_joined(words: &[String], sep: char, lower: bool) -> String {
    let clean = alnum_only(words);
    let parts: Vec<String> = clean
        .iter()
        .map(|w| if lower { w.to_lowercase() } else { w.clone() })
        .collect();
    parts.join(&sep.to_string())
}

/// Spoken code conventions. Only runs when `code_conventions` is on.
///
/// Must never fire when the speaker did not ask for it, and in Terminal-style
/// configs a `new line`/`new paragraph` phrase disables the whole pass so the
/// dangerous command words stay literal (`new paragraph ls dash la`).
fn apply_code_conventions(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    // Terminal-like configs must keep `new line` / `new paragraph` literal.
    // If such a phrase is present, skip symbol conversion for the whole
    // utterance rather than half-transforming it.
    if contains_newline_phrase(toks) {
        return;
    }

    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }

        // Casing commands.
        let lower = toks[i].lower();
        let casing: Option<(usize, &str)> =
            if (lower == "camel" || lower == "pascal" || lower == "snake" || lower == "kebab")
                && word_at(toks, i + 1).as_deref() == Some("case")
            {
                Some((2, lower.as_str()))
            } else if lower == "all" && word_at(toks, i + 1).as_deref() == Some("caps") {
                Some((2, "all"))
            } else if lower == "upper" && word_at(toks, i + 1).as_deref() == Some("case") {
                Some((2, "upper"))
            } else {
                None
            };

        if let Some((cmd_len, kind)) = casing {
            let words = take_word_run(toks, i + cmd_len);
            if words.is_empty() {
                i += cmd_len;
                continue;
            }
            let end = i + cmd_len + words.len();
            let text = match kind {
                "camel" => to_camel(&words),
                "pascal" => to_pascal(&words),
                "snake" => to_joined(&words, '_', true),
                "kebab" => to_joined(&words, '-', true),
                "all" => words
                    .iter()
                    .map(|w| w.to_uppercase())
                    .collect::<Vec<_>>()
                    .join(" "),
                "upper" => words
                    .iter()
                    .map(|w| w.to_uppercase())
                    .collect::<Vec<_>>()
                    .join(" "),
                // Defensive: the match above only produces known kinds.
                _ => words.join(" "),
            };
            let span = span_of(toks, i, end);
            ctx.retract(span.clone());
            toks.splice(i..end, std::iter::once(Tok::word(text.clone(), span)));
            ctx.fix(FixKind::Command, "code case", text);
            i += 1;
            continue;
        }

        if lower == "cap" {
            if let Some(next) = toks.get_mut(i + 1) {
                if next.is_word() {
                    capitalise_first(&mut next.text);
                    remove_span(toks, i, i + 1, ctx);
                    ctx.fix(FixKind::Command, "code case", "cap");
                    continue;
                }
            }
            i += 1;
            continue;
        }

        // Symbol words, longest phrase first.
        let mut matched: Option<(&str, bool, usize)> = None;
        for (words, sym, tight_right) in CODE_SYMBOLS {
            if words_match(toks, i, words) {
                matched = Some((sym, *tight_right, words.len()));
                break;
            }
        }
        if let Some((sym, tight_right, len)) = matched {
            let span = span_of(toks, i, i + len);
            ctx.retract(span.clone());
            let tok = Tok::punct(sym, true, tight_right, span);
            toks.splice(i..i + len, std::iter::once(tok));
            ctx.fix(FixKind::Command, "code symbol", sym);
            i += 1;
            continue;
        }

        i += 1;
    }
}

// ---------------------------------------------------------------------------
// 9. Custom dictionary
// ---------------------------------------------------------------------------

fn split_words(s: &str) -> Vec<String> {
    s.split_whitespace().map(|w| w.to_lowercase()).collect()
}

/// Replace dictionary terms (or their sounds-like variants) with the canonical
/// spelling. Case-insensitive and whole-word.
///
/// Must never match inside a longer word and must never rewrite more than the
/// matched span. Longest match wins; ties keep dictionary order.
fn apply_dictionary(toks: &mut Vec<Tok>, ctx: &mut Ctx, dict: &[(String, Vec<String>)]) {
    if dict.is_empty() {
        return;
    }

    let mut i = 0usize;
    while i < toks.len() {
        if !toks[i].is_word() {
            i += 1;
            continue;
        }

        let mut best: Option<(usize, usize, String)> = None; // (len, entry, canonical)
        for (entry_idx, (canonical, variants)) in dict.iter().enumerate() {
            let mut candidates: Vec<Vec<String>> = Vec::with_capacity(variants.len() + 1);
            candidates.push(split_words(canonical));
            for v in variants {
                candidates.push(split_words(v));
            }
            for cand in candidates {
                if cand.is_empty() || i + cand.len() > toks.len() {
                    continue;
                }
                let mut ok = true;
                for (k, w) in cand.iter().enumerate() {
                    let t = &toks[i + k];
                    if !t.is_word() || t.lower() != *w {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    let better = match &best {
                        None => true,
                        Some((blen, bentry, _)) => {
                            cand.len() > *blen || (cand.len() == *blen && entry_idx < *bentry)
                        }
                    };
                    if better {
                        best = Some((cand.len(), entry_idx, canonical.clone()));
                    }
                }
            }
        }

        let Some((len, _entry, canonical)) = best else {
            i += 1;
            continue;
        };

        let matched_text = toks[i..i + len]
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if matched_text == canonical {
            i += len;
            continue;
        }

        let span = span_of(toks, i, i + len);
        ctx.retract(span.clone());
        let replacement = tokenize(&canonical);
        let replacement: Vec<Tok> = replacement
            .into_iter()
            .filter(|t| !t.is_newline())
            .map(|mut t| {
                t.src = span.clone();
                t
            })
            .collect();
        let count = replacement.len();
        toks.splice(i..i + len, replacement);
        ctx.fix(FixKind::Dictionary, "dictionary", canonical);
        i = i.saturating_add(count.max(1));
    }
}

// ---------------------------------------------------------------------------
// 10. Sentence cleanup
// ---------------------------------------------------------------------------

fn is_terminal_mark(mark: &str) -> bool {
    matches!(mark, "." | "!" | "?")
}

/// Capitalise sentence starts and `i`, never lowercasing anything.
fn apply_caps(toks: &mut [Tok]) {
    let mut at_start = true;
    for tok in toks.iter_mut() {
        match tok.kind {
            TK::Newline => at_start = true,
            TK::Punct { tight_after, .. } => {
                // A tight terminal mark is internal (`john@gmail.com`,
                // `3.14`), not a sentence boundary. A spaced one starts a
                // sentence.
                if is_terminal_mark(&tok.text) && !tight_after {
                    at_start = true;
                }
            }
            TK::Word => {
                if at_start {
                    capitalise_first(&mut tok.text);
                    at_start = false;
                }
                let lower = tok.text.to_lowercase();
                if lower == "i" || lower.starts_with("i'") {
                    capitalise_first(&mut tok.text);
                }
            }
        }
    }
}

/// Ensure a terminal full stop. Only when `auto_punctuation` is on (never in
/// Code / Terminal / Search) and only when the text does not already end in
/// any punctuation.
fn ensure_terminal_punctuation(toks: &mut Vec<Tok>, ctx: &mut Ctx) {
    if toks.is_empty() {
        return;
    }

    // A trailing newline should not swallow the full stop: put it before the
    // newline so `clean(clean(x))` agrees with `clean(x)`.
    let mut content_end = toks.len();
    while content_end > 0 && toks[content_end - 1].is_newline() {
        content_end -= 1;
    }
    if content_end == 0 {
        return;
    }

    let rendered = render(&toks[..content_end]);
    if rendered.is_empty() {
        return;
    }

    // Look through closing quotes/brackets so `("now")` still gets a full stop,
    // but `"done."` does not get a second one.
    let mut chars = rendered.trim_end().chars().rev();
    let mut last = chars.next();
    while let Some(c) = last {
        if matches!(
            c,
            ')' | ']' | '}' | '"' | '\'' | '\u{201D}' | '\u{2019}' | '»' | '›'
        ) {
            last = chars.next();
        } else {
            break;
        }
    }
    let Some(last) = last else {
        return;
    };
    if !last.is_alphanumeric() {
        return;
    }
    // Do not append to a line that is just a symbol/number? Alphanumeric
    // covers digits and letters; that is the intended case.
    toks.insert(content_end, Tok::punct(".", true, false, None));
    ctx.fix(FixKind::Punctuation, "punctuation", "terminal period");
}

fn sentence_cleanup(toks: &mut Vec<Tok>, cfg: &RuleConfig, ctx: &mut Ctx) {
    if cfg.auto_caps {
        apply_caps(toks);
    }
    if cfg.auto_punctuation {
        ensure_terminal_punctuation(toks, ctx);
    }
}

// ---------------------------------------------------------------------------
// Pipeline
// ---------------------------------------------------------------------------

fn clean_internal(input: &str, cfg: &RuleConfig, dict: &[(String, Vec<String>)]) -> Cleanup {
    let toks = normalise(tokenize(input));
    if toks.is_empty() {
        return Cleanup {
            text: String::new(),
            fixes: Vec::new(),
            retracted: Vec::new(),
        };
    }

    let mut toks = toks;
    let mut ctx = Ctx::default();

    apply_retraction(&mut toks, &mut ctx);
    apply_non_cancel_cues(&mut toks, &mut ctx);
    if cfg.strip_fillers {
        apply_fillers(&mut toks, &mut ctx);
    }
    apply_stutters(&mut toks, &mut ctx);
    if cfg.number_conversion {
        apply_numbers(&mut toks, &mut ctx);
    }
    if cfg.structural_commands && !cfg.code_conventions {
        apply_structural_commands(&mut toks, &mut ctx);
    }
    if cfg.code_conventions {
        apply_code_conventions(&mut toks, &mut ctx);
    }
    if cfg.structural_commands || cfg.code_conventions {
        // Turning a command word into punctuation can create a fresh clause
        // edge. Re-run the deletion rules once so the output is stable: e.g.
        // `hello comma actually, send` becomes `Hello, send` in one pass.
        apply_non_cancel_cues(&mut toks, &mut ctx);
        if cfg.strip_fillers {
            apply_fillers(&mut toks, &mut ctx);
        }
        apply_stutters(&mut toks, &mut ctx);
    }
    apply_dictionary(&mut toks, &mut ctx, dict);
    sentence_cleanup(&mut toks, cfg, &mut ctx);

    // Merge retracted ranges so the diff guard sees a tidy list.
    ctx.retracted.retain(|r| r.start < r.end);
    ctx.retracted.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in ctx.retracted {
        if let Some(last) = merged.last_mut() {
            if r.start <= last.end {
                last.end = last.end.max(r.end);
                continue;
            }
        }
        merged.push(r);
    }

    Cleanup {
        text: render(&toks),
        fixes: ctx.fixes,
        retracted: merged,
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(p: ProfileTag) -> RuleConfig {
        RuleConfig::for_profile(p)
    }

    fn run(input: &str, p: ProfileTag) -> Cleanup {
        clean(input, &cfg(p))
    }

    #[test]
    fn empty_and_whitespace_inputs_are_safe() {
        for p in [
            ProfileTag::Chat,
            ProfileTag::Email,
            ProfileTag::Prose,
            ProfileTag::Code,
            ProfileTag::Terminal,
            ProfileTag::Search,
            ProfileTag::Generic,
        ] {
            for s in ["", "   ", "\n\n", "\t\r\n ", "\u{00A0}"] {
                let out = run(s, p);
                assert!(out.text.is_empty(), "{s:?} in {p:?} -> {:?}", out.text);
            }
        }
    }

    #[test]
    fn normalises_whitespace_only() {
        let out = run("  hello   world  ", ProfileTag::Prose);
        assert_eq!(out.text, "Hello world.");
        // Case is preserved in Code; only spacing changed.
        let out = run("  hello   world  ", ProfileTag::Code);
        assert_eq!(out.text, "hello world");
    }

    #[test]
    fn retraction_deletes_from_utterance_start() {
        let out = run(
            "send it to John, wait, scratch that, send it to Mary",
            ProfileTag::Chat,
        );
        assert_eq!(out.text, "Send it to Mary.");
        assert!(out.fixes.iter().any(|f| f.kind == FixKind::Correction));
        assert!(!out.retracted.is_empty());
    }

    #[test]
    fn retraction_never_fires_without_an_exact_cue() {
        let out = run("scratch the surface of that idea", ProfileTag::Prose);
        assert_eq!(out.text, "Scratch the surface of that idea.");
    }

    #[test]
    fn retraction_cue_alone_leaves_empty_text() {
        let out = run("scratch that", ProfileTag::Prose);
        assert_eq!(out.text, "");
    }

    #[test]
    fn non_cancel_cue_keeps_both_clauses() {
        let out = run(
            "send it to John, actually, send it to Mary",
            ProfileTag::Chat,
        );
        assert_eq!(out.text, "Send it to John, send it to Mary.");
        assert!(out.fixes.iter().any(|f| f.kind == FixKind::Correction));
    }

    #[test]
    fn non_cancel_cue_without_comma_is_kept() {
        let out = run("send it to John actually send it to Mary", ProfileTag::Chat);
        assert_eq!(out.text, "Send it to John actually send it to Mary.");
    }

    #[test]
    fn i_mean_it_survives() {
        let out = run("I mean it", ProfileTag::Prose);
        assert_eq!(out.text, "I mean it.");
    }

    #[test]
    fn wait_for_me_survives() {
        let out = run("wait for me", ProfileTag::Chat);
        assert_eq!(out.text, "Wait for me.");
    }

    #[test]
    fn wait_cue_is_removed() {
        let out = run("hello, wait, can you send it", ProfileTag::Chat);
        assert_eq!(out.text, "Hello, can you send it.");
    }

    #[test]
    fn fillers_are_stripped() {
        let out = run("hey um can you send it", ProfileTag::Chat);
        assert_eq!(out.text, "Hey can you send it.");
        assert!(out.fixes.iter().any(|f| f.kind == FixKind::Filler));
    }

    #[test]
    fn multiword_fillers_only_at_clause_edges() {
        let out = run("you know, this is fine", ProfileTag::Chat);
        assert_eq!(out.text, "This is fine.");
        let out = run("this is sort of works for me", ProfileTag::Chat);
        assert!(out.text.contains("sort of works"), "{}", out.text);
    }

    #[test]
    fn like_is_not_a_filler() {
        let out = run("I like this", ProfileTag::Chat);
        assert_eq!(out.text, "I like this.");
    }

    #[test]
    fn stutter_single_and_pair() {
        let out = run("I I think we we should wait", ProfileTag::Prose);
        assert_eq!(out.text, "I think we should wait.");
        let out = run("we we should we should go", ProfileTag::Prose);
        assert_eq!(out.text, "We should go.");
    }

    #[test]
    fn emphatic_pair_with_comma_survives() {
        let out = run("very, very good", ProfileTag::Prose);
        assert_eq!(out.text, "Very, very good.");
    }

    #[test]
    fn times() {
        let out = run("let's meet at three thirty p m", ProfileTag::Chat);
        assert_eq!(out.text, "Let's meet at 3:30 PM.");
        let out = run("five thirty", ProfileTag::Chat);
        assert_eq!(out.text, "5:30.");
        let out = run("three o five", ProfileTag::Chat);
        assert_eq!(out.text, "3:05.");
    }

    #[test]
    fn noon_and_midnight_pass_through() {
        let out = run("meet at noon", ProfileTag::Chat);
        assert_eq!(out.text, "Meet at noon.");
        let out = run("midnight", ProfileTag::Chat);
        assert_eq!(out.text, "Midnight.");
    }

    #[test]
    fn cardinals() {
        let out = run("the budget is five thousand dollars", ProfileTag::Prose);
        assert_eq!(out.text, "The budget is 5,000 dollars.");
        let out = run("two hundred and fifty people", ProfileTag::Prose);
        assert_eq!(out.text, "250 people.");
        let out = run("twenty one", ProfileTag::Prose);
        assert_eq!(out.text, "21.");
    }

    #[test]
    fn ambiguous_number_words_stay_spoken() {
        let out = run("five six people", ProfileTag::Prose);
        assert_eq!(out.text, "Five six people.");
    }

    #[test]
    fn email_conversion() {
        let out = run("send it to john at gmail dot com", ProfileTag::Chat);
        assert_eq!(out.text, "Send it to john@gmail.com.");
    }

    #[test]
    fn url_conversion() {
        let out = run("go to aethr dot dev", ProfileTag::Chat);
        assert_eq!(out.text, "Go to aethr.dev.");
        let out = run("the dot com bubble", ProfileTag::Prose);
        assert_eq!(out.text, "The dot com bubble.");
    }

    #[test]
    fn structural_punctuation() {
        assert_eq!(run("period", ProfileTag::Prose).text, ".");
        assert_eq!(run("question mark", ProfileTag::Prose).text, "?");
        let out = run("hello period next sentence", ProfileTag::Prose);
        assert_eq!(out.text, "Hello. Next sentence.");
        let out = run("hello comma world", ProfileTag::Prose);
        assert_eq!(out.text, "Hello, world.");
        let out = run("what question mark", ProfileTag::Prose);
        assert_eq!(out.text, "What?");
    }

    #[test]
    fn structural_newlines() {
        let out = run("hello new paragraph world", ProfileTag::Prose);
        assert_eq!(out.text, "Hello\n\nWorld.");
        let out = run("one new line two", ProfileTag::Email);
        assert_eq!(out.text, "One\nTwo.");
    }

    #[test]
    fn structural_quotes() {
        let out = run("quote hello world unquote", ProfileTag::Prose);
        assert_eq!(out.text, "\"Hello world\".");
    }

    #[test]
    fn structural_parens() {
        let out = run("call open paren now close paren", ProfileTag::Prose);
        assert_eq!(out.text, "Call (now).");
    }

    #[test]
    fn precedence_code_wins_when_both_enabled() {
        let mut c = cfg(ProfileTag::Code);
        c.structural_commands = true; // both on
        let out = clean("foo dot bar", &c);
        assert_eq!(out.text, "foo.bar");
    }

    #[test]
    fn precedence_structural_wins_when_code_off() {
        let mut c = cfg(ProfileTag::Prose);
        c.structural_commands = true;
        c.code_conventions = false;
        let out = clean("hello period", &c);
        assert_eq!(out.text, "Hello.");
    }

    #[test]
    fn terminal_footgun_stays_literal() {
        let out = run("new paragraph ls dash la", ProfileTag::Terminal);
        assert_eq!(out.text, "new paragraph ls dash la");
    }

    #[test]
    fn terminal_symbols_work_without_command_words() {
        let out = run("ls dash la", ProfileTag::Terminal);
        assert_eq!(out.text, "ls-la");
    }

    #[test]
    fn code_casing() {
        assert_eq!(run("camel case foo bar", ProfileTag::Code).text, "fooBar");
        assert_eq!(run("pascal case foo bar", ProfileTag::Code).text, "FooBar");
        assert_eq!(run("snake case foo bar", ProfileTag::Code).text, "foo_bar");
        assert_eq!(run("kebab case foo bar", ProfileTag::Code).text, "foo-bar");
        assert_eq!(run("all caps foo", ProfileTag::Code).text, "FOO");
        assert_eq!(run("cap foo", ProfileTag::Code).text, "Foo");
    }

    #[test]
    fn code_symbols() {
        assert_eq!(run("foo dot bar", ProfileTag::Code).text, "foo.bar");
        assert_eq!(run("foo slash bar", ProfileTag::Code).text, "foo/bar");
        assert_eq!(run("foo underscore bar", ProfileTag::Code).text, "foo_bar");
        assert_eq!(run("x equals y", ProfileTag::Code).text, "x=y");
    }

    #[test]
    fn number_conversion_off_in_code() {
        let out = run("the budget is five thousand dollars", ProfileTag::Code);
        assert_eq!(out.text, "the budget is five thousand dollars");
    }

    #[test]
    fn dictionary_replaces_variants() {
        let dict = vec![(
            "Kubernetes".to_string(),
            vec!["kuberneties".to_string(), "cube er netties".to_string()],
        )];
        let out = clean_with_dictionary("we use kuberneties here", &cfg(ProfileTag::Prose), &dict);
        assert_eq!(out.text, "We use Kubernetes here.");
        assert!(out.fixes.iter().any(|f| f.kind == FixKind::Dictionary));
        let out = clean_with_dictionary("cube er netties", &cfg(ProfileTag::Prose), &dict);
        assert_eq!(out.text, "Kubernetes.");
    }

    #[test]
    fn i_gets_capitalised_but_nothing_is_lowercased() {
        let out = run("i told HIM that i'm right", ProfileTag::Prose);
        assert_eq!(out.text, "I told HIM that I'm right.");
    }

    #[test]
    fn no_terminal_period_after_punctuation() {
        assert_eq!(run("really?", ProfileTag::Chat).text, "Really?");
        assert_eq!(run("done!", ProfileTag::Chat).text, "Done!");
    }

    #[test]
    fn code_never_adds_punctuation() {
        assert_eq!(run("const x", ProfileTag::Code).text, "const x");
        assert_eq!(run("find foo", ProfileTag::Search).text, "find foo");
    }

    #[test]
    fn unicode_input_never_panics() {
        for s in [
            "héllo wörld",
            "日本語のテキスト",
            "emoji 😀 test",
            "مرحبا بالعالم",
            "👩‍👩‍👧‍👦",
            "a\u{0301}b",
        ] {
            for p in [ProfileTag::Chat, ProfileTag::Code, ProfileTag::Terminal] {
                let out = run(s, p);
                let _ = out.text.len();
            }
        }
    }

    #[test]
    fn long_input_is_linear_and_safe() {
        let s = "hello world ".repeat(1000);
        let out = run(&s, ProfileTag::Prose);
        assert!(out.text.len() > 1000);
    }

    #[test]
    fn fixes_carry_kind_and_short_detail() {
        let out = run("um hello", ProfileTag::Chat);
        let filler = out
            .fixes
            .iter()
            .find(|f| f.kind == FixKind::Filler)
            .expect("filler fix");
        assert_eq!(filler.label, "filler");
        assert!(filler.detail.chars().count() <= 49);
    }
}
