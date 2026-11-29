//! # aethr-diffguard
//!
//! The safety net for the 0.2.0 cleanup LLM. Given the deterministic rules
//! output and the LLM candidate, decide whether the candidate is an acceptable
//! *cleanup* or an unacceptable *rewrite*.
//!
//! Rule (PLAN §4): the candidate's content-word sequence must be a subsequence
//! of the rules output's content words, in order. Deletions are allowed only
//! for spans the rules engine already flagged as retractable. Anything else —
//! a new word, a reordering, a unflagged deletion — rejects the candidate.
//!
//! The crate is pure: no I/O, no globals, no panics, no regex, and only
//! `thiserror` as a dependency. Golden rules enforced here:
//!
//! * **G1 — never invent.** An accepted candidate contains no content word
//!   absent from the rules output, in the same order.
//! * **G2 — never destroy.** An accepted candidate drops a rules word only
//!   when that word's entire byte span lies inside a retracted range.
//!
//! Everything the guard does not understand (punctuation, casing, number
//! formatting, whitespace) is treated as *formatting* and allowed — but
//! reported through [`Verdict::changed_format`] so callers can log it.
//!
//! ## Number tokenisation tradeoff
//!
//! Thousands separators are erased: `5,000`, `5000` and `5 000` all tokenise
//! to `5000`, because they are spoken identically. A colon and a decimal point
//! are *not* separators (`3:30` and `330` are different tokens), because the
//! speaker said something different. A percent sign is dropped with the rest
//! of the punctuation, so `5%` tokenises to `5`; consequently an LLM that
//! expands `5%` to `5 percent` is rejected with [`Reject::NewWord`] —
//! `percent` was not spoken. That is the safe direction (G1), and the rules
//! engine should have expanded `percent` before the guard sees the text.
//!
//! ## Retracted ranges
//!
//! Ranges are interpreted literally as byte offsets into `rules_text`, exactly
//! as the public contract states. The guard never slices the text by these
//! offsets, so out-of-bounds or non-char-boundary ranges cannot panic; they
//! simply fail containment.

#![forbid(unsafe_code)]
#![deny(clippy::todo)]

use std::collections::HashMap;
use std::ops::Range;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// One content word extracted from a transcript.
///
/// `text` is the lowercased token. `start`/`end` are byte offsets into the
/// source string, covering the token's alphanumeric characters and any
/// thousands separators folded into it (`5,000` spans all five bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

/// Why a candidate was rejected.
///
/// Every variant names the content word that tripped the guard, so the caller
/// can log a compact, privacy-conscious reason without echoing the whole
/// transcript.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Reject {
    /// G1: the candidate contains a content word absent from the rules output.
    #[error("candidate invented the word `{0}`")]
    NewWord(String),
    /// G1: a candidate word exists in the rules output but later than expected.
    #[error("candidate reordered the word `{0}`")]
    Reordered(String),
    /// G2: the candidate dropped a word whose span was not retracted.
    #[error("candidate deleted the unflagged word `{0}`")]
    UnflaggedDeletion(String),
    /// G2: the candidate was empty although the rules output had content.
    #[error("candidate is empty but the rules output is not")]
    Empty,
}

/// The guard's decision plus the evidence behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// `true` iff the candidate passed every G1/G2 check.
    pub accepted: bool,
    /// The rejection reason; always `Some` when `accepted` is `false`.
    pub reason: Option<Reject>,
    /// Content words the candidate legitimately dropped (lowercased, in the
    /// order they appeared in the rules output).
    pub deleted: Vec<String>,
    /// `true` when the only difference is rendering: case, punctuation,
    /// whitespace or number formatting. Deletions are not formatting, so a
    /// verdict with a non-empty `deleted` list never sets this flag.
    pub changed_format: bool,
}

