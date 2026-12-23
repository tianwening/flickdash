//! Text snippets: the model, the keyword trigger and the placeholder expander.
//!
//! Everything here is pure. The values a placeholder stands for — the date, the
//! time, the clipboard — are *injected* by the caller, so no expansion ever
//! reads the system clipboard or the clock on its own.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::fuzzy::{self, MatchScore, Sensitivity};

/// Longest body a snippet may have. Snippets are typed out, so a huge body is
/// a mistake rather than a use case.
pub const MAX_BODY_CHARS: usize = 8_192;
/// Longest trigger keyword.
pub const MAX_KEYWORD_CHARS: usize = 64;
/// Longest snippet name.
pub const MAX_NAME_CHARS: usize = 120;
/// Placeholder nesting is bounded so a body that refers to itself cannot make
/// the expander recurse forever.
const MAX_NESTING: usize = 8;

/// The case transform a placeholder argument is run through.
///
/// The order of the variants is the order the panel cycles through when the
/// user holds shift and presses an arrow on a selected placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaseTransform {
    Upper,
    Lower,
    Title,
    Capitalize,
    Snake,
    Kebab,
    Camel,
}

impl CaseTransform {
    pub fn as_str(self) -> &'static str {
        match self {
            CaseTransform::Upper => "upper",
            CaseTransform::Lower => "lower",
            CaseTransform::Title => "title",
            CaseTransform::Capitalize => "capitalize",
            CaseTransform::Snake => "snake",
            CaseTransform::Kebab => "kebab",
            CaseTransform::Camel => "camel",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "upper" => Some(CaseTransform::Upper),
            "lower" => Some(CaseTransform::Lower),
            "title" => Some(CaseTransform::Title),
            "capitalize" => Some(CaseTransform::Capitalize),
            "snake" => Some(CaseTransform::Snake),
            "kebab" => Some(CaseTransform::Kebab),
            "camel" => Some(CaseTransform::Camel),
            _ => None,
        }
    }

    /// All transforms in cycling order.
    pub fn all() -> [CaseTransform; 7] {
        [
            CaseTransform::Upper,
            CaseTransform::Lower,
            CaseTransform::Title,
            CaseTransform::Capitalize,
            CaseTransform::Snake,
            CaseTransform::Kebab,
            CaseTransform::Camel,
        ]
    }

    /// The next transform in the cycle. Used by the panel when the user keeps
    /// pressing the case shortcut.
    pub fn next(self) -> CaseTransform {
        let all = CaseTransform::all();
        let position = all.iter().position(|value| *value == self).unwrap_or(0);
        all[(position + 1) % all.len()]
    }

    pub fn apply(self, value: &str) -> String {
        match self {
            CaseTransform::Upper => value.to_uppercase(),
            CaseTransform::Lower => value.to_lowercase(),
            CaseTransform::Capitalize => capitalize(value),
            CaseTransform::Title => words(value)
                .into_iter()
                .map(|word| capitalize(&word))
                .collect::<Vec<String>>()
                .join(" "),
            CaseTransform::Snake => words(value).join("_"),
            CaseTransform::Kebab => words(value).join("-"),
            CaseTransform::Camel => camel(&words(value)),
        }
    }
}

/// Splits a value into lowercase words, breaking on separators and on camel
/// case boundaries, so `helloWorld`, `hello_world` and `Hello World` all give
/// the same two words.
fn words(value: &str) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    let mut current = String::new();
    let characters: Vec<char> = value.chars().collect();
    for (index, character) in characters.iter().enumerate() {
        if !character.is_alphanumeric() {
            if !current.is_empty() {
                result.push(current.to_lowercase());
                current.clear();
            }
            continue;
        }
        let previous_is_lower = index > 0 && characters[index - 1].is_lowercase();
        let boundary = character.is_uppercase() && previous_is_lower;
        if boundary && !current.is_empty() {
            result.push(current.to_lowercase());
            current.clear();
        }
        current.push(*character);
    }
    if !current.is_empty() {
        result.push(current.to_lowercase());
    }
    result
}

