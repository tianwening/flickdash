use serde::{Deserialize, Serialize};
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sensitivity {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchScore {
    pub score: i32,
    pub exact: bool,
    pub positions: Vec<usize>,
}

const NEG: i32 = i32::MIN / 2;
const MAX_QUERY: usize = 64;
const MAX_TEXT: usize = 256;

pub fn is_separator(value: char) -> bool {
    matches!(
        value,
        ' ' | '\t' | '\n' | '\r' | '-' | '_' | '.' | '/' | '\\' | '(' | ')' | '[' | ']' | ','
    )
}

pub(crate) fn fold(value: char) -> char {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    let lowered = value.to_lowercase().next().unwrap_or(value);
    match lowered {
        '\u{3000}' => ' ',
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(lowered as u32 - 0xFEE0).unwrap_or(lowered),
        other => other,
    }
}

pub fn prepare_query(query: &str) -> Vec<char> {
    query
        .chars()
        .map(fold)
        .filter(|value| !is_separator(*value))
        .collect()
}

pub fn threshold(sensitivity: Sensitivity, query_len: usize) -> i32 {
    let length = query_len as i32;
    match sensitivity {
        Sensitivity::Low => 1,
        Sensitivity::Medium => 2 * length,
        Sensitivity::High => 2 * length + 1,
    }
}

fn word_start(text: &[char], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let previous = text[index - 1];
    let current = text[index];
    if is_separator(previous) {
        return true;
    }
    if previous.is_lowercase() && current.is_uppercase() {
        return true;
    }
    if previous.is_ascii_digit() && current.is_alphabetic() {
        return true;
    }
    previous.is_uppercase()
        && current.is_uppercase()
        && text
            .get(index + 1)
            .map(|next| next.is_lowercase())
            .unwrap_or(false)
}

fn points(query_index: usize, text: &[char], index: usize) -> i32 {
    if query_index == 0 && index == 0 {
        return 4;
    }
    if word_start(text, index) {
        return 3;
    }
    2
}

pub fn score(query: &str, text: &str) -> Option<MatchScore> {
    score_prepared(&prepare_query(query), text)
}

fn score_prepared(query_chars: &[char], text: &str) -> Option<MatchScore> {
    if query_chars.is_empty() {
        return Some(MatchScore {
            score: 0,
            exact: false,
            positions: Vec::new(),
        });
    }
    if query_chars.len() > MAX_QUERY {
        return None;
    }
    if query_chars.len() == 1 {
        return score_single_char(query_chars[0], text);
    }

    // Reject misses before allocating the scoring table or collecting characters.
    // Prepared queries contain no separators, so a single pass suffices.
    let mut matched = 0;
    let mut length = 0;
    for value in text.chars().take(MAX_TEXT).map(fold) {
        if !is_separator(value) {
            length += 1;
            if query_chars.get(matched) == Some(&value) {
                matched += 1;
            }
        }
    }
    let exact = length == query_chars.len();
    if matched < query_chars.len() {
        return None;
    }

    let original: Vec<char> = text.chars().take(MAX_TEXT).collect();
    let folded: Vec<char> = original.iter().map(|value| fold(*value)).collect();
    let rows = query_chars.len();
    let columns = folded.len();
    let mut table = vec![NEG; rows * columns];
    let mut back = vec![usize::MAX; rows * columns];

    for index in 0..columns {
        if folded[index] == query_chars[0] {
            table[index] = points(0, &original, index);
        }
    }

    for row in 1..rows {
        let mut gap_best = NEG;
        let mut gap_index = usize::MAX;
        for index in 0..columns {
            if index >= 2 {
                let candidate = table[(row - 1) * columns + index - 2];
                if candidate > gap_best {
                    gap_best = candidate;
                    gap_index = index - 2;
                }
            }
            if folded[index] != query_chars[row] {
                continue;
            }
            let mut best_previous = NEG;
            let mut best_source = usize::MAX;
            if index >= 1 {
                let adjacent = table[(row - 1) * columns + index - 1];
                if adjacent > NEG {
                    best_previous = adjacent;
                    best_source = index - 1;
                }
            }
            if gap_best > NEG && gap_best - 1 > best_previous {
                best_previous = gap_best - 1;
                best_source = gap_index;
            }
            if best_previous <= NEG {
                continue;
            }
            table[row * columns + index] = best_previous + points(row, &original, index);
            back[row * columns + index] = best_source;
        }
    }

    let last_row = rows - 1;
    let mut best_score = NEG;
    let mut best_index = usize::MAX;
    for index in 0..columns {
        let value = table[last_row * columns + index];
        if value > best_score {
            best_score = value;
            best_index = index;
        }
    }
    if best_score <= NEG || best_index == usize::MAX {
        return None;
    }

    let mut positions = Vec::with_capacity(rows);
    let mut row = last_row;
    let mut index = best_index;
    loop {
        positions.push(index);
        if row == 0 {
            break;
        }
        let source = back[row * columns + index];
        if source == usize::MAX {
            break;
        }
        row -= 1;
        index = source;
    }
    positions.reverse();

    Some(MatchScore {
        score: best_score,
        exact,
        positions,
    })
}

#[derive(Default)]
struct ScoreScratch {
    original: Vec<char>,
    folded: Vec<char>,
    previous: Vec<i32>,
    current: Vec<i32>,
}

thread_local! {
    static SCORE_SCRATCH: RefCell<ScoreScratch> = RefCell::new(ScoreScratch::default());
}

/// Score-only variant used while scanning candidate entries: identical scores,
/// exactness and sensitivity threshold as [`matches_prepared`], but it skips
/// the back-pointers, positions and per-call allocations.
pub(crate) fn matches_prepared_score(
    query_chars: &[char],
    text: &str,
    sensitivity: Sensitivity,
) -> Option<(i32, bool)> {
    if query_chars.is_empty() {
        return Some((0, false));
    }
    if query_chars.len() > MAX_QUERY {
        return None;
    }
    if query_chars.len() == 1 {
        if query_chars[0].is_ascii() && text.is_ascii() {
            let target = query_chars[0] as u8;
            let (score, exact) = score_single_char_ascii(target, text)?;
            if exact || score >= threshold(sensitivity, 1) {
                return Some((score, exact));
            }
            return None;
        }
        let matched = score_single_char(query_chars[0], text)?;
        if matched.exact || matched.score >= threshold(sensitivity, 1) {
            return Some((matched.score, matched.exact));
        }
        return None;
    }
    if query_chars.iter().all(|value| value.is_ascii()) && text.is_ascii() {
        return score_ascii(query_chars, text, sensitivity);
    }

    let mut matched = 0usize;
    let mut length = 0usize;
    for value in text.chars().take(MAX_TEXT).map(fold) {
        if !is_separator(value) {
            length += 1;
            if query_chars.get(matched) == Some(&value) {
                matched += 1;
            }
        }
    }
    if matched < query_chars.len() {
        return None;
    }
    let exact = length == query_chars.len();

    SCORE_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        let scratch = &mut *scratch;
        scratch.original.clear();
        scratch.original.extend(text.chars().take(MAX_TEXT));
        scratch.folded.clear();
        scratch
            .folded
            .extend(scratch.original.iter().map(|value| fold(*value)));
        let columns = scratch.folded.len();
        scratch.previous.clear();
        scratch.previous.resize(columns, NEG);
        scratch.current.clear();
        scratch.current.resize(columns, NEG);

        for index in 0..columns {
            if scratch.folded[index] == query_chars[0] {
                scratch.previous[index] = points(0, &scratch.original, index);
            }
        }
        for (row, &query_char) in query_chars.iter().enumerate().skip(1) {
            scratch.current.fill(NEG);
            let mut gap_best = NEG;
            for index in 0..columns {
                if index >= 2 && scratch.previous[index - 2] > gap_best {
                    gap_best = scratch.previous[index - 2];
                }
                if scratch.folded[index] != query_char {
                    continue;
                }
                let mut best_previous = NEG;
                if index >= 1 && scratch.previous[index - 1] > NEG {
                    best_previous = scratch.previous[index - 1];
                }
                if gap_best > NEG && gap_best - 1 > best_previous {
                    best_previous = gap_best - 1;
                }
                if best_previous <= NEG {
                    continue;
                }
                scratch.current[index] = best_previous + points(row, &scratch.original, index);
            }
            std::mem::swap(&mut scratch.previous, &mut scratch.current);
        }
        let best_score = scratch.previous.iter().copied().max().unwrap_or(NEG);
        if best_score <= NEG {
            return None;
        }
        if exact || best_score >= threshold(sensitivity, query_chars.len()) {
            Some((best_score, exact))
        } else {
            None
        }
    })
}

