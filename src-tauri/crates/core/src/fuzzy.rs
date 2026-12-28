use serde::{Deserialize, Serialize};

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

fn fold(value: char) -> char {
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