/// Extract the content words of `text`.
///
/// A content word is a maximal run of Unicode alphanumeric characters, with
/// CJK/emoji/symbols excluded (they are treated as punctuation for the guard),
/// lowercased. Accented Latin letters are preserved (`café` is one token).
///
/// Thousands separators inside digit groups are folded out: `5,000`, `5000`
/// and `5 000` all produce the token `5000`. This is *formatting* loss, never
/// content creation — G1 depends on every returned token's characters having
/// been present, in order, in `text`.
///
/// Invariant: the returned words are ordered by `start`, their spans are valid
/// UTF-8 boundaries, and each `text` is the lowercased content of its span
/// with only thousands separators removed.
pub fn content_words(text: &str) -> Vec<Word> {
    let mut runs: Vec<Word> = Vec::new();
    let mut current = String::new();
    let mut start = 0usize;
    let mut end = 0usize;
    let mut in_word = false;

    for (index, ch) in text.char_indices() {
        let is_word_char =
            (!is_cjk(ch) && ch.is_alphanumeric()) || (in_word && is_combining_mark(ch));

        if is_word_char {
            if !in_word {
                current.clear();
                start = index;
                in_word = true;
            }
            for lower in ch.to_lowercase() {
                current.push(lower);
            }
            end = index + ch.len_utf8();
        } else if in_word {
            runs.push(Word {
                text: std::mem::take(&mut current),
                start,
                end,
            });
            in_word = false;
        }
    }

    if in_word {
        runs.push(Word {
            text: current,
            start,
            end,
        });
    }

    // Fold thousands separators into a single numeric token so that
    // `5,000` / `5000` / `5 000` compare equal. A separator only counts when
    // it sits between two digit runs, the following group is exactly three
    // digits, and the preceding group is a plausible thousands group.
    let mut words: Vec<Word> = Vec::with_capacity(runs.len());
    let mut iter = runs.into_iter().peekable();

    while let Some(mut word) = iter.next() {
        let mut last_group_len = word.text.len();

        if is_ascii_digits(&word.text) {
            loop {
                let should_merge = match iter.peek() {
                    Some(next) => {
                        is_ascii_digits(&next.text)
                            && next.text.len() == 3
                            && last_group_len <= 3
                            && matches!(&text[word.end..next.start], "," | " ")
                    }
                    None => false,
                };

                if !should_merge {
                    break;
                }

                if let Some(next) = iter.next() {
                    word.end = next.end;
                    word.text.push_str(&next.text);
                    last_group_len = next.text.len();
                } else {
                    break;
                }
            }
        }

        words.push(word);
    }

    words
}

