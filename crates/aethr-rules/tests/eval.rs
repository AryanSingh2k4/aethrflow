//! Eval corpus runner + hand-rolled property tests.
//!
//! The corpus lives in `tests/cases/*.yaml` next to this file and is loaded
//! with `std::fs` + `serde_yaml` (the only dev dependencies). Every case is an
//! exact-output assertion; the summary is printed per file and any failure
//! fails the test.

use std::fs;
use std::path::{Path, PathBuf};

use aethr_rules::{clean, clean_with_dictionary, ProfileTag, RuleConfig};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Case {
    name: String,
    profile: String,
    input: String,
    expect: String,
    #[serde(default)]
    must_change: bool,
}

fn profile(tag: &str) -> ProfileTag {
    match tag.trim().to_ascii_lowercase().as_str() {
        "chat" => ProfileTag::Chat,
        "email" => ProfileTag::Email,
        "prose" => ProfileTag::Prose,
        "code" => ProfileTag::Code,
        "terminal" => ProfileTag::Terminal,
        "search" => ProfileTag::Search,
        "generic" => ProfileTag::Generic,
        other => panic!("unknown profile {other:?}"),
    }
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("cases")
}

fn case_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("tests/cases exists")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("yaml"))
        .collect();
    files.sort();
    files
}

fn load_cases() -> Vec<(String, Vec<Case>)> {
    case_files()
        .into_iter()
        .map(|path| {
            let label = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("?")
                .to_string();
            let text = fs::read_to_string(&path).expect("read yaml");
            let cases: Vec<Case> = serde_yaml::from_str(&text).expect("parse yaml");
            (label, cases)
        })
        .collect()
}

fn cfg_for(tag: &str) -> RuleConfig {
    RuleConfig::for_profile(profile(tag))
}

#[test]
fn eval_corpus_passes() {
    let all = load_cases();
    let mut total = 0usize;
    let mut failures = 0usize;

    for (file, cases) in &all {
        let mut passed = 0usize;
        for case in cases {
            let out = clean(&case.input, &cfg_for(&case.profile));
            let ok = out.text == case.expect && (!case.must_change || out.text != case.input);
            if ok {
                passed += 1;
            } else {
                failures += 1;
                eprintln!(
                    "FAIL [{file}] {}\n  profile: {}\n  input:    {:?}\n  expect:   {:?}\n  actual:   {:?}\n  fixes:    {:?}",
                    case.name, case.profile, case.input, case.expect, out.text, out.fixes
                );
            }
        }
        total += cases.len();
        eprintln!("{file}: {passed}/{} passed", cases.len());
    }

    eprintln!("eval total: {}/{} passed", total - failures, total);
    assert_eq!(failures, 0, "eval corpus failures: {failures}");
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// A tiny deterministic LCG, so generated cases are reproducible on every
/// platform and run.
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() as usize) % items.len()]
    }
}

fn profiles() -> [ProfileTag; 7] {
    [
        ProfileTag::Chat,
        ProfileTag::Email,
        ProfileTag::Prose,
        ProfileTag::Code,
        ProfileTag::Terminal,
        ProfileTag::Search,
        ProfileTag::Generic,
    ]
}