fn capitalize(value: &str) -> String {
    let mut characters = value.chars();
    match characters.next() {
        Some(first) => {
            let mut result: String = first.to_uppercase().collect();
            result.extend(characters);
            result
        }
        None => String::new(),
    }
}

fn camel(words: &[String]) -> String {
    let mut result = String::new();
    for (index, word) in words.iter().enumerate() {
        if index == 0 {
            result.push_str(word);
        } else {
            result.push_str(&capitalize(word));
        }
    }
    result
}

/// The values placeholders are filled from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpansionContext {
    /// What `{date}` stands for. The application layer formats it from the
    /// local clock; the model never reads the clock itself.
    pub date: String,
    /// What `{time}` stands for.
    pub time: String,
    /// What `{clipboard}` stands for: the injected clipboard text, never a
    /// read of the real clipboard.
    pub clipboard: String,
    /// Additional named values, for example `{user}` or `{selection}`.
    pub values: BTreeMap<String, String>,
}

impl ExpansionContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_date(mut self, date: impl Into<String>) -> Self {
        self.date = date.into();
        self
    }

    pub fn with_time(mut self, time: impl Into<String>) -> Self {
        self.time = time.into();
        self
    }

    pub fn with_clipboard(mut self, clipboard: impl Into<String>) -> Self {
        self.clipboard = clipboard.into();
        self
    }

    pub fn with_value(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(name.into(), value.into());
        self
    }

    /// The value a plain placeholder name stands for, if it is known.
    fn lookup(&self, name: &str) -> Option<&str> {
        match name {
            "date" => Some(self.date.as_str()),
            "time" => Some(self.time.as_str()),
            "clipboard" => Some(self.clipboard.as_str()),
            "cursor" => Some(""),
            other => self.values.get(other).map(String::as_str),
        }
    }
}

/// The result of expanding a snippet body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expansion {
    /// The text to type out.
    pub text: String,
    /// Where the caret belongs, as a character offset into `text`. `None` when
    /// the body has no `{cursor}` marker.
    pub cursor: Option<usize>,
}

impl Expansion {
    /// The cursor offset, clamped to the text so a caller can index it
    /// directly. Falls back to the end of the text.
    pub fn cursor_or_end(&self) -> usize {
        let length = self.text.chars().count();
        self.cursor.map(|value| value.min(length)).unwrap_or(length)
    }
}

/// Finds the byte index of the `}` that closes the `{` at `start`.
///
/// Braces may nest (`{upper:{clipboard}}`) and a backslash escapes the next
/// character, so `\}` does not close anything.
fn matching_brace(body: &str, start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (index, character) in body[start..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + index);
                }
            }
            _ => {}
        }
    }
    None
}

/// Expands a snippet body.
///
/// The rules, in the order they are applied:
/// - `\{`, `\}` and `\\` are the escapes for a literal brace or backslash.
/// - `{cursor}` expands to nothing and records the caret offset. Only the
///   first marker counts; a second one is left as it is written.
/// - `{name}` expands to the injected value of `name`.
/// - `{transform:argument}` runs the argument through a case transform. The
///   argument is expanded first, so transforms nest.
/// - A placeholder that is none of the above — unknown name, unknown
///   transform, unbalanced braces — is copied into the output exactly as it
///   was written, so a user never loses text they typed.
pub fn expand(body: &str, context: &ExpansionContext) -> Expansion {
    let mut text = String::with_capacity(body.len());
    let mut cursor: Option<usize> = None;
    expand_into(body, context, &mut text, &mut cursor, 0);
    Expansion { text, cursor }
}

