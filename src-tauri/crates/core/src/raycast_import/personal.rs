//! Only named sections are read. Personal text stays in backend operations.
use super::*;
use crate::clipboard::{
    default_sensitive_rules, ClipboardEntry, ClipboardLimits, ClipboardPolicy, RuleAction,
    SourceApp,
};
use crate::store::stable_id;
use crate::window_layout::{tile, Insets, LayoutCommand, Rect};
use crate::workspace::{
    Placement, WindowIdentity, Workspace, WorkspaceDisplay, WorkspaceWindow, MAX_NAME_CHARS,
    MAX_WINDOWS, MAX_WORKSPACES, RELATIVE_SIZE,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CurrentPersonal {
    pub policy: ClipboardPolicy,
    pub clips: HashMap<String, usize>,
    pub note_ids: HashSet<String>,
    pub note_contents: HashSet<String>,
    pub layouts: HashMap<String, String>,
}

impl CurrentPersonal {
    pub fn remember_note(&mut self, id: String, content: &str) {
        self.note_ids.insert(id);
        self.note_contents.insert(fingerprint(&[content]));
    }
}

pub(super) fn tagged_category(row: &serde_json::Map<String, Value>) -> Option<ImportCategory> {
    ["category", "type", "kind"].iter().find_map(|key| {
        match row.get(*key)?.as_str()?.to_ascii_lowercase().as_str() {
            "note" | "notes" => Some(ImportCategory::Notes),
            "clipboard" | "clipboarditem" | "clipboardhistory" => Some(ImportCategory::Clipboard),
            "windowlayout" | "windowlayouts" => Some(ImportCategory::Layouts),
            _ => None,
        }
    })
}

pub(super) fn read(root: &mut Value, parsed: &mut ParsedExport) {
    use ImportCategory::*;
    for (key, category) in [
        ("clipboardHistory", Clipboard),
        ("clipboardItems", Clipboard),
        ("clipboard", Clipboard),
        ("notes", Notes),
        ("windowLayouts", Layouts),
        ("windowManagementLayouts", Layouts),
    ] {
        let Some(section) = root.get_mut(key) else {
            continue;
        };
        let rows = if section.is_array() {
            section.take()
        } else {
            let Some(inner) = [
                "items", "entries", "records", "data", "notes", "layouts", "history",
            ]
            .into_iter()
            .find(|field| section[*field].is_array()) else {
                continue;
            };
            section[inner].take()
        };
        if let Value::Array(items) = rows {
            parsed
                .personal
                .extend(items.into_iter().map(|row| (category, row)));
        }
    }
}

const UNSUPPORTED: &str = "import.personal.unsupported";
const CAPACITY: &str = "import.personal.capacity";
const PROTECTED: &str = "import.personal.protected";
const DUPLICATE: &str = "import.status.duplicate";
const CONFLICT: &str = "import.status.conflict";
type ResultRow = Result<ImportOperation, &'static str>;

fn field(row: &Value, keys: &[&str]) -> Option<String> {
    first_string(row.as_object()?, keys)
}

fn pinned(row: &Value) -> bool {
    row["isPinned"] == true || row["pinned"] == true
}

fn protected(row: &Value) -> bool {
    [
        "sensitive",
        "isSensitive",
        "isPassword",
        "isConcealed",
        "concealed",
        "confidential",
        "private",
        "isPrivate",
        "isSecret",
        "isTransient",
        "isConfidential",
        "isProtected",
        "isHidden",
        "isDeleted",
    ]
    .iter()
    .any(|key| row[*key] == true || row[*key] == 1)
        || ["type", "kind", "contentType"].iter().any(|key| {
            row[*key].as_str().is_some_and(|kind| {
                let kind = kind.to_ascii_lowercase();
                ["password", "concealed", "secret", "credential"]
                    .iter()
                    .any(|word| kind.contains(word))
            })
        })
}

fn body(row: &Value) -> Option<String> {
    row.as_str()
        .map(str::to_owned)
        .or_else(|| field(row, &["text", "plainText", "markdown", "content", "body"]))
        .or_else(|| field(&row["content"], &["text", "plainText", "markdown"]))
        .filter(|text| !text.trim().is_empty() && !text.contains('\0'))
}

fn timestamp(row: &Value, now: i64, offset: i64) -> i64 {
    [
        "updatedAt",
        "lastUsedAt",
        "copiedAt",
        "createdAt",
        "timestamp",
    ]
    .iter()
    .find_map(|key| row[*key].as_i64())
    .map(|t| if t >= 1_000_000_000_000 { t / 1000 } else { t })
    .filter(|t| *t > 0 && *t <= now)
    .unwrap_or_else(|| now.saturating_sub(offset))
}

fn clipboard(row: &Value, saved: &mut CurrentPersonal, now: i64, offset: i64) -> ResultRow {
    // Manual imports are independent of the background capture switch.
    let rules = &saved.policy.rules;
    let mut allowed = !rules
        .iter()
        .any(|rule| rule.action == RuleAction::AllowOnly);
    for source in [
        "source",
        "sourceApp",
        "sourceApplicationName",
        "sourceApplicationBundleIdentifier",
        "sourceAppName",
        "appName",
        "application",
        "sourceApplication",
        "bundleIdentifier",
        "sourceBundleIdentifier",
        "sourceAppBundleIdentifier",
        "applicationBundleIdentifier",
    ] {
        let Some(value) = row.get(source) else {
            continue;
        };
        let app = SourceApp {
            process_name: value
                .as_str()
                .map(str::to_owned)
                .or_else(|| field(value, &["name", "processName"]))
                .unwrap_or_default(),
            bundle_id: field(value, &["bundleIdentifier", "bundleId", "id"]),
        };
        for rule in rules.iter().filter(|rule| rule.matches(&app)) {
            match rule.action {
                RuleAction::Exclude => return Err(PROTECTED),
                RuleAction::AllowOnly => allowed = true,
            }
        }
    }
    let retention = saved.policy.retention;
    let time = timestamp(row, now, offset);
    if !allowed
        || (retention.expires_by_age()
            && !pinned(row)
            && now.saturating_sub(time) > retention.max_age_seconds)
    {
        return Err(PROTECTED);
    }
    for part in [row, &row["content"]] {
        for name in ["kind", "type", "contentType"] {
            if let Some(kind) = part.get(name) {
                if !matches!(
                    kind.as_str()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .as_str(),
                    "text"
                        | "clipboard"
                        | "clipboarditem"
                        | "clipboardhistory"
                        | "string"
                        | "plaintext"
                        | "plain-text"
                        | "text/plain"
                        | "public.utf8-plain-text"
                        | "url"
                        | "link"
                        | "code"
                        | "color"
                ) {
                    return Err(UNSUPPORTED);
                }
            }
        }
    }
    let entry = ClipboardEntry::text(
        body(row)
            .or_else(|| field(row, &["url", "string"]))
            .ok_or(UNSUPPORTED)?,
        time,
    )
    .with_pinned(pinned(row));
    if saved.clips.contains_key(&entry.content_hash) {
        return Err(DUPLICATE);
    }
    let limits = ClipboardLimits::default();
    let free = saved
        .clips
        .values()
        .fold(limits.max_bytes, |n, size| n.saturating_sub(*size));
    if saved.clips.len() >= limits.max_items.min(retention.max_items) || entry.byte_size > free {
        return Err(CAPACITY);
    }
    saved
        .clips
        .insert(entry.content_hash.clone(), entry.byte_size);
    Ok(ImportOperation::SaveClipboard(entry))
}

fn note(row: &Value, saved: &mut CurrentPersonal, now: i64, offset: i64) -> ResultRow {
    let mut content = body(row).ok_or(UNSUPPORTED)?;
    if let Some(title) = field(row, &["title", "name"]) {
        if content.trim_start().lines().next().map(str::trim) != Some(title.trim()) {
            content = format!("{}\n{content}", title.trim());
        }
    }
    let id = match field(row, &["id", "uuid"]) {
        Some(source) => stable_id("note", &["raycast", &source]),
        None => stable_id("note", &["text", &content]),
    };
    if saved.note_contents.contains(&fingerprint(&[&content])) {
        return Err(DUPLICATE);
    }
    if saved.note_ids.contains(&id) {
        return Err(CONFLICT);
    }
    saved.remember_note(id.clone(), &content);
    Ok(ImportOperation::SaveNote {
        id,
        content,
        pinned: pinned(row),
        timestamp: timestamp(row, now, offset).saturating_mul(1000),
    })
}

fn geometry(window: &Value) -> Option<(Placement, Rect)> {
    let area = Rect::new(0, 0, RELATIVE_SIZE, RELATIVE_SIZE);
    if let Some(preset) = field(window, &["position", "preset"]) {
        let key = preset
            .trim_start_matches("window.")
            .replace([' ', '_', '-'], "")
            .to_ascii_lowercase();
        let command = LayoutCommand::all().into_iter().find(|command| {
            command
                .as_str()
                .trim_start_matches("window.")
                .replace('-', "")
                == key
        })?;
        if matches!(
            command,
            LayoutCommand::Restore
                | LayoutCommand::Center
                | LayoutCommand::Larger
                | LayoutCommand::Smaller
                | LayoutCommand::NextScreen
                | LayoutCommand::PreviousScreen
                | LayoutCommand::MoveToScreen { .. }
                | LayoutCommand::MaximizeHeight
        ) {
            return None;
        }
        return Some((Placement::Relative, tile(area, command, Insets::zero())));
    }
    let frame = window
        .get("frame")
        .or_else(|| window.get("rect"))
        .or_else(|| window.get("bounds"))
        .unwrap_or(window);
    let [x, y, w, h] = [
        frame["x"].as_f64()?,
        frame["y"].as_f64()?,
        frame["width"].as_f64()?,
        frame["height"].as_f64()?,
    ];
    if x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let unit = frame
        .get("unit")
        .or_else(|| window.get("unit"))
        .and_then(Value::as_str);
    let (placement, bound) = match unit {
        Some("percent" | "%") => (Placement::Relative, 100.0),
        Some("relative" | "normalized") => (Placement::Relative, 1.0),
        None if w <= 1.0 && h <= 1.0 => (Placement::Relative, 1.0),
        Some("points" | "pt") | None => (Placement::Points, 65536.0),
        _ => return None,
    };
    if x + w > bound || y + h > bound {
        return None;
    }
    let scale = if placement == Placement::Relative {
        f64::from(RELATIVE_SIZE) / bound
    } else {
        1.0
    };
    let [x, y, w, h] = [x, y, w, h].map(|v| (v * scale).round() as i32);
    let rect = Rect::new(x, y, w, h);
    (!rect.is_empty()).then_some((placement, rect))
}

fn layout_window(row: &Value) -> Option<WorkspaceWindow> {
    let keys = [
        "bundleIdentifier",
        "bundleId",
        "applicationBundleIdentifier",
        "appKey",
        "appId",
        "applicationId",
    ];
    let app_key = field(row, &keys)
        .or_else(|| field(&row["application"], &keys))
        .or_else(|| field(&row["app"], &keys))?;
    if app_key.len() > 512 || app_key.chars().any(char::is_control) {
        return None;
    }
    let title = field(row, &["windowTitle", "title"]).unwrap_or_default();
    let (placement, rect) = geometry(row)?;
    Some(WorkspaceWindow {
        placement,
        identity: WindowIdentity {
            live_id: String::new(),
            app_key,
            title,
        },
        rect,
        display: WorkspaceDisplay {
            id: String::new(),
            scale: 1.0,
            bounds: Rect::new(0, 0, 65536, 65536),
        },
    })
}

fn layout(row: &Value, saved: &mut CurrentPersonal) -> ResultRow {
    let name = field(row, &["name", "title"])
        .ok_or(UNSUPPORTED)?
        .trim()
        .to_owned();
    if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(UNSUPPORTED);
    }
    let entries = row
        .get("windows")
        .or_else(|| row.get("applications"))
        .or_else(|| row.get("items"))
        .and_then(Value::as_array)
        .ok_or(UNSUPPORTED)?;
    if entries.is_empty() || entries.len() > MAX_WINDOWS {
        return Err(UNSUPPORTED);
    }
    let windows: Vec<_> = entries
        .iter()
        .map(layout_window)
        .collect::<Option<_>>()
        .ok_or(UNSUPPORTED)?;
    for (i, w) in windows.iter().enumerate() {
        if windows[..i].iter().any(|prev| {
            prev.identity.app_key == w.identity.app_key
                && (prev.identity.title.is_empty()
                    || w.identity.title.is_empty()
                    || w.identity.title == prev.identity.title)
        }) {
            return Err(UNSUPPORTED);
        }
    }
    let key = name.to_lowercase();
    let id = stable_id(
        "layout",
        &[
            &key,
            &serde_json::to_string(&windows).map_err(|_| UNSUPPORTED)?,
        ],
    );
    if let Some(previous) = saved.layouts.get(&key) {
        return Err(if *previous == id { DUPLICATE } else { CONFLICT });
    }
    if saved.layouts.len() >= MAX_WORKSPACES {
        return Err(CAPACITY);
    }
    saved.layouts.insert(key, id.clone());
    Ok(ImportOperation::SaveLayout(Workspace { id, name, windows }))
}

