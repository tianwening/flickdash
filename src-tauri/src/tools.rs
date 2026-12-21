use crate::state::{now_seconds, AppState};
use flickdash_core::{
    clipboard::{ClipboardEntry, ClipboardHistory, PushOutcome},
    files::{self, DirectoryListings, FileIndex, ListedChild, ScanOptions},
    snippet::{Expansion, ExpansionContext, Snippet, SnippetOutcome},
    store::Store,
    window_layout::{layout_on, Insets, LayoutCommand, Rect, Screen},
};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use tauri::State;

#[derive(Default)]
pub struct Tools {
    history: Mutex<ClipboardHistory>,
    files: FileIndex,
    preview: bool,
}

fn injected(raw: &str) -> Result<FileIndex, String> {
    if raw.len() > 1_000_000 {
        return Err("清单过大".into());
    }
    let roots: std::collections::BTreeMap<String, Vec<ListedChild>> =
        serde_json::from_str(raw).map_err(|_| "目录清单格式错误")?;
    if roots.len() > 64 {
        return Err("目录过多".into());
    }
    let mut listings = DirectoryListings::new();
    let mut paths = Vec::new();
    for (root, children) in roots {
        if root.trim().is_empty() {
            return Err("目录为空".into());
        }
        paths.push(root.clone().into());
        listings.insert(root, children);
    }
    Ok(files::scan(&listings, &ScanOptions::with_roots(paths)))
}

impl Tools {
    pub fn from_env() -> Self {
        Self {
            files: std::env::var("FLICKDASH_FILE_LISTINGS")
                .ok()
                .and_then(|raw| injected(&raw).ok())
                .unwrap_or_default(),
            preview: std::env::var("FLICKDASH_WINDOW_LAYOUT").as_deref() == Ok("preview"),
            ..Self::default()
        }
    }
}

#[derive(Serialize)]
pub struct Status {
    memory: bool,
    files: usize,
    layouts: Vec<(&'static str, &'static str)>,
}