fn expand_into(
    body: &str,
    context: &ExpansionContext,
    text: &mut String,
    cursor: &mut Option<usize>,
    depth: usize,
) {
    let mut index = 0usize;
    let characters: Vec<(usize, char)> = body.char_indices().collect();
    while index < characters.len() {
        let (start, character) = characters[index];
        if character == '\\' {
            if let Some(&(_, next)) = characters.get(index + 1) {
                if matches!(next, '{' | '}' | '\\') {
                    text.push(next);
                    index += 2;
                    continue;
                }
            }
            text.push(character);
            index += 1;
            continue;
        }
        if character != '{' {
            text.push(character);
            index += 1;
            continue;
        }
        // A brace that is not closed, or that closes past the end, is text.
        let Some(close) = matching_brace(body, start) else {
            text.push(character);
            index += 1;
            continue;
        };
        let inner_start = start + '{'.len_utf8();
        let inner = &body[inner_start..close];
        let raw = &body[start..=close];
        let consumed = characters
            .iter()
            .position(|(offset, _)| *offset > close)
            .unwrap_or(characters.len());

        if inner.is_empty() {
            text.push_str(raw);
            index = consumed;
            continue;
        }

        let (head, argument) = match inner.split_once(':') {
            Some((head, argument)) => (head, Some(argument)),
            None => (inner, None),
        };

        if head == "cursor" && argument.is_none() {
            match cursor {
                None => {
                    *cursor = Some(text.chars().count());
                    index = consumed;
                    continue;
                }
                // Only one caret is possible, so a second marker stays as it
                // was written and the user can see it.
                Some(_) => {
                    text.push_str(raw);
                    index = consumed;
                    continue;
                }
            }
        }

        if let (Some(argument), Some(transform)) = (argument, CaseTransform::parse(head.trim())) {
            if depth >= MAX_NESTING {
                text.push_str(raw);
                index = consumed;
                continue;
            }
            let mut nested = String::new();
            let mut nested_cursor: Option<usize> = None;
            expand_into(
                argument,
                context,
                &mut nested,
                &mut nested_cursor,
                depth + 1,
            );
            let transformed = transform.apply(&nested);
            // A transform that keeps the character count also keeps the caret
            // offset inside it. Anything else (snake_case adds underscores)
            // puts the caret at the end of what was inserted.
            let offset = match nested_cursor {
                Some(inner_offset) if transformed.chars().count() == nested.chars().count() => {
                    text.chars().count() + inner_offset
                }
                _ => text.chars().count() + transformed.chars().count(),
            };
            if cursor.is_none() && nested_cursor.is_some() {
                *cursor = Some(offset);
            }
            text.push_str(&transformed);
            index = consumed;
            continue;
        }

        if argument.is_none() {
            if let Some(value) = context.lookup(head) {
                text.push_str(value);
                index = consumed;
                continue;
            }
        }

        // Unknown name, unknown transform, or a value used with an argument:
        // keep it exactly as written.
        text.push_str(raw);
        index = consumed;
    }
}

/// Checks a snippet before it is stored. The same rules apply in the panel and
/// in the database, so a stored snippet always has a usable trigger.
pub fn validate(name: &str, keyword: &str, body: &str) -> Result<(), &'static str> {
    let name = name.trim();
    let keyword = keyword.trim();
    if name.is_empty() {
        return Err("error.snippet.name_required");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("error.snippet.name_too_long");
    }
    if keyword.is_empty() {
        return Err("error.snippet.keyword_required");
    }
    if keyword.chars().count() > MAX_KEYWORD_CHARS {
        return Err("error.snippet.keyword_too_long");
    }
    // A trigger is typed as one continuous run. Leading and trailing spaces are
    // forgiven because a form field often carries them, but a space *inside*
    // the keyword means it is not a trigger, and a control character never is
    // one either.
    if keyword
        .chars()
        .any(|value| value.is_whitespace() || value.is_control())
    {
        return Err("error.snippet.keyword_whitespace");
    }
    if keyword.chars().any(|value| matches!(value, '{' | '}')) {
        return Err("error.snippet.keyword_braces");
    }
    if body.is_empty() {
        return Err("error.snippet.body_required");
    }
    if body.chars().count() > MAX_BODY_CHARS {
        return Err("error.snippet.body_too_long");
    }
    Ok(())
}