pub(super) fn classify(
    parsed: &ParsedExport,
    existing: &CurrentPersonal,
    now: i64,
    out: &mut Vec<Candidate>,
) {
    use ImportCategory::*;
    let mut saved = existing.clone();
    for rule in default_sensitive_rules() {
        if !saved.policy.rules.contains(&rule) {
            saved.policy.rules.push(rule);
        }
    }
    let mut counts = HashMap::new();
    for (category, row) in &parsed.personal {
        let index = counts.entry(*category).or_insert(0_i64);
        let offset = *index;
        *index += 1;
        let mut key = format!("#{index}");
        let result = if protected(row) || protected(&row["content"]) {
            Err(PROTECTED)
        } else {
            match category {
                Clipboard => clipboard(row, &mut saved, now, offset),
                Notes => note(row, &mut saved, now, offset),
                Layouts => {
                    if let Some(name) = field(row, &["name", "title"]) {
                        key = key_of(&name, &key);
                    }
                    layout(row, &mut saved)
                }
                _ => continue,
            }
        };
        let (status, reason, operation) = match result {
            Ok(op) => (ItemStatus::New, None, Some(op)),
            Err(reason) => (
                match reason {
                    DUPLICATE => ItemStatus::Duplicate,
                    CONFLICT => ItemStatus::Conflict,
                    _ => ItemStatus::Unsupported,
                },
                Some(reason.to_owned()),
                None,
            ),
        };
        out.push(Candidate {
            category: *category,
            key,
            status,
            reason,
            operation,
            notes: vec![],
            undo: None,
            candidates: vec![],
            replaces_key: None,
            source_command: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{AppPattern, RetentionPolicy, SensitiveAppRule};

    #[test]
    fn manual_clipboard_import_respects_exclusions_retention_and_capacity() {
        let mut data = ExistingData::new();
        data.personal.policy.rules.push(SensitiveAppRule::new(
            "user",
            RuleAction::Exclude,
            1,
            vec![AppPattern::Contains("example".into())],
        ));
        data.personal.policy.retention = RetentionPolicy::new(1, 100);
        let a = analyze(
            "test.json",
            br#"{"clipboardHistory":[
          {"text":"test","sourceApplicationName":"Example Client"},
          {"text":"old","createdAt":1},
          {"text":"saved","createdAt":1,"pinned":true},
          {"text":"over capacity"}
        ]}"#,
            &data,
            500,
        )
        .unwrap();
        let reasons: Vec<_> = a.candidates.iter().map(|c| c.reason.as_deref()).collect();
        assert_eq!(
            reasons,
            [Some(PROTECTED), Some(PROTECTED), None, Some(CAPACITY)]
        );
        assert_eq!(a.preview.summary(ImportCategory::Clipboard).importable, 1);
    }

    #[test]
    fn tagged_records_keep_personal_titles_out_of_legacy_inference() {
        let a = analyze(
            "test.json",
            br#"[
          {"type":"note","title":"hidden","text":"body"},
          {"kind":"clipboardItem","name":"hidden","content":"body"},
          {"type":"windowLayout","name":"Desk","windows":[{"appId":"test","position":"leftHalf"}]}
        ]"#,
            &ExistingData::new(),
            500,
        )
        .unwrap();
        assert_eq!(a.candidates.len(), 3);
        assert!(a.candidates.iter().all(|c| c.operation.is_some()));
        let json = serde_json::to_string(&a.preview).unwrap();
        assert!(!json.contains("hidden") && !json.contains("body"));
    }

    #[test]
    fn invalid_geometry_and_ambiguous_layouts_are_skipped_as_a_unit() {
        let a = analyze("test.json",br#"{"windowLayouts":[
          {"name":"A","windows":[{"appKey":"test","frame":{"x":0,"y":0,"width":0,"height":1}}]},
          {"name":"B","windows":[{"appKey":"test","position":"leftHalf"},{"appKey":"test","position":"rightHalf"}]},
          {"name":"C","windows":[{"appKey":"test","position":"leftHalf"},{"position":"rightHalf"}]},
          {"name":"D","windows":[{"appId":"one","frame":{"x":0,"y":0,"width":50,"height":100,"unit":"percent"}},
                                 {"appId":"two","frame":{"x":500,"y":0,"width":500,"height":800}}]}
        ]}"#,&ExistingData::new(),500).unwrap();
        assert_eq!(a.preview.summary(ImportCategory::Layouts).unsupported, 3);
        let Some(ImportOperation::SaveLayout(layout)) = &a.candidates[3].operation else {
            panic!("expected valid layout")
        };
        assert_eq!(layout.windows[0].rect.width, RELATIVE_SIZE / 2);
        assert_eq!(layout.windows[1].placement, Placement::Points);
    }
}
