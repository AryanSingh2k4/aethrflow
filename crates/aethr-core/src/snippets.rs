//! Expand whole spoken phrases exactly once, before cleanup.

fn word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn matches_at(text: &str, start: usize, trigger: &str) -> Option<usize> {
    if trigger.starts_with(word) && text[..start].ends_with(word) {
        return None;
    }
    // Keep offsets in the original string. Unicode case conversion can
    // change the byte length of a character (for example, İ).
    let mut rest = text[start..].chars();
    for expected in trigger.chars() {
        let actual = rest.next()?;
        if actual != expected && !actual.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    if trigger.ends_with(word) && rest.as_str().starts_with(word) {
        return None;
    }
    Some(text.len() - rest.as_str().len())
}

/// At each position the longest matching trigger wins. Inserted text is
/// literal, even if it contains another trigger or the original phrase.
pub fn expand_snippets(text: &str, snippets: &[(String, String)]) -> String {
    let mut phrases: Vec<_> = snippets
        .iter()
        .map(|(trigger, value)| (trigger.trim(), value))
        .filter(|(trigger, value)| !trigger.is_empty() && !value.is_empty())
        .collect();
    if phrases.is_empty() {
        return text.to_owned();
    }
    phrases.sort_by_key(|(trigger, _)| std::cmp::Reverse(trigger.chars().count()));

    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, _) in text.char_indices() {
        if start < cursor {
            continue;
        }
        for (trigger, value) in &phrases {
            if let Some(end) = matches_at(text, start, trigger) {
                result.push_str(&text[cursor..start]);
                result.push_str(value);
                cursor = end;
                break;
            }
        }
    }
    result.push_str(&text[cursor..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_partial_words_and_accepts_adjacent_punctuation() {
        let phrases = [("id".into(), "42".into())];
        assert_eq!(
            expand_snippets("Idea, paid, id_name. ID? id!", &phrases),
            "Idea, paid, id_name. 42? 42!"
        );
    }

    #[test]
    fn longest_phrase_wins_and_insertions_are_literal() {
        let phrases = [
            ("name".into(), "Taylor".into()),
            (" my name ".into(), "Name: $1".into()),
            ("".into(), "ignored".into()),
        ];
        assert_eq!(
            expand_snippets("My name, name.", &phrases),
            "Name: $1, Taylor."
        );
    }

    #[test]
    fn non_ascii_matches_do_not_shift_following_offsets() {
        let phrases = [("café".into(), "coffee".into()), ("k".into(), "kay".into())];
        assert_eq!(
            expand_snippets("İ CAFÉ K café", &phrases),
            "İ coffee kay coffee"
        );
    }
}
