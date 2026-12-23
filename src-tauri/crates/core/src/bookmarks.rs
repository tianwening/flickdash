use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fuzzy;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub browser: String,
    pub profile: String,
    pub title: String,
    pub url: String,
    pub folder_path: String,
    pub date_added: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkMatch {
    pub bookmark: Bookmark,
    pub score: i32,
    pub domain: String,
}

/// Returns true only for `http://` and `https://` URLs with a non-empty host.
pub fn is_allowed_bookmark_url(url: &str) -> bool {
    let trimmed = url.trim();
    let rest = if let Some(after) = trimmed.strip_prefix("https://") {
        after
    } else if let Some(after) = trimmed.strip_prefix("http://") {
        after
    } else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.contains(char::is_whitespace)
}

/// Extracts the host/domain portion of an `http`/`https` URL for matching and display.
pub fn extract_domain(url: &str) -> String {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.to_lowercase()
}

/// Parses a Chromium-family `Bookmarks` JSON document.
/// Supports UTF-8 BOM, walks `roots` recursively, and skips empty titles or
/// disallowed (non-`http`/`https`) URLs.
pub fn parse_chromium_bookmarks(browser: &str, profile: &str, raw: &str) -> Result<Vec<Bookmark>, String> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let value: Value = serde_json::from_str(text).map_err(|err| format!("invalid json: {err}"))?;
    let Some(roots) = value.get("roots").and_then(Value::as_object) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (root_name, node) in roots {
        if node.is_object() {
            walk_chromium_node(browser, profile, node, root_name, &mut out);
        }
    }
    Ok(out)
}

fn walk_chromium_node(
    browser: &str,
    profile: &str,
    node: &Value,
    folder_path: &str,
    out: &mut Vec<Bookmark>,
) {
    let kind = node.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "url" {
        let title = node
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let url = node
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if title.is_empty() || !is_allowed_bookmark_url(url) {
            return;
        }
        let node_id = node.get("id").and_then(Value::as_str).unwrap_or("0");
        let date_added = node
            .get("date_added")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<i64>().ok())
            .or_else(|| node.get("date_added").and_then(Value::as_i64));
        out.push(Bookmark {
            id: format!("{browser}:{profile}:{node_id}"),
            browser: browser.to_string(),
            profile: profile.to_string(),
            title: title.to_string(),
            url: url.to_string(),
            folder_path: folder_path.to_string(),
            date_added,
        });
        return;
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        let name = node
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let next_folder = if folder_path.is_empty() {
            name.to_string()
        } else if name.is_empty() {
            folder_path.to_string()
        } else {
            format!("{folder_path} / {name}")
        };
        for child in children {
            walk_chromium_node(browser, profile, child, &next_folder, out);
        }
    }
}

/// Reads Firefox bookmarks from a `places.sqlite` file using a read-only
/// temporary snapshot so an active browser is never locked or modified.
pub fn read_firefox_bookmarks(profile: &str, places_path: &Path) -> Result<Vec<Bookmark>, String> {
    if !places_path.is_file() {
        return Ok(Vec::new());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let base = std::env::temp_dir().join(format!(
        "flickdash-places-{}-{stamp}.sqlite",
        std::process::id()
    ));
    let snapshot = base;
    std::fs::copy(places_path, &snapshot).map_err(|err| format!("copy failed: {err}"))?;
    let wal_src = places_path.with_extension("sqlite-wal");
    let wal_dst = snapshot.with_extension("sqlite-wal");
    if wal_src.is_file() {
        let _ = std::fs::copy(&wal_src, &wal_dst);
    }
    let shm_src = places_path.with_extension("sqlite-shm");
    let shm_dst = snapshot.with_extension("sqlite-shm");
    if shm_src.is_file() {
        let _ = std::fs::copy(&shm_src, &shm_dst);
    }
    let result = read_firefox_snapshot(&snapshot, profile);
    let _ = std::fs::remove_file(&snapshot);
    let _ = std::fs::remove_file(&wal_dst);
    let _ = std::fs::remove_file(&shm_dst);
    result
}

fn read_firefox_snapshot(snapshot: &Path, profile: &str) -> Result<Vec<Bookmark>, String> {
    let conn = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|err| format!("open snapshot failed: {err}"))?;

    let mut folders: HashMap<i64, (i64, String)> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, parent, COALESCE(title, '') FROM moz_bookmarks WHERE type = 2")
            .map_err(|err| format!("query folders failed: {err}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|err| format!("read folders failed: {err}"))?;
        for row in rows.flatten() {
            folders.insert(row.0, (row.1, row.2));
        }
    }

    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.parent, COALESCE(b.title, ''), p.url, b.dateAdded
             FROM moz_bookmarks b
             JOIN moz_places p ON b.fk = p.id
             WHERE b.type = 1",
        )
        .map_err(|err| format!("query bookmarks failed: {err}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        })
        .map_err(|err| format!("read bookmarks failed: {err}"))?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (id, parent, raw_title, raw_url, date_added) = row;
        let title = raw_title.trim();
        let url = raw_url.trim();
        if title.is_empty() || !is_allowed_bookmark_url(url) {
            continue;
        }
        let folder_path = build_firefox_folder_path(&folders, parent);
        out.push(Bookmark {
            id: format!("firefox:{profile}:{id}"),
            browser: "firefox".to_string(),
            profile: profile.to_string(),
            title: title.to_string(),
            url: url.to_string(),
            folder_path,
            date_added,
        });
    }
    Ok(out)
}

fn build_firefox_folder_path(folders: &HashMap<i64, (i64, String)>, start: i64) -> String {
    let mut parts = Vec::new();
    let mut current = start;
    let mut guard = 0;
    while let Some((parent, title)) = folders.get(&current) {
        guard += 1;
        if guard > 32 {
            break;
        }
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            parts.push(trimmed.to_string());
        }
        if *parent == current || *parent <= 0 {
            break;
        }
        current = *parent;
    }
    parts.reverse();
    parts.join(" / ")
}