/// One stored snippet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub id: String,
    pub name: String,
    /// What the user types to trigger the snippet. Compared without ASCII
    /// case, so `;sig` and `;SIG` are the same trigger.
    pub keyword: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Snippet {
    /// Builds a snippet with a stable id derived from its keyword.
    pub fn new(
        name: impl Into<String>,
        keyword: impl Into<String>,
        body: impl Into<String>,
        now: i64,
    ) -> Result<Snippet, &'static str> {
        let name = name.into();
        let keyword = keyword.into();
        let body = body.into();
        validate(&name, &keyword, &body)?;
        // The trigger is compared without ASCII case everywhere, so the id is
        // derived the same way: `;sig` and `;SIG` have to be one snippet.
        let id = crate::store::stable_id("snippet", &[&keyword.trim().to_lowercase(), name.trim()]);
        Ok(Snippet {
            id,
            name: name.trim().to_string(),
            keyword: keyword.trim().to_string(),
            body,
            created_at: now,
            updated_at: now,
        })
    }

    /// Expands the body against the injected values.
    pub fn expand(&self, context: &ExpansionContext) -> Expansion {
        expand(&self.body, context)
    }

    /// Whether this snippet answers the given trigger text. The trigger has to
    /// be the whole keyword: a partial match would fire while the user is
    /// still typing.
    pub fn matches_trigger(&self, text: &str) -> bool {
        self.keyword.eq_ignore_ascii_case(text.trim())
    }
}

/// What storing a snippet did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SnippetOutcome {
    /// The snippet was written.
    Saved { id: String },
    /// Another snippet already uses this keyword. Nothing was written.
    Conflict { existing_id: String },
}

/// A snippet together with its match score, in the shape the panel needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedSnippet {
    pub snippet: Snippet,
    pub score: i32,
    pub exact: bool,
    /// Match positions inside the snippet name, for highlighting.
    pub positions: Vec<usize>,
}

/// Sorts matches the same way the command list is sorted: an exact hit wins,
/// then the score, then the name so the order is stable.
pub fn sort_ranked(items: &mut [RankedSnippet]) {
    items.sort_by(|left, right| {
        right
            .exact
            .cmp(&left.exact)
            .then(right.score.cmp(&left.score))
            .then(
                left.snippet
                    .name
                    .to_lowercase()
                    .cmp(&right.snippet.name.to_lowercase()),
            )
            .then(left.snippet.id.cmp(&right.snippet.id))
    });
}

/// The snippet list, in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnippetLibrary {
    snippets: Vec<Snippet>,
}

impl SnippetLibrary {
    pub fn new(snippets: Vec<Snippet>) -> Self {
        let mut library = SnippetLibrary { snippets };
        library.snippets.sort_by(|left, right| {
            left.keyword
                .to_lowercase()
                .cmp(&right.keyword.to_lowercase())
                .then(left.id.cmp(&right.id))
        });
        library
    }

    pub fn len(&self) -> usize {
        self.snippets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.snippets.is_empty()
    }

    pub fn snippets(&self) -> &[Snippet] {
        &self.snippets
    }

    pub fn find(&self, id: &str) -> Option<&Snippet> {
        self.snippets.iter().find(|snippet| snippet.id == id)
    }

    /// The snippet a trigger text fires, if any.
    pub fn by_keyword(&self, text: &str) -> Option<&Snippet> {
        self.snippets
            .iter()
            .find(|snippet| snippet.matches_trigger(text))
    }