/// Decide whether `candidate` is an acceptable cleanup of `rules_text`.
///
/// `rules_text` is what the deterministic engine produced. `candidate` is the
/// LLM's attempt. `retracted` are byte ranges **in `rules_text`** the rules
/// engine flagged as retractable (it returns these from `Cleanup::retracted`;
/// they may be empty).
///
/// Invariant protected: `accepted == true` implies
///
/// 1. (G1) the candidate content words are an in-order subsequence of the
///    rules content words, and
/// 2. (G2) every omitted rules word is *fully* contained in a retracted range.
///
/// When `retracted` is empty, no deletion of any kind is allowed. A partially
/// covered word is **not** retracted — containment is all-or-nothing, so a
/// range that clips half a word still rejects. An empty candidate against a
/// non-empty rules text is always [`Reject::Empty`], even if every rules word
/// was retracted: losing the whole utterance is never a "cleanup".
///
/// Complexity: one linear walk over both texts (a candidate-side hash map
/// makes the reorder test O(1)); retracted ranges are sorted and merged once,
/// O(r log r). The function cannot panic and does not touch the outside world.
pub fn guard(rules_text: &str, candidate: &str, retracted: &[Range<usize>]) -> Verdict {
    let rules = content_words(rules_text);
    let candidate_words = content_words(candidate);

    if !rules.is_empty() && candidate_words.is_empty() {
        return rejected(Reject::Empty, Vec::new());
    }

    // Canonicalise retractions once, then mark each rules word. Words are in
    // increasing start order, so a single cursor over the merged ranges is
    // enough to test full containment.
    let spans = normalize_retractions(retracted);
    let mut span_cursor = 0usize;
    let retractable: Vec<bool> = rules
        .iter()
        .map(|word| is_fully_retracted(word, &spans, &mut span_cursor))
        .collect();

    // Counts of candidate words still to be consumed, used to answer "does
    // this rules word appear later in the candidate?" in O(1) per lookup.
    let mut later: HashMap<&str, usize> = HashMap::with_capacity(candidate_words.len());
    for word in &candidate_words {
        *later.entry(word.text.as_str()).or_insert(0) += 1;
    }

    let mut deleted: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;

    while j < candidate_words.len() {
        let candidate_word = &candidate_words[j];

        if i < rules.len() && rules[i].text == candidate_word.text {
            consume(&mut later, &candidate_word.text);
            i += 1;
            j += 1;
            continue;
        }

        // The expected word is not next. If it occurs later in the rules
        // output, the difference is either a legitimate retracted deletion or
        // a true reordering — decide which before consuming anything.
        let found = (i..rules.len()).find(|&k| rules[k].text == candidate_word.text);

        match found {
            Some(k) => {
                let skipped = &rules[i..k];
                let all_retracted = (i..k).all(|index| retractable[index]);

                if all_retracted {
                    for word in skipped {
                        deleted.push(word.text.clone());
                    }
                    consume(&mut later, &candidate_word.text);
                    i = k + 1;
                    j += 1;
                } else if skipped
                    .iter()
                    .any(|word| later.contains_key(word.text.as_str()))
                {
                    // A word we would have skipped is still ahead in the
                    // candidate: the candidate moved text instead of deleting
                    // it. Reordering is never an acceptable cleanup.
                    return rejected(Reject::Reordered(candidate_word.text.clone()), deleted);
                } else {
                    let missing = (i..k).find(|&index| !retractable[index]).unwrap_or(i);
                    return rejected(
                        Reject::UnflaggedDeletion(rules[missing].text.clone()),
                        deleted,
                    );
                }
            }
            None => {
                // The candidate word does not occur later in the rules output.
                // It is only acceptable to advance past a retracted rules word
                // here; otherwise the candidate invented this word.
                if i < rules.len() && retractable[i] {
                    deleted.push(rules[i].text.clone());
                    i += 1;
                } else {
                    return rejected(Reject::NewWord(candidate_word.text.clone()), deleted);
                }
            }
        }
    }

    // Candidate exhausted: every remaining rules word is a deletion and must
    // be retracted.
    for index in i..rules.len() {
        if retractable[index] {
            deleted.push(rules[index].text.clone());
        } else {
            return rejected(
                Reject::UnflaggedDeletion(rules[index].text.clone()),
                deleted,
            );
        }
    }

    let changed_format = deleted.is_empty() && rules_text != candidate;

    Verdict {
        accepted: true,
        reason: None,
        deleted,
        changed_format,
    }
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn rejected(reason: Reject, deleted: Vec<String>) -> Verdict {
    Verdict {
        accepted: false,
        reason: Some(reason),
        deleted,
        changed_format: false,
    }
}

/// Decrement (or drop) a candidate word once it has been consumed.
fn consume(counts: &mut HashMap<&str, usize>, word: &str) {
    if let Some(count) = counts.get_mut(word) {
        *count -= 1;
        if *count == 0 {
            counts.remove(word);
        }
    }
}

/// Sort and merge retracted ranges so containment is answerable with one
/// cursor. Overlapping or adjacent ranges are unioned; empty ranges are
/// ignored.
fn normalize_retractions(retracted: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = retracted
        .iter()
        .filter(|range| range.start < range.end)
        .cloned()
        .collect();
    ranges.sort_by_key(|range| (range.start, range.end));

    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => {
                if range.end > last.end {
                    last.end = range.end;
                }
            }
            _ => merged.push(range),
        }
    }
    merged
}

/// Full containment only: a word clipped by a range is not retracted.
fn is_fully_retracted(word: &Word, spans: &[Range<usize>], cursor: &mut usize) -> bool {
    while *cursor < spans.len() && spans[*cursor].end <= word.start {
        *cursor += 1;
    }

    match spans.get(*cursor) {
        Some(span) => span.start <= word.start && word.end <= span.end,
        None => false,
    }
}

