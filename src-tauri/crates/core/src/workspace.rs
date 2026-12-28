//! Local workspace snapshots and conservative matching against live windows.

use serde::{Deserialize, Serialize};

use crate::fuzzy::{matches_prepared, Sensitivity};
use crate::window_layout::Rect;

pub const MAX_WORKSPACES: usize = 100;
pub const MAX_WINDOWS: usize = 128;
pub const MAX_NAME_CHARS: usize = 64;

/// Snapshots use native display coordinates. Portable layouts target the
/// current screen and can identify an app without a live window token.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    #[default]
    Snapshot,
    Relative,
    Points,
}

pub const RELATIVE_SIZE: i32 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowIdentity {
    /// A process-instance and native-window token. It only matches while that
    /// exact instance remains alive.
    pub live_id: String,
    /// A bundle identifier or other platform-supplied application key.
    pub app_key: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceDisplay {
    pub id: String,
    pub bounds: Rect,
    pub scale: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceWindow {
    #[serde(default)]
    pub placement: Placement,
    pub identity: WindowIdentity,
    pub rect: Rect,
    pub display: WorkspaceDisplay,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub windows: Vec<WorkspaceWindow>,
}

pub fn window_search_score(
    query: &[char],
    app: &str,
    title: &str,
    sensitivity: Sensitivity,
) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let title_match = matches_prepared(query, title, sensitivity).map(|score| score.score + 8);
    let app_match = matches_prepared(query, app, sensitivity).map(|score| score.score);
    title_match.into_iter().chain(app_match).max().or_else(|| {
        matches_prepared(query, &format!("{app} {title}"), sensitivity).map(|score| score.score)
    })
}

/// Prefer still-open instances. After a process or window restarts, require an
/// exact app and title that is unique across both snapshots. Never pair several
/// same-title windows by order, position, or a fuzzy match.
pub fn match_windows(saved: &[WindowIdentity], current: &[WindowIdentity]) -> Vec<Option<usize>> {
    let mut matched = vec![None; saved.len()];
    let mut claimed = vec![false; current.len()];

    for (index, target) in saved.iter().enumerate() {
        if target.live_id.is_empty() {
            continue;
        }
        let exact = unique_index(current, |window| window == target);
        if let Some(candidate) = exact.filter(|candidate| !claimed[*candidate]) {
            matched[index] = Some(candidate);
            claimed[candidate] = true;
        }
    }

    for (index, target) in saved.iter().enumerate() {
        if matched[index].is_some() || target.title.is_empty() || target.app_key.is_empty() {
            continue;
        }
        let same_document = |window: &WindowIdentity| {
            window.app_key == target.app_key && window.title == target.title
        };
        if unique_index(saved, same_document).is_none() {
            continue;
        }
        if let Some(candidate) =
            unique_index(current, same_document).filter(|candidate| !claimed[*candidate])
        {
            matched[index] = Some(candidate);
            claimed[candidate] = true;
        }
    }
    matched
}

pub fn match_workspace(
    saved: &[WorkspaceWindow],
    current: &[WindowIdentity],
) -> Vec<Option<usize>> {
    let ids: Vec<_> = saved.iter().map(|w| w.identity.clone()).collect();
    let mut matched = match_windows(&ids, current);
    for (idx, window) in saved.iter().enumerate() {
        let id = &window.identity;
        if window.placement == Placement::Snapshot || !id.title.is_empty() || id.app_key.is_empty()
        {
            continue;
        }
        let same_app = |other: &WindowIdentity| other.app_key == id.app_key;
        if unique_index(&ids, same_app).is_some() {
            matched[idx] = unique_index(current, same_app);
        }
    }
    matched
}

impl WorkspaceWindow {
    pub fn relative_target(&self, area: Rect) -> Rect {
        let project = |origin: i32, length: i32, value: i32| {
            origin.saturating_add(
                (f64::from(length) * f64::from(value) / f64::from(RELATIVE_SIZE)).round() as i32,
            )
        };
        let x = project(area.x, area.width, self.rect.x);
        let y = project(area.y, area.height, self.rect.y);
        Rect::new(
            x,
            y,
            project(area.x, area.width, self.rect.right()).saturating_sub(x),
            project(area.y, area.height, self.rect.bottom()).saturating_sub(y),
        )
    }
}

fn unique_index<T>(items: &[T], mut matches: impl FnMut(&T) -> bool) -> Option<usize> {
    let mut candidates = items.iter().enumerate().filter(|(_, item)| matches(item));
    let (index, _) = candidates.next()?;
    candidates.next().is_none().then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(live_id: &str, app: &str, title: &str) -> WindowIdentity {
        WindowIdentity {
            live_id: live_id.to_owned(),
            app_key: app.to_owned(),
            title: title.to_owned(),
        }
    }

    #[test]
    fn identical_titles_use_live_instances_even_when_order_changes() {
        let a = window("1", "editor", "Untitled");
        let b = window("2", "editor", "Untitled");
        assert_eq!(
            match_windows(&[a.clone(), b.clone()], &[b, a]),
            vec![Some(1), Some(0)]
        );
    }

    #[test]
    fn reopens_use_unique_exact_app_and_document_titles() {
        let saved = [
            window("1", "editor", "Project"),
            window("2", "editor", "Missing"),
            window("3", "browser", "Project"),
            window("4", "editor", ""),
        ];
        let current = [
            window("5", "browser", "Project"),
            window("6", "editor", "Project"),
            window("7", "editor", ""),
        ];
        assert_eq!(
            match_windows(&saved, &current),
            vec![Some(1), None, Some(0), None]
        );
    }

    #[test]
    fn ambiguous_and_already_claimed_targets_are_never_guessed() {
        let a = window("a", "editor", "Untitled");
        let b = window("b", "editor", "Untitled");
        let c = window("c", "editor", "Untitled");
        assert_eq!(
            match_windows(&[a.clone(), b.clone()], &[b.clone(), c.clone()]),
            vec![None, Some(0)]
        );
        assert_eq!(match_windows(&[a], &[b, c]), vec![None]);
    }
}