/// Lowercase alphabetic content runs (length >= 3), splitting camelCase
/// boundaries. Number units like "PM" are intentionally below the length
/// threshold; digits and punctuation are not content words.
fn content_words(text: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;

    for ch in text.chars() {
        if ch.is_alphabetic() {
            if let Some(p) = prev {
                if p.is_lowercase() && ch.is_uppercase() && !cur.is_empty() {
                    runs.push(std::mem::take(&mut cur));
                }
            }
            cur.push(ch);
            prev = Some(ch);
        } else {
            if !cur.is_empty() {
                runs.push(std::mem::take(&mut cur));
            }
            prev = None;
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }

    runs.into_iter()
        .map(|r| r.to_lowercase())
        .filter(|r| r.chars().count() >= 3)
        .collect()
}

fn is_subsequence(needle: &[String], haystack: &[String]) -> bool {
    let mut h = 0usize;
    for n in needle {
        while h < haystack.len() && haystack[h] != *n {
            h += 1;
        }
        if h == haystack.len() {
            return false;
        }
        h += 1;
    }
    true
}

#[test]
fn property_idempotence_over_corpus_and_generated() {
    for (_file, cases) in load_cases() {
        for case in cases {
            let cfg = cfg_for(&case.profile);
            let once = clean(&case.input, &cfg).text;
            let twice = clean(&once, &cfg).text;
            assert_eq!(
                once.trim_end(),
                twice.trim_end(),
                "idempotence failed for {:?} ({})",
                case.input,
                case.profile
            );
        }
    }

    // 200 generated strings, cycling through every profile.
    let words = [
        "hello",
        "world",
        "um",
        "uh",
        "you",
        "know",
        "sort",
        "of",
        "I",
        "we",
        "should",
        "scratch",
        "that",
        "never",
        "mind",
        "wait",
        "no",
        "sorry",
        "actually",
        "five",
        "thirty",
        "thousand",
        "new",
        "line",
        "paragraph",
        "period",
        "comma",
        "foo",
        "bar",
        "dot",
        "com",
        "slash",
        "dash",
        "open",
        "paren",
        "close",
        "quote",
        "unquote",
        "john",
        "at",
        "gmail",
        "camel",
        "case",
        "snake",
        "all",
        "caps",
        "the",
        "report",
        "is",
        "ready",
        "emails",
        "from",
        "mary",
    ];
    let punct = [
        ",", ".", "?", "!", ":", ";", "\n", "\"", "(", ")", "-", "/", "@", "…",
    ];
    let ps = profiles();
    let mut rng = Lcg::new(0x5EED_1234_ABCD_0001);

    for n in 0..200usize {
        let mut s = String::new();
        let len = 1 + (rng.next() as usize % 24);
        for k in 0..len {
            if k > 0 {
                s.push(' ');
            }
            s.push_str(rng.pick(&words));
            if rng.next().is_multiple_of(7) {
                s.push_str(rng.pick(&punct));
            }
        }
        let cfg = RuleConfig::for_profile(ps[n % ps.len()]);
        let once = clean(&s, &cfg).text;
        let twice = clean(&once, &cfg).text;
        assert_eq!(
            once.trim_end(),
            twice.trim_end(),
            "idempotence failed on generated {s:?} ({:?})",
            cfg.profile
        );
    }
}

#[test]
fn property_no_invention_over_corpus() {
    for (file, cases) in load_cases() {
        for case in cases {
            let out = clean(&case.input, &cfg_for(&case.profile));
            let input_words = content_words(&case.input);
            let output_words = content_words(&out.text);
            assert!(
                is_subsequence(&output_words, &input_words),
                "invented/reordered content in [{file}] {}: input {input_words:?}, output {output_words:?} (text {:?})",
                case.name,
                out.text
            );
        }
    }
}

#[test]
fn property_no_panic_on_random_unicode() {
    let pool: Vec<char> = concat!(
        "abcdefghijklmnopqrstuvwxyz",
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "0123456789",
        " \t\r\n.,!?;:'\"-_/\\@#()[]{}",
        "éüñß世界日本語",
        "مرحبا",
        "😀🎉👩‍👩‍👧‍👦",
        "\u{0301}\u{200B}\u{202E}\u{00A0}"
    )
    .chars()
    .collect();

    let mut rng = Lcg::new(0xC0FF_EE00_1234_5678);
    for _ in 0..500 {
        let len = (rng.next() as usize) % 160;
        let mut s = String::new();
        for _ in 0..len {
            s.push(*rng.pick(&pool));
        }

        for p in profiles() {
            let cfg = RuleConfig::for_profile(p);
            let out = clean(&s, &cfg);
            assert!(out.text.is_char_boundary(out.text.len()));
            for r in &out.retracted {
                assert!(r.start < r.end, "empty/backwards range in {s:?}");
                assert!(r.end <= s.len(), "range past end in {s:?}");
                assert!(
                    s.is_char_boundary(r.start) && s.is_char_boundary(r.end),
                    "non-char-boundary range {r:?} in {s:?}"
                );
            }
        }
    }
}

#[test]
fn property_no_panic_on_extremes() {
    let long = "hello world ".repeat(2_000);
    for p in profiles() {
        let cfg = RuleConfig::for_profile(p);
        let out = clean(&long, &cfg);
        assert!(!out.text.is_empty());
        let _ = clean("", &cfg);
        let _ = clean("\n\n\n", &cfg);
        let _ = clean("😀", &cfg);
        let _ = clean("مرحبا بالعالم", &cfg);
    }
}

#[test]
fn dictionary_api_is_whole_word_and_idempotent() {
    let dict = vec![(
        "Kubernetes".to_string(),
        vec!["kuberneties".to_string(), "cube er netties".to_string()],
    )];
    let cfg = RuleConfig::for_profile(ProfileTag::Prose);
    let out = clean_with_dictionary("we use kuberneties daily", &cfg, &dict);
    assert_eq!(out.text, "We use Kubernetes daily.");
    let again = clean_with_dictionary(&out.text, &cfg, &dict);
    assert_eq!(again.text.trim_end(), out.text.trim_end());

    // Not a substring match.
    let out = clean_with_dictionary("kubernetiesish", &cfg, &dict);
    assert_eq!(out.text, "Kubernetiesish.");
}