    /// Inserts or replaces a snippet.
    ///
    /// A keyword belongs to exactly one snippet: when another one already uses
    /// it, the conflict is reported and nothing changes, so the caller can tell
    /// the user which snippet owns the word.
    pub fn upsert(&mut self, snippet: Snippet, now: i64) -> SnippetOutcome {
        let conflict = self
            .snippets
            .iter()
            .find(|existing| {
                existing.id != snippet.id && existing.keyword.eq_ignore_ascii_case(&snippet.keyword)
            })
            .map(|existing| existing.id.clone());
        if let Some(existing_id) = conflict {
            return SnippetOutcome::Conflict { existing_id };
        }
        let mut snippet = snippet;
        snippet.updated_at = now.max(snippet.updated_at);
        let id = snippet.id.clone();
        match self
            .snippets
            .iter()
            .position(|existing| existing.id == snippet.id)
        {
            Some(position) => {
                let created_at = self.snippets[position].created_at;
                snippet.created_at = created_at.min(snippet.created_at);
                self.snippets[position] = snippet;
            }
            None => self.snippets.push(snippet),
        }
        self.snippets.sort_by(|left, right| {
            left.keyword
                .to_lowercase()
                .cmp(&right.keyword.to_lowercase())
                .then(left.id.cmp(&right.id))
        });
        SnippetOutcome::Saved { id }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.snippets.len();
        self.snippets.retain(|snippet| snippet.id != id);
        before != self.snippets.len()
    }