/// Searches bookmarks by title and domain using the core fuzzy scorer.
pub fn search_bookmarks(items: &[Bookmark], query: &str, limit: usize) -> Vec<BookmarkMatch> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return items
            .iter()
            .take(limit)
            .map(|bookmark| BookmarkMatch {
                domain: extract_domain(&bookmark.url),
                bookmark: bookmark.clone(),
                score: 0,
            })
            .collect();
    }

    let mut scored: Vec<(i32, usize)> = Vec::new();
    for (idx, bookmark) in items.iter().enumerate() {
        let title_score = fuzzy::score(trimmed, &bookmark.title).map(|m| m.score);
        let domain = extract_domain(&bookmark.url);
        let domain_score = fuzzy::score(trimmed, &domain).map(|m| m.score - 2);
        let best = match (title_score, domain_score) {
            (Some(t), Some(d)) => Some(t.max(d)),
            (Some(t), None) => Some(t),
            (None, Some(d)) => Some(d),
            (None, None) => None,
        };
        if let Some(score) = best {
            scored.push((score, idx));
        }
    }

    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| items[left.1].title.cmp(&items[right.1].title))
    });

    scored
        .into_iter()
        .take(limit)
        .map(|(score, idx)| {
            let bookmark = items[idx].clone();
            BookmarkMatch {
                domain: extract_domain(&bookmark.url),
                bookmark,
                score,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn parses_chromium_json_with_bom_and_filters_unsafe_urls() {
        let json = "\u{feff}{\
            \"roots\": {\
                \"bookmark_bar\": {\
                    \"type\": \"folder\",\
                    \"name\": \"Bookmarks Bar\",\
                    \"children\": [\
                        {\"id\": \"1\", \"type\": \"url\", \"name\": \"Rust Lang\", \"url\": \"https://www.rust-lang.org\", \"date_added\": \"133000\"},\
                        {\"id\": \"2\", \"type\": \"url\", \"name\": \"Bad JS\", \"url\": \"javascript:alert(1)\"},\
                        {\"id\": \"3\", \"type\": \"url\", \"name\": \"\", \"url\": \"https://empty.example\"},\
                        {\
                            \"type\": \"folder\",\
                            \"name\": \"Dev\",\
                            \"children\": [\
                                {\"id\": \"4\", \"type\": \"url\", \"name\": \"Docs\", \"url\": \"http://docs.rs\"}\
                            ]\
                        }\
                    ]\
                }\
            }\
        }";

        let parsed = parse_chromium_bookmarks("chrome", "Default", json).expect("parse");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "Rust Lang");
        assert_eq!(parsed[0].folder_path, "bookmark_bar / Bookmarks Bar");
        assert_eq!(parsed[0].date_added, Some(133000));
        assert_eq!(parsed[1].title, "Docs");
        assert_eq!(parsed[1].folder_path, "bookmark_bar / Bookmarks Bar / Dev");
    }

    #[test]
    fn reads_firefox_places_sqlite_snapshot() {
        let dir = crate::fixture_dir();
        let db_path = dir.path().join("places.sqlite");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT);
             CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, title TEXT, dateAdded INTEGER);
             INSERT INTO moz_places VALUES (1, 'https://developer.mozilla.org/en-US/docs');
             INSERT INTO moz_places VALUES (2, 'javascript:void(0)');
             INSERT INTO moz_bookmarks VALUES (10, 2, NULL, 0, 'Bookmarks Menu', 1);
             INSERT INTO moz_bookmarks VALUES (11, 2, NULL, 10, 'Reference', 2);
             INSERT INTO moz_bookmarks VALUES (12, 1, 1, 11, 'MDN Web Docs', 170000);
             INSERT INTO moz_bookmarks VALUES (13, 1, 2, 11, 'Unsafe', 170001);",
        )
        .unwrap();
        drop(conn);

        let items = read_firefox_bookmarks("abc.default-release", &db_path).expect("read");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "MDN Web Docs");
        assert_eq!(items[0].folder_path, "Bookmarks Menu / Reference");
        assert_eq!(items[0].url, "https://developer.mozilla.org/en-US/docs");
    }

    #[test]
    fn searches_title_and_domain_and_meets_10k_budget() {
        let mut items = Vec::with_capacity(10_000);
        for i in 0..10_000 {
            items.push(Bookmark {
                id: format!("b:{i}"),
                browser: "chrome".into(),
                profile: "Default".into(),
                title: if i == 42 {
                    "Flickdash Documentation".into()
                } else {
                    format!("Sample Bookmark {i}")
                },
                url: format!("https://site-{i}.example.com/page"),
                folder_path: "Bar".into(),
                date_added: Some(i as i64),
            });
        }
        let hits = search_bookmarks(&items, "flickdash", 10);
        assert_eq!(hits[0].bookmark.title, "Flickdash Documentation");

        let domain_hits = search_bookmarks(&items, "site-42.example.com", 10);
        assert_eq!(domain_hits[0].bookmark.id, "b:42");

        let start = Instant::now();
        let _ = search_bookmarks(&items, "bookmark", 50);
        let elapsed = start.elapsed();
        assert!(
            elapsed.as_millis() < 200,
            "10k bookmark search took {} ms in test mode",
            elapsed.as_millis()
        );
    }
}