#[tauri::command]
pub fn tools_status(state: State<'_, AppState>, tools: State<'_, Tools>) -> Status {
    Status {
        memory: state.simulated_clipboard,
        files: tools.files.len(),
        layouts: if tools.preview {
            LayoutCommand::all()
                .into_iter()
                .map(|cmd| (cmd.as_str(), cmd.title()))
                .collect()
        } else {
            vec![]
        },
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum ClipAction {
    List,
    Capture,
    Pin { id: String, pinned: bool },
    Remove { id: String },
    Clear,
    Restore { id: String },
}

fn update_history(
    memory: bool,
    history: &mut ClipboardHistory,
    mirror: &mut String,
    action: ClipAction,
) -> Result<Vec<ClipboardEntry>, String> {
    if !memory {
        return Err("仅支持内存剪贴板".into());
    }
    let now = now_seconds();
    match action {
        ClipAction::List => {}
        ClipAction::Capture => {
            if mirror.len() > history.limits().max_bytes
                || !matches!(
                    history.push(ClipboardEntry::text(mirror.as_str(), now), now),
                    PushOutcome::Added { .. } | PushOutcome::MovedToTop { .. }
                )
            {
                return Err("内存剪贴板为空或已超限".into());
            }
        }
        ClipAction::Pin { id, pinned } => {
            history.set_pinned(&id, pinned);
        }
        ClipAction::Remove { id } => {
            history.remove(&id);
        }
        ClipAction::Clear => {
            history.clear(true);
        }
        ClipAction::Restore { id } => {
            *mirror = history
                .find(&id)
                .and_then(|entry| entry.text.clone())
                .ok_or("记录不存在")?;
            history.touch(&id, now);
        }
    }
    Ok(history.entries().to_vec())
}

#[tauri::command]
pub fn clip_history(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    action: ClipAction,
) -> Result<Vec<ClipboardEntry>, String> {
    let mut history = tools.history.lock().map_err(|_| "历史不可用")?;
    let mut mirror = state
        .clipboard_mirror
        .lock()
        .map_err(|_| "内存剪贴板不可用")?;
    update_history(state.simulated_clipboard, &mut history, &mut mirror, action)
}

fn db(state: &AppState) -> Result<MutexGuard<'_, Store>, String> {
    state.store.lock().map_err(|_| "数据库不可用".into())
}

#[tauri::command]
pub fn snippet_list(state: State<'_, AppState>) -> Result<Vec<Snippet>, String> {
    db(&state)?.snippets().map_err(|_| "读取失败".into())
}

#[tauri::command]
pub fn snippet_save(
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    keyword: String,
    body: String,
) -> Result<(), String> {
    let mut snippet = Snippet::new(name, keyword, body, now_seconds())?;
    let store = db(&state)?;
    let library = store.snippet_library().map_err(|_| "读取失败")?;
    if let Some(id) = id {
        let original = library.find(&id).ok_or("片段不存在")?;
        snippet.id = id;
        snippet.created_at = original.created_at;
    } else if library.find(&snippet.id).is_some() {
        return Err("片段已存在".into());
    }
    match store.save_snippet(&snippet).map_err(|_| "保存失败")? {
        SnippetOutcome::Saved { .. } => Ok(()),
        SnippetOutcome::Conflict { .. } => Err("关键词已占用".into()),
    }
}

#[tauri::command]
pub fn snippet_remove(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    db(&state)?
        .remove_snippet(&id)
        .map_err(|_| "删除失败".into())
}

#[tauri::command]
pub fn snippet_expand(
    state: State<'_, AppState>,
    keyword: String,
    date: String,
    time: String,
    copy: bool,
) -> Result<Expansion, String> {
    if date.len() > 32 || time.len() > 32 || copy && !state.simulated_clipboard {
        return Err("无法展开或复制".into());
    }
    let library = db(&state)?.snippet_library().map_err(|_| "读取失败")?;
    let snippet = library.by_keyword(&keyword).ok_or("未找到关键词")?;
    let mut context = ExpansionContext::new().with_date(date).with_time(time);
    if state.simulated_clipboard && snippet.body.contains("{clipboard}") {
        let mirror = state
            .clipboard_mirror
            .lock()
            .map_err(|_| "内存剪贴板不可用")?;
        if mirror
            .len()
            .saturating_mul(snippet.body.matches("{clipboard}").count())
            > 262144
        {
            return Err("展开内容过长".into());
        }
        context = context.with_clipboard(mirror.as_str());
    }
    let result = snippet.expand(&context);
    if copy {
        *state
            .clipboard_mirror
            .lock()
            .map_err(|_| "内存剪贴板不可用")? = result.text.clone();
    }
    Ok(result)
}

#[tauri::command]
pub fn file_search(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    query: String,
) -> Result<Vec<files::FileEntry>, String> {
    let sensitivity = *state.sensitivity.read().map_err(|_| "搜索不可用")?;
    Ok(tools
        .files
        .search(&query, sensitivity, 50)
        .into_iter()
        .map(|hit| hit.entry)
        .collect())
}

fn preview(enabled: bool, command: &str) -> Result<Rect, String> {
    if !enabled {
        return Err("布局预览未启用".into());
    }
    let screen = Screen::without_insets(1, Rect::new(0, 0, 1440, 900), 1.0, true);
    Ok(layout_on(
        &screen,
        &Rect::new(0, 0, 800, 600),
        LayoutCommand::parse(command).ok_or("未知布局")?,
        Insets::zero(),
    ))
}

#[tauri::command]
pub fn layout_preview(tools: State<'_, Tools>, command: String) -> Result<Rect, String> {
    preview(tools.preview, &command)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clip_is_opt_in_and_pins_survive_clear() {
        let mut history = ClipboardHistory::default();
        let mut mirror = String::from("sample");
        assert!(update_history(false, &mut history, &mut mirror, ClipAction::Capture).is_err());
        assert!(history.is_empty());
        let mut execute = |action| update_history(true, &mut history, &mut mirror, action).unwrap();
        let id = execute(ClipAction::Capture)[0].id.clone();
        execute(ClipAction::Pin { id, pinned: true });
        assert_eq!(execute(ClipAction::Clear).len(), 1);
    }
    #[test]
    fn only_supplied_children_are_visible() {
        assert!(injected("{}").unwrap().is_empty());
        let index = injected(
            r#"{"demo":[{"name":"report","is_dir":false},{"name":"../escape","is_dir":false}]}"#,
        )
        .unwrap();
        assert_eq!(index.len(), 1);
        assert_eq!(index.entries()[0].name, "report");
    }
    #[test]
    fn preview_requires_explicit_opt_in() {
        let name = LayoutCommand::all()[0].as_str();
        assert!(preview(false, name).is_err());
        assert!(preview(true, name).is_ok());
        assert!(preview(true, "unknown").is_err());
    }
}