fn is_separator_byte(byte: u8) -> bool {
    matches!(
        byte,
        b' ' | b'\t'
            | b'\n'
            | b'\r'
            | b'-'
            | b'_'
            | b'.'
            | b'/'
            | b'\\'
            | b'('
            | b')'
            | b'['
            | b']'
            | b','
    )
}

fn word_start_ascii(bytes: &[u8], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let previous = bytes[index - 1];
    let current = bytes[index];
    if is_separator_byte(previous) {
        return true;
    }
    if previous.is_ascii_lowercase() && current.is_ascii_uppercase() {
        return true;
    }
    if previous.is_ascii_digit() && current.is_ascii_alphabetic() {
        return true;
    }
    previous.is_ascii_uppercase()
        && current.is_ascii_uppercase()
        && bytes
            .get(index + 1)
            .map(|next| next.is_ascii_lowercase())
            .unwrap_or(false)
}

fn points_ascii(query_index: usize, bytes: &[u8], index: usize) -> i32 {
    if query_index == 0 && index == 0 {
        return 4;
    }
    if word_start_ascii(bytes, index) {
        return 3;
    }
    2
}

/// Stack-only scorer for ASCII queries and texts. It produces the same score
/// as the general DP without the character buffers or heap allocations.
fn score_ascii(query_chars: &[char], text: &str, sensitivity: Sensitivity) -> Option<(i32, bool)> {
    let mut query = [0u8; MAX_QUERY];
    let query_len = query_chars.len();
    for (slot, value) in query.iter_mut().zip(query_chars) {
        *slot = *value as u8;
    }
    let raw = text.as_bytes();
    let bytes = &raw[..raw.len().min(MAX_TEXT)];

    let mut matched = 0usize;
    let mut length = 0usize;
    for &byte in bytes {
        if is_separator_byte(byte) {
            continue;
        }
        length += 1;
        if matched < query_len && byte.to_ascii_lowercase() == query[matched] {
            matched += 1;
        }
    }
    if matched < query_len {
        return None;
    }
    let exact = length == query_len;

    let columns = bytes.len();
    let mut previous = [NEG; MAX_TEXT];
    let mut current = [NEG; MAX_TEXT];
    for index in 0..columns {
        if bytes[index].to_ascii_lowercase() == query[0] {
            previous[index] = points_ascii(0, bytes, index);
        }
    }
    for (row, &query_char) in query.iter().take(query_len).enumerate().skip(1) {
        current[..columns].fill(NEG);
        let mut gap_best = NEG;
        for index in 0..columns {
            if index >= 2 && previous[index - 2] > gap_best {
                gap_best = previous[index - 2];
            }
            if bytes[index].to_ascii_lowercase() != query_char {
                continue;
            }
            let mut best_previous = NEG;
            if index >= 1 && previous[index - 1] > NEG {
                best_previous = previous[index - 1];
            }
            if gap_best > NEG && gap_best - 1 > best_previous {
                best_previous = gap_best - 1;
            }
            if best_previous <= NEG {
                continue;
            }
            current[index] = best_previous + points_ascii(row, bytes, index);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    let best_score = previous[..columns].iter().copied().max().unwrap_or(NEG);
    if best_score <= NEG {
        return None;
    }
    if exact || best_score >= threshold(sensitivity, query_len) {
        Some((best_score, exact))
    } else {
        None
    }
}

fn score_single_char(target: char, text: &str) -> Option<MatchScore> {
    let mut best: Option<(usize, i32)> = None;
    let mut folded_length = 0usize;
    let mut previous: Option<char> = None;
    let mut chars = text.chars().take(MAX_TEXT).peekable();
    let mut index = 0usize;
    while let Some(raw) = chars.next() {
        let folded = fold(raw);
        if is_separator(folded) {
            previous = Some(raw);
            index += 1;
            continue;
        }
        folded_length += 1;
        if folded == target {
            let score = match previous {
                None => 4,
                Some(prev) => {
                    let next = chars.peek().copied();
                    if is_separator(prev)
                        || (prev.is_lowercase() && raw.is_uppercase())
                        || (prev.is_ascii_digit() && raw.is_alphabetic())
                        || (prev.is_uppercase()
                            && raw.is_uppercase()
                            && next.map(|value| value.is_lowercase()).unwrap_or(false))
                    {
                        3
                    } else {
                        2
                    }
                }
            };
            if best.is_none_or(|(_, current)| score > current) {
                best = Some((index, score));
            }
        }
        if folded_length >= 2 && best.is_some_and(|(_, score)| score >= 3) {
            break;
        }
        previous = Some(raw);
        index += 1;
    }
    let (position, score) = best?;
    Some(MatchScore {
        score,
        exact: folded_length == 1,
        positions: vec![position],
    })
}

fn score_single_char_ascii(target: u8, text: &str) -> Option<(i32, bool)> {
    let raw = text.as_bytes();
    let bytes = &raw[..raw.len().min(MAX_TEXT)];
    let target = target.to_ascii_lowercase();
    let mut best: Option<i32> = None;
    let mut length = 0usize;
    for (index, &byte) in bytes.iter().enumerate() {
        if is_separator_byte(byte) {
            continue;
        }
        length += 1;
        if byte.to_ascii_lowercase() == target {
            let score = if index == 0 {
                4
            } else if word_start_ascii(bytes, index) {
                3
            } else {
                2
            };
            if best.is_none_or(|current| score > current) {
                best = Some(score);
            }
        }
        if length >= 2 && best.is_some_and(|score| score >= 3) {
            break;
        }
    }
    let score = best?;
    Some((score, length == 1))
}

pub fn matches(query: &str, text: &str, sensitivity: Sensitivity) -> Option<MatchScore> {
    matches_prepared(&prepare_query(query), text, sensitivity)
}

pub(crate) fn matches_prepared(
    query: &[char],
    text: &str,
    sensitivity: Sensitivity,
) -> Option<MatchScore> {
    let result = score_prepared(query, text)?;
    if result.exact {
        return Some(result);
    }
    let query_len = query.len();
    if query_len == 0 || result.score >= threshold(sensitivity, query_len) {
        Some(result)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_ignores_case_and_separators() {
        let result = score("XCODE", "Xcode").expect("match");
        assert!(result.exact);
        let spaced = score("vs code", "Visual Studio Code");
        assert!(spaced.is_some());
    }

    #[test]
    fn empty_query_matches_everything() {
        let result = score("", "anything").expect("match");
        assert_eq!(result.score, 0);
        assert!(result.positions.is_empty());
    }

    #[test]
    fn non_subsequence_is_rejected() {
        assert!(score("zzz", "Xcode").is_none());
        assert!(score("edoc", "Xcode").is_none());
    }

    #[test]
    fn score_only_matches_full_scoring_across_samples() {
        let texts = [
            "",
            "a",
            "a test",
            "banana",
            "banana Apple",
            "x_a B",
            "foo-m",
            "search-worker",
            "Visual Studio Code",
            "Xcode",
            "文档设计.md",
            "Résumé 报告.MD",
            "src/main.rs",
        ];
        let queries = [
            "a", "z", "m", "fn", "code", "worker", "doc", "设计", "ff", "vm",
        ];
        for text in texts {
            for query in queries {
                let prepared = prepare_query(query);
                for sensitivity in [Sensitivity::Low, Sensitivity::Medium, Sensitivity::High] {
                    let full = matches_prepared(&prepared, text, sensitivity)
                        .map(|matched| (matched.score, matched.exact));
                    let quick = matches_prepared_score(&prepared, text, sensitivity);
                    assert_eq!(
                        full, quick,
                        "query={query:?} text={text:?} sensitivity={sensitivity:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn single_char_shortcut_keeps_boundaries_exactness_and_positions() {
        let exact = score("a", "a").unwrap();
        assert_eq!(exact.score, 4);
        assert!(exact.exact);
        assert_eq!(exact.positions, vec![0]);

        let middle = score("a", "banana").unwrap();
        assert_eq!(middle.score, 2);
        assert!(!middle.exact);
        assert_eq!(middle.positions, vec![1]);

        let after_separator = score("m", "foo-m").unwrap();
        assert_eq!(after_separator.score, 3);
        assert_eq!(after_separator.positions, vec![4]);

        let camel = score("c", "myCode").unwrap();
        assert_eq!(camel.score, 3);
        let acro = score("b", "A Bc").unwrap();
        assert_eq!(acro.score, 3);
        let later_boundary = score("a", "banana Apple").unwrap();
        assert_eq!(later_boundary.score, 3);
        assert_eq!(later_boundary.positions, vec![7]);

        assert!(matches("z", "abc", Sensitivity::High).is_none());
        assert!(matches("z", "zebra", Sensitivity::High).is_some());
    }

    #[test]
    fn contiguous_mid_word_run_scores_two_per_char() {
        let result = score("code", "Xcode").expect("match");
        assert_eq!(result.score, 8);
        assert_eq!(result.positions, vec![1, 2, 3, 4]);
    }

    #[test]
    fn word_starts_score_three() {
        let result = score("vsc", "Visual Studio Code").expect("match");
        assert_eq!(result.score, 8);
        assert_eq!(result.positions, vec![0, 7, 14]);
    }

    #[test]
    fn gap_costs_one_point() {
        let result = score("vscode", "Visual Studio Code").expect("match");
        assert_eq!(result.positions, vec![0, 7, 14, 15, 16, 17]);
        assert_eq!(result.score, 14);
    }

    #[test]
    fn camel_case_and_digit_boundaries_start_words() {
        assert_eq!(score("stack", "OrbStack").expect("match").score, 11);
        assert_eq!(score("password", "1Password").expect("match").score, 17);
        assert_eq!(score("edit", "BBEdit").expect("match").score, 9);
    }

    #[test]
    fn sensitivity_filters_weak_hits() {
        let weak = score("csb", "Accessibility Inspector").expect("alignment exists");
        assert_eq!(weak.score, 4);
        assert!(matches("csb", "Accessibility Inspector", Sensitivity::Low).is_some());
        assert!(matches("csb", "Accessibility Inspector", Sensitivity::Medium).is_none());
        assert!(matches("csb", "Accessibility Inspector", Sensitivity::High).is_none());

        assert!(matches("code", "Xcode", Sensitivity::Medium).is_some());
        assert!(matches("code", "Xcode", Sensitivity::High).is_none());
        assert!(matches("vsc", "Visual Studio Code", Sensitivity::High).is_some());
        assert!(matches("chrome", "Google Chrome", Sensitivity::High).is_some());
    }

    #[test]
    fn exact_match_passes_every_sensitivity() {
        assert!(matches("xcode", "Xcode", Sensitivity::High).is_some());
    }

    #[test]
    fn cjk_matches_directly_without_romanization() {
        let result = score("微信", "微信").expect("match");
        assert!(result.exact);
        assert!(score("weixin", "微信").is_none());
    }

    #[test]
    fn full_width_and_case_folding() {
        assert!(score("ＡＢＣ", "abc").expect("match").exact);
    }

    #[test]
    fn overlong_query_is_rejected() {
        let query = "a".repeat(MAX_QUERY + 1);
        assert!(score(&query, &"a".repeat(MAX_QUERY + 1)).is_none());
    }
}
