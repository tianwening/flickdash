use serde::{Deserialize, Serialize};

const MAX_TITLE_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub daily_date: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

pub fn validate_daily_date(value: &str) -> Result<String, &'static str> {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err("error.notes.invalid_date");
    }
    let year_ok = bytes[0..4].iter().all(|byte| byte.is_ascii_digit());
    let month_ok = bytes[5..7].iter().all(|byte| byte.is_ascii_digit());
    let day_ok = bytes[8..10].iter().all(|byte| byte.is_ascii_digit());
    if !year_ok || !month_ok || !day_ok {
        return Err("error.notes.invalid_date");
    }
    let month: u32 = trimmed[5..7]
        .parse()
        .map_err(|_| "error.notes.invalid_date")?;
    let day: u32 = trimmed[8..10]
        .parse()
        .map_err(|_| "error.notes.invalid_date")?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err("error.notes.invalid_date");
    }
    Ok(trimmed.to_string())
}

pub fn derive_note_title(content: &str, daily_date: Option<&str>) -> String {
    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(MAX_TITLE_CHARS).collect();
        }
    }
    daily_date
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("")
        .to_string()
}

pub fn search_notes<'a>(notes: &'a [Note], query: &str) -> Vec<&'a Note> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return notes.iter().collect();
    }
    notes
        .iter()
        .filter(|note| {
            note.title.to_lowercase().contains(&needle)
                || note.content.to_lowercase().contains(&needle)
                || note
                    .daily_date
                    .as_deref()
                    .map(|date| date.to_lowercase().contains(&needle))
                    .unwrap_or(false)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_note(id: &str, title: &str, content: &str, daily_date: Option<&str>) -> Note {
        Note {
            id: id.to_string(),
            title: title.to_string(),
            content: content.to_string(),
            daily_date: daily_date.map(str::to_string),
            pinned: false,
            created_at: 100,
            updated_at: 100,
        }
    }

    #[test]
    fn derives_title_from_first_non_empty_line() {
        assert_eq!(
            derive_note_title("\n   Hello World  \nSecond", None),
            "Hello World"
        );
        assert_eq!(
            derive_note_title("   \n\t", Some("2026-12-25")),
            "2026-12-25"
        );
        assert_eq!(derive_note_title("   ", None), "");
    }

    #[test]
    fn caps_long_titles_at_max_chars() {
        let long = "a".repeat(MAX_TITLE_CHARS + 20);
        assert_eq!(
            derive_note_title(&long, None).chars().count(),
            MAX_TITLE_CHARS
        );
    }

    #[test]
    fn validates_daily_date_format() {
        assert_eq!(
            validate_daily_date("2026-12-25"),
            Ok("2026-12-25".to_string())
        );
        assert!(validate_daily_date("2026/12/25").is_err());
        assert!(validate_daily_date("2026-13-01").is_err());
        assert!(validate_daily_date("2026-12-32").is_err());
        assert!(validate_daily_date("not-a-date").is_err());
    }

    #[test]
    fn filters_notes_case_insensitively() {
        let notes = vec![
            sample_note("1", "Grocery", "Buy milk and eggs", None),
            sample_note("2", "2026-12-25", "Standup notes", Some("2026-12-25")),
        ];
        assert_eq!(search_notes(&notes, "").len(), 2);
        assert_eq!(search_notes(&notes, "MILK").len(), 1);
        assert_eq!(search_notes(&notes, "2026-12").len(), 1);
        assert!(search_notes(&notes, "missing").is_empty());
    }
}