    /// Fuzzy search over names and keywords, with the same matching rules and
    /// the same sensitivity as the command list.
    pub fn search(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        limit: usize,
    ) -> Vec<RankedSnippet> {
        let trimmed = query.trim();
        let prepared = fuzzy::prepare_query(trimmed);
        let mut results = Vec::new();
        for snippet in &self.snippets {
            let name_match = fuzzy::matches_prepared(&prepared, &snippet.name, sensitivity);
            let keyword_match = fuzzy::matches_prepared(&prepared, &snippet.keyword, sensitivity);
            // The highlight positions come from the name, so they are read
            // before the better of the two matches is chosen.
            let positions = name_match
                .as_ref()
                .map(|value| value.positions.clone())
                .unwrap_or_default();
            let best = match (&name_match, &keyword_match) {
                (None, None) => {
                    if trimmed.is_empty() {
                        Some(MatchScore {
                            score: 0,
                            exact: false,
                            positions: Vec::new(),
                        })
                    } else {
                        None
                    }
                }
                (Some(name), Some(keyword)) => {
                    if (keyword.exact, keyword.score) > (name.exact, name.score) {
                        keyword_match.clone()
                    } else {
                        name_match.clone()
                    }
                }
                (Some(_), None) => name_match.clone(),
                (None, Some(_)) => keyword_match.clone(),
            };
            let Some(best) = best else { continue };
            results.push(RankedSnippet {
                snippet: snippet.clone(),
                score: best.score,
                exact: best.exact,
                positions,
            });
        }
        sort_ranked(&mut results);
        results.truncate(limit);
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> ExpansionContext {
        ExpansionContext::new()
            .with_date("2026-12-20")
            .with_time("23:41")
            .with_clipboard("注入的剪贴板文本")
            .with_value("user", "jerry")
    }

    fn snippet(name: &str, keyword: &str, body: &str) -> Snippet {
        Snippet::new(name, keyword, body, 10).expect("snippet")
    }

    #[test]
    fn known_placeholders_are_filled_from_the_context() {
        let expansion = expand("日期 {date} 时间 {time}", &context());
        assert_eq!(expansion.text, "日期 2026-12-20 时间 23:41");
        assert_eq!(expansion.cursor, None);
        assert_eq!(
            expand("{clipboard}", &context()).text,
            "注入的剪贴板文本",
            "the clipboard value is injected, never read"
        );
        assert_eq!(expand("{user}", &context()).text, "jerry");
    }

    #[test]
    fn an_unknown_placeholder_is_kept_as_written() {
        let context = context();
        assert_eq!(expand("{nope}", &context).text, "{nope}");
        assert_eq!(expand("a {unknown} b", &context).text, "a {unknown} b");
        assert_eq!(expand("{}", &context).text, "{}");
        assert_eq!(expand("{date:extra}", &context).text, "{date:extra}");
        assert_eq!(expand("{shout:{date}}", &context).text, "{shout:{date}}");
        assert_eq!(
            expand("unbalanced {date", &context).text,
            "unbalanced {date"
        );
        assert_eq!(expand("trailing }", &context).text, "trailing }");
        assert_eq!(expand("\\{date\\}", &context).text, "{date}");
        assert_eq!(expand("back\\\\slash", &context).text, "back\\slash");
    }

    #[test]
    fn the_cursor_marker_reports_a_character_offset() {
        let expansion = expand("Hello {cursor}!", &context());
        assert_eq!(expansion.text, "Hello !");
        assert_eq!(expansion.cursor, Some(6));
        assert_eq!(expansion.cursor_or_end(), 6);

        let leading = expand("{cursor}text", &context());
        assert_eq!(leading.cursor, Some(0));
        let trailing = expand("text{cursor}", &context());
        assert_eq!(trailing.text, "text");
        assert_eq!(trailing.cursor_or_end(), 4);

        // A CJK body still counts characters, not bytes.
        let chinese = expand("你好{cursor}世界", &context());
        assert_eq!(chinese.text, "你好世界");
        assert_eq!(chinese.cursor, Some(2));
    }

    #[test]
    fn only_the_first_cursor_marker_moves_the_caret() {
        let expansion = expand("a{cursor}b{cursor}c", &context());
        assert_eq!(expansion.text, "ab{cursor}c");
        assert_eq!(expansion.cursor, Some(1));
    }

    #[test]
    fn values_expanded_before_the_cursor_shift_its_offset() {
        let expansion = expand("[{clipboard}]{cursor}", &context());
        assert_eq!(expansion.text, "[注入的剪贴板文本]");
        assert_eq!(expansion.cursor, Some(expansion.text.chars().count()));
    }

    #[test]
    fn case_transforms_apply_to_their_argument() {
        let context = context();
        assert_eq!(expand("{upper:abc}", &context).text, "ABC");
        assert_eq!(expand("{lower:ABC}", &context).text, "abc");
        assert_eq!(
            expand("{capitalize:hello world}", &context).text,
            "Hello world"
        );
        assert_eq!(expand("{title:hello world}", &context).text, "Hello World");
        assert_eq!(expand("{snake:helloWorld}", &context).text, "hello_world");
        assert_eq!(expand("{kebab:Hello World}", &context).text, "hello-world");
        assert_eq!(expand("{camel:hello_world}", &context).text, "helloWorld");
        assert_eq!(
            expand("{upper:{clipboard}}", &context).text,
            "注入的剪贴板文本"
        );
    }

    #[test]
    fn transforms_nest_and_stay_bounded() {
        let context = context();
        assert_eq!(
            expand("{title:{snake:helloWorld again}}", &context).text,
            "Hello World Again"
        );
        // Nine levels of nesting. The bound is eight, so the innermost
        // placeholder is kept literally instead of recursing forever, and the
        // levels around it still run.
        let mut deep = "x".to_string();
        for _ in 0..9 {
            deep = format!("{{upper:{deep}}}");
        }
        assert_eq!(expand(&deep, &context).text, "{UPPER:X}");
    }

    #[test]
    fn a_cursor_inside_a_length_preserving_transform_keeps_its_offset() {
        let expansion = expand("{upper:ab{cursor}cd}!", &context());
        assert_eq!(expansion.text, "ABCD!");
        assert_eq!(expansion.cursor, Some(2));
    }

    #[test]
    fn a_cursor_inside_a_length_changing_transform_lands_after_it() {
        let expansion = expand("{snake:hello{cursor}World}!", &context());
        assert_eq!(expansion.text, "hello_world!");
        assert_eq!(expansion.cursor, Some("hello_world".chars().count()));
    }

    #[test]
    fn transform_names_cycle() {
        let mut transform = CaseTransform::Upper;
        let mut seen = vec![transform];
        for _ in 1..CaseTransform::all().len() {
            transform = transform.next();
            seen.push(transform);
        }
        assert_eq!(seen, CaseTransform::all());
        assert_eq!(CaseTransform::Camel.next(), CaseTransform::Upper);
        for transform in CaseTransform::all() {
            assert_eq!(CaseTransform::parse(transform.as_str()), Some(transform));
        }
        assert_eq!(CaseTransform::parse("Upper"), None);
        assert_eq!(CaseTransform::parse(""), None);
    }

    #[test]
    fn words_split_on_separators_and_camel_case() {
        assert_eq!(words("helloWorld"), vec!["hello", "world"]);
        assert_eq!(words("hello_world"), vec!["hello", "world"]);
        assert_eq!(words("Hello World"), vec!["hello", "world"]);
        assert_eq!(words("  spaced--out  "), vec!["spaced", "out"]);
        assert_eq!(words("备忘录"), vec!["备忘录"]);
        assert!(words("").is_empty());
        assert_eq!(words("123"), vec!["123"]);
    }

    #[test]
    fn validation_rejects_unusable_snippets() {
        assert!(validate("签名", ";sig", "正文").is_ok());
        // Surrounding whitespace is forgiven, because a form field carries it.
        assert!(validate("签名", "  ;sig  ", "正文").is_ok());
        assert!(validate("", ";sig", "正文").is_err());
        assert!(validate("   ", ";sig", "正文").is_err());
        assert!(validate("签名", "", "正文").is_err());
        assert!(validate("签名", "   ", "正文").is_err());
        assert!(validate("签名", "a b", "正文").is_err());
        assert!(validate("签名", ";si\tg", "正文").is_err());
        // A newline in the middle of the keyword is not a trigger. One at the
        // end is trimmed away, so ";\n" simply becomes the trigger ";".
        assert!(validate("签名", ";\nsg", "正文").is_err());
        assert!(validate("签名", ";\n", "正文").is_ok());
        assert!(validate("签名", "{x}", "正文").is_err());
        assert!(validate("签名", ";sig", "").is_err());
        assert!(validate(&"n".repeat(MAX_NAME_CHARS + 1), ";sig", "正文").is_err());
        assert!(validate("签名", &"k".repeat(MAX_KEYWORD_CHARS + 1), "正文").is_err());
        assert!(validate("签名", ";sig", &"b".repeat(MAX_BODY_CHARS + 1)).is_err());
        assert!(validate("签名", ";sig", &"b".repeat(MAX_BODY_CHARS)).is_ok());
    }

    #[test]
    fn a_snippet_expands_through_its_own_body() {
        let item = snippet("邮件签名", ";sig", "Best,\n{user}{cursor}");
        let expansion = item.expand(&context());
        assert_eq!(expansion.text, "Best,\njerry");
        assert_eq!(expansion.cursor, Some(expansion.text.chars().count()));
    }

    #[test]
    fn ids_are_stable_for_the_same_keyword_and_name() {
        let first = snippet("签名", ";sig", "a");
        let second = Snippet::new("签名", ";SIG", "b", 99).expect("snippet");
        assert_eq!(first.id, second.id);
        assert_ne!(first.id, snippet("签名", ";other", "a").id);
        assert!(first.id.starts_with("snippet:"));
    }

    #[test]
    fn the_trigger_is_the_whole_keyword() {
        let item = snippet("签名", ";sig", "a");
        assert!(item.matches_trigger(";sig"));
        assert!(item.matches_trigger("  ;SIG  "));
        assert!(!item.matches_trigger(";si"));
        assert!(!item.matches_trigger(";signature"));
        assert!(!item.matches_trigger(""));
    }

    #[test]
    fn a_keyword_belongs_to_one_snippet() {
        let mut library = SnippetLibrary::new(Vec::new());
        let first = snippet("签名", ";sig", "a");
        let first_id = first.id.clone();
        assert_eq!(
            library.upsert(first.clone(), 11),
            SnippetOutcome::Saved {
                id: first_id.clone()
            }
        );
        let rival = Snippet::new("别的签名", ";SIG", "b", 12).expect("snippet");
        assert_eq!(
            library.upsert(rival, 12),
            SnippetOutcome::Conflict {
                existing_id: first_id.clone()
            }
        );
        assert_eq!(library.len(), 1);

        let edited = Snippet {
            body: "更新后的正文".to_string(),
            updated_at: 5,
            ..first.clone()
        };
        assert_eq!(
            library.upsert(edited.clone(), 20),
            SnippetOutcome::Saved {
                id: first_id.clone()
            }
        );
        assert_eq!(library.len(), 1);
        let stored = library.find(&first_id).expect("present");
        assert_eq!(stored.body, "更新后的正文");
        assert_eq!(stored.created_at, 10, "the creation time survives an edit");
        assert_eq!(stored.updated_at, 20);

        assert!(library.remove(&first_id));
        assert!(!library.remove(&first_id));
        assert!(library.is_empty());
    }

    #[test]
    fn the_library_answers_a_keyword_and_searches_by_name() {
        let library = SnippetLibrary::new(vec![
            snippet("邮件签名", ";sig", "Best,"),
            snippet("地址", ";addr", " somewhere"),
            snippet("Standup", "std", "yesterday"),
        ]);
        assert_eq!(library.len(), 3);
        assert_eq!(
            library.by_keyword(";sig").map(|item| item.name.as_str()),
            Some("邮件签名")
        );
        assert_eq!(
            library.by_keyword(";SIG").map(|item| item.name.as_str()),
            Some("邮件签名")
        );
        assert!(library.by_keyword(";missing").is_none());

        let results = library.search("sig", Sensitivity::Medium, 10);
        assert!(!results.is_empty());
        assert_eq!(results[0].snippet.keyword, ";sig");
        assert!(results[0].positions.is_empty(), "the hit is in the keyword");

        // Typing the whole keyword is an exact hit, which outranks a fuzzy one.
        let results = library.search(";sig", Sensitivity::Medium, 10);
        assert!(results[0].exact);
        assert_eq!(results[0].snippet.keyword, ";sig");

        let results = library.search("stand", Sensitivity::Medium, 10);
        assert_eq!(results[0].snippet.name, "Standup");
        assert!(!results[0].positions.is_empty(), "the name is highlighted");

        assert!(library.search("zzz", Sensitivity::Medium, 10).is_empty());
        assert_eq!(library.search("", Sensitivity::Medium, 2).len(), 2);
        assert_eq!(library.search("", Sensitivity::Medium, 10).len(), 3);
    }

    #[test]
    fn an_exact_hit_beats_a_higher_fuzzy_score() {
        let mut items = vec![
            RankedSnippet {
                snippet: snippet("alpha", "zzz", "a"),
                score: 40,
                exact: false,
                positions: Vec::new(),
            },
            RankedSnippet {
                snippet: snippet("beta", "sig", "b"),
                score: 10,
                exact: true,
                positions: Vec::new(),
            },
        ];
        sort_ranked(&mut items);
        assert_eq!(items[0].snippet.name, "beta");
    }

    #[test]
    fn serialization_round_trips() {
        let original = snippet("签名", ";sig", "正文 {cursor}");
        let json = serde_json::to_string(&original).expect("serialize");
        let restored: Snippet = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, original);

        let expansion = expand("{cursor}正文", &context());
        let json = serde_json::to_string(&expansion).expect("serialize");
        let restored: Expansion = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, expansion);

        let outcome = SnippetOutcome::Conflict {
            existing_id: "snippet:1".to_string(),
        };
        let json = serde_json::to_string(&outcome).expect("serialize");
        assert_eq!(
            serde_json::from_str::<SnippetOutcome>(&json).expect("deserialize"),
            outcome
        );
    }
}