fn is_ascii_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// CJK scripts are excluded from content words even though Unicode calls
/// them alphabetic: the guard is a token-level check for a Latin-script
/// dictation product, and a CJK run cannot be safely compared as a word.
fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x11FF   // Hangul Jamo
            | 0x2E80..=0x2FDF // CJK radicals / Kangxi
            | 0x3000..=0x303F // CJK punctuation
            | 0x3040..=0x30FF // Hiragana, Katakana
            | 0x3100..=0x31FF // Bopomofo, Hangul compat
            | 0x3200..=0x32FF // Enclosed CJK
            | 0x3400..=0x4DBF // CJK extension A
            | 0x4E00..=0x9FFF // CJK unified ideographs
            | 0xA960..=0xA97F // Hangul Jamo extended A
            | 0xAC00..=0xD7AF // Hangul syllables
            | 0xF900..=0xFAFF // CJK compatibility ideographs
            | 0xFE30..=0xFE4F // CJK compatibility forms
            | 0x20000..=0x2FA1F // CJK extensions B–F
            | 0x30000..=0x323AF // CJK extension G/H
    )
}

/// Combining marks are kept only *inside* an existing word, so a decomposed
/// `café` (`e` + U+0301) does not split into two tokens.
fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        content_words(text)
            .into_iter()
            .map(|word| word.text)
            .collect()
    }

    fn span_of(text: &str, needle: &str) -> Range<usize> {
        let start = text.find(needle).expect("test needle present");
        start..start + needle.len()
    }

    #[test]
    fn identical_text_is_accepted() {
        let text = "Send the report to John on Tuesday.";
        let verdict = guard(text, text, &[]);

        assert!(verdict.accepted);
        assert_eq!(verdict.reason, None);
        assert!(verdict.deleted.is_empty());
        assert!(!verdict.changed_format);
    }

    #[test]
    fn case_change_only_is_accepted_as_format() {
        let verdict = guard("Hello there", "hello there", &[]);

        assert!(verdict.accepted);
        assert!(verdict.deleted.is_empty());
        assert!(verdict.changed_format);
    }

    #[test]
    fn punctuation_added_is_accepted_as_format() {
        let verdict = guard("Hello there", "Hello, there.", &[]);

        assert!(verdict.accepted);
        assert_eq!(verdict.reason, None);
        assert!(verdict.deleted.is_empty());
        assert!(verdict.changed_format);
    }

    #[test]
    fn number_thousands_format_is_accepted() {
        let verdict = guard(
            "The budget is 5,000 dollars",
            "The budget is 5000 dollars",
            &[],
        );

        assert!(verdict.accepted);
        assert!(verdict.changed_format);
    }

    #[test]
    fn space_and_comma_thousands_are_the_same_token() {
        let verdict = guard(
            "The budget is 5 000 dollars",
            "The budget is 5,000 dollars",
            &[],
        );

        assert!(verdict.accepted);
        assert!(verdict.changed_format);
    }

    #[test]
    fn percent_is_dropped_and_expansion_is_new_word() {
        assert_eq!(texts("up 5% today"), ["up", "5", "today"]);

        // Documented tradeoff: `5%` -> `5 percent` invents a word.
        let verdict = guard("up 5% today", "up 5 percent today", &[]);
        assert_eq!(verdict.reason, Some(Reject::NewWord("percent".into())));
    }

    #[test]
    fn filler_deletion_with_retraction_is_accepted() {
        let rules = "hey um can you send it";
        let verdict = guard(rules, "hey can you send it", &[span_of(rules, "um")]);

        assert!(verdict.accepted);
        assert_eq!(verdict.deleted, ["um"]);
        assert!(!verdict.changed_format);
    }

    #[test]
    fn filler_deletion_without_retraction_is_rejected() {
        let rules = "hey um can you send it";
        let verdict = guard(rules, "hey can you send it", &[]);

        assert!(!verdict.accepted);
        assert_eq!(verdict.reason, Some(Reject::UnflaggedDeletion("um".into())));
    }

    #[test]
    fn partially_overlapping_retraction_is_rejected() {
        let rules = "hey um can you send it";
        let span = span_of(rules, "um");
        // Only the `u` is covered: containment must be all-or-nothing.
        let partial = span.start..span.start + 1;
        let verdict = guard(rules, "hey can you send it", &[partial]);

        assert!(!verdict.accepted);
        assert_eq!(verdict.reason, Some(Reject::UnflaggedDeletion("um".into())));
    }

    #[test]
    fn new_word_insertion_is_rejected() {
        let verdict = guard("send it to Mary", "send it to Mary today", &[]);

        assert!(!verdict.accepted);
        assert_eq!(verdict.reason, Some(Reject::NewWord("today".into())));
    }

    #[test]
    fn reordering_is_rejected() {
        let verdict = guard("send it to Mary", "send Mary it to", &[]);

        assert!(!verdict.accepted);
        // Reject reasons carry the lowercased token, like `Word::text`.
        assert_eq!(verdict.reason, Some(Reject::Reordered("mary".into())));
    }

    #[test]
    fn reorder_is_distinguished_from_deletion() {
        // `two` is still ahead in the candidate, so this is a reorder, not a
        // deletion of `two`.
        let verdict = guard("one two three", "one three two", &[]);
        assert_eq!(verdict.reason, Some(Reject::Reordered("three".into())));

        // `two` is not repeated later, so this is an unflagged deletion.
        let verdict = guard("one two three", "one three", &[]);
        assert_eq!(
            verdict.reason,
            Some(Reject::UnflaggedDeletion("two".into()))
        );
    }

    #[test]
    fn homophone_swap_is_a_new_word() {
        let verdict = guard("send their files", "send there files", &[]);

        assert!(!verdict.accepted);
        assert_eq!(verdict.reason, Some(Reject::NewWord("there".into())));
    }

    #[test]
    fn empty_candidate_is_rejected_when_rules_has_text() {
        let verdict = guard("hello world", "", &[]);

        assert!(!verdict.accepted);
        assert_eq!(verdict.reason, Some(Reject::Empty));
    }

    #[test]
    fn empty_candidate_is_empty_even_if_everything_is_retracted() {
        let rules = "um um";
        let spans: Vec<Range<usize>> = content_words(rules)
            .iter()
            .map(|word| word.start..word.end)
            .collect();

        let verdict = guard(rules, "", &spans);
        assert_eq!(verdict.reason, Some(Reject::Empty));
    }

    #[test]
    fn both_empty_is_accepted() {
        let verdict = guard("", "", &[]);

        assert!(verdict.accepted);
        assert_eq!(verdict.reason, None);
        assert!(verdict.deleted.is_empty());
        assert!(!verdict.changed_format);
    }

    #[test]
    fn punctuation_only_texts_are_accepted_as_format() {
        let verdict = guard("...", "!!!", &[]);

        assert!(verdict.accepted);
        assert!(verdict.changed_format);
    }

    #[test]
    fn emoji_and_cjk_are_stripped() {
        let words = content_words("Hello 😀 世界 café");

        assert_eq!(
            words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>(),
            ["hello", "café"]
        );
    }

    #[test]
    fn accents_are_preserved() {
        assert_eq!(texts("café"), ["café"]);
        assert_eq!(texts("CAFÉ"), ["café"]);
        assert!(guard("café au lait", "café au lait", &[]).accepted);

        // A decomposed accent stays inside the word rather than splitting it.
        assert_eq!(texts("cafe\u{301}"), ["cafe\u{301}"]);

        // Dropping the accent changes the token; the guard cannot assume it
        // was only a rendering change.
        let verdict = guard("café", "cafe", &[]);
        assert_eq!(verdict.reason, Some(Reject::NewWord("cafe".into())));
    }

    #[test]
    fn word_offsets_point_at_source_bytes() {
        let text = "Hi, CAFÉ 5,000!";
        let words = content_words(text);

        assert_eq!(
            words[0],
            Word {
                text: "hi".into(),
                start: 0,
                end: 2,
            }
        );
        assert_eq!(words[1].text, "café");
        assert_eq!(&text[words[1].start..words[1].end], "CAFÉ");
        assert_eq!(words[2].text, "5000");
        assert_eq!(&text[words[2].start..words[2].end], "5,000");
    }

    #[test]
    fn numbers_group_across_separators() {
        assert_eq!(texts("1,000,000"), ["1000000"]);
        assert_eq!(texts("5 000"), ["5000"]);
        assert_eq!(texts("12,345"), ["12345"]);
        assert_eq!(texts("$5,000 and 5%"), ["5000", "and", "5"]);

        // A four-digit leading group is not a thousands group.
        assert_eq!(texts("1234,567"), ["1234", "567"]);
    }

    #[test]
    fn colon_time_is_semantically_different() {
        assert_eq!(texts("3:30"), ["3", "30"]);
        assert_eq!(texts("330"), ["330"]);

        let verdict = guard("at 3:30", "at 330", &[]);
        assert_eq!(verdict.reason, Some(Reject::NewWord("330".into())));
    }

    #[test]
    fn deletion_at_end_requires_retraction() {
        let rules = "send it now";

        let verdict = guard(rules, "send it", &[]);
        assert_eq!(
            verdict.reason,
            Some(Reject::UnflaggedDeletion("now".into()))
        );

        let verdict = guard(rules, "send it", &[span_of(rules, "now")]);
        assert!(verdict.accepted);
        assert_eq!(verdict.deleted, ["now"]);
    }

    #[test]
    fn long_paragraph_with_three_retracted_deletions() {
        let removed = [10usize, 50, 120];
        let mut source: Vec<String> = (0..200).map(|index| format!("w{index}")).collect();
        for &index in &removed {
            source[index] = "um".into();
        }

        let rules = source.join(" ");
        let words = content_words(&rules);
        let spans: Vec<Range<usize>> = removed
            .iter()
            .map(|&index| words[index].start..words[index].end)
            .collect();
        let candidate = source
            .iter()
            .enumerate()
            .filter(|(index, _)| !removed.contains(index))
            .map(|(_, word)| word.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        let verdict = guard(&rules, &candidate, &spans);

        assert!(verdict.accepted);
        assert_eq!(verdict.deleted, ["um", "um", "um"]);
        assert!(!verdict.changed_format);
    }

    #[test]
    fn unsorted_retractions_are_normalized() {
        let rules = "aa bb cc dd";
        let words = content_words(rules);
        let retracted = [words[2].start..words[2].end, words[1].start..words[1].end];

        let verdict = guard(rules, "aa dd", &retracted);

        assert!(verdict.accepted);
        assert_eq!(verdict.deleted, ["bb", "cc"]);
    }

    #[test]
    fn overlapping_retractions_are_merged() {
        let rules = "aa bb cc dd";
        let words = content_words(rules);
        // Covers `bb cc`, expressed as two overlapping ranges.
        let retracted = [words[1].start..words[2].end, words[2].start..words[2].end];

        let verdict = guard(rules, "aa dd", &retracted);

        assert!(verdict.accepted);
        assert_eq!(verdict.deleted, ["bb", "cc"]);
    }

    #[test]
    fn idempotent_on_sample_texts() {
        let samples = [
            "",
            "...",
            "Hello, world!",
            "Send the report to John on Tuesday.",
            "café 5,000 😀 世界",
            "3:30 PM",
            "I I think we we should wait",
            "newline\nhere",
        ];

        for sample in samples {
            let verdict = guard(sample, sample, &[]);
            assert!(verdict.accepted, "not idempotent for {sample:?}");
            assert!(verdict.deleted.is_empty());
        }
    }

    #[test]
    fn generated_transcripts_are_idempotent_and_reject_surprises() {
        let vocabulary = [
            "alpha", "bravo", "charlie", "delta", "um", "café", "5,000", "3:30", "%",
        ];
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;

        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            state >> 33
        };

        for _ in 0..200 {
            let count = (next() % 12) as usize;
            let mut transcript = String::new();

            for index in 0..count {
                if index > 0 {
                    transcript.push(if next() % 5 == 0 { ',' } else { ' ' });
                }
                let pick = (next() as usize) % vocabulary.len();
                transcript.push_str(vocabulary[pick]);
            }

            let same = guard(&transcript, &transcript, &[]);
            assert!(same.accepted, "not idempotent for {transcript:?}");

            let with_surprise = format!("{transcript} surprise");
            let verdict = guard(&transcript, &with_surprise, &[]);
            assert!(!verdict.accepted, "accepted a surprise in {transcript:?}");
            assert_eq!(
                verdict.reason,
                Some(Reject::NewWord("surprise".into())),
                "wrong reason for {transcript:?}"
            );
        }
    }
}
