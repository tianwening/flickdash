//! The packages of the system package managers.
//!
//! Every package manager prints its own table, in its own language, with its
//! own column layout. The parsers here turn those outputs into one shape, so
//! the panel can draw the same row for a formula, a cask and a program.
//!
//! The parsers are pure functions over command output: they are unit tested
//! on every platform, including the ones whose package manager cannot run
//! there.

use serde_json::Value;
use std::collections::HashMap;

/// A package manager the launcher can talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    /// Homebrew, on macOS.
    Brew,
    /// The Windows Package Manager.
    Winget,
    /// Scoop, the user level installer for Windows.
    Scoop,
    /// Chocolatey.
    Choco,
}

impl Provider {
    /// Every provider, in the order the panel shows them.
    pub const ALL: [Provider; 4] = [
        Provider::Brew,
        Provider::Winget,
        Provider::Scoop,
        Provider::Choco,
    ];

    /// The stable id of the provider, used in settings and in the interface.
    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Brew => "brew",
            Provider::Winget => "winget",
            Provider::Scoop => "scoop",
            Provider::Choco => "choco",
        }
    }

    /// Reads a provider id back.
    pub fn parse(value: &str) -> Option<Provider> {
        match value {
            "brew" => Some(Provider::Brew),
            "winget" => Some(Provider::Winget),
            "scoop" => Some(Provider::Scoop),
            "choco" => Some(Provider::Choco),
            _ => None,
        }
    }
}

/// What kind of package a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// A formula of Homebrew.
    Formula,
    /// A cask of Homebrew.
    Cask,
    /// A program of a Windows package manager.
    Program,
}

/// Why a row is in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageState {
    /// A newer version exists.
    Upgradable,
    /// The package is installed but something it needs is missing.
    Broken,
}

/// One package of one provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRow {
    /// The manager that owns the package.
    pub provider: Provider,
    /// What kind of package it is.
    pub kind: PackageKind,
    /// The identity the owning manager knows it by.
    pub id: String,
    /// The name to show.
    pub name: String,
    /// The installed version, empty when it is unknown.
    pub installed_version: String,
    /// The version that is available, empty for a broken package.
    pub available_version: String,
    /// Why the row is in the list.
    pub state: PackageState,
    /// Whether another provider seems to own a package of the same name.
    pub duplicate: bool,
}

/// The providers the launcher should talk to.
///
/// `auto` uses every provider that is installed. Any other value locks the
/// view to one provider, so a user who only ever uses one manager does not
/// see the packages of the others.
pub fn select_providers(selection: &str, available: &[Provider]) -> Vec<Provider> {
    if selection.is_empty() || selection == "auto" {
        return available.to_vec();
    }
    let Some(locked) = Provider::parse(selection) else {
        return available.to_vec();
    };
    if available.contains(&locked) {
        vec![locked]
    } else {
        Vec::new()
    }
}

/// Whether an id may be put into a command line.
///
/// The ids come from a package manager, but the terminal command is built as
/// a string, so only a plain name is accepted.
pub fn package_id_is_safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '@'))
}

/// The key a package of another provider is compared under.
///
/// The publisher of a winget id is dropped, because `Git.Git` and the `git`
/// of scoop are the same program.
pub fn normalize_identity(provider: Provider, id: &str, name: &str) -> String {
    let source = match provider {
        Provider::Winget => id.rsplit('.').next().unwrap_or(id),
        _ => name,
    };
    let cleaned: String = source
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if cleaned.is_empty() {
        id.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    } else {
        cleaned
    }
}

/// Marks the rows that another provider seems to own as well.
///
/// Two managers can install the same program, and winget reports the
/// programs Chocolatey installed, so the same name can show up twice. The
/// rows are kept: each manager owns its own copy, and upgrading one of them
/// does not touch the other.
pub fn mark_duplicates(rows: &mut [PackageRow]) {
    let mut owners: HashMap<String, Vec<Provider>> = HashMap::new();
    for row in rows.iter() {
        let key = normalize_identity(row.provider, &row.id, &row.name);
        if key.is_empty() {
            continue;
        }
        let entry = owners.entry(key).or_default();
        if !entry.contains(&row.provider) {
            entry.push(row.provider);
        }
    }
    for row in rows.iter_mut() {
        let key = normalize_identity(row.provider, &row.id, &row.name);
        row.duplicate = owners
            .get(&key)
            .is_some_and(|providers| providers.len() > 1);
    }
}

fn version_of(value: Option<&Value>) -> String {
    value
        .and_then(|value| value.as_str())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_default()
}

/// Parses `brew outdated --json=v2`.
///
/// The formulae and the casks are separate lists in the JSON, and both carry
/// the installed and the current version.
pub fn parse_brew_outdated(output: &str) -> Vec<PackageRow> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(output) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (key, kind) in [("formulae", PackageKind::Formula), ("casks", PackageKind::Cask)] {
        let Some(Value::Array(items)) = root.get(key) else {
            continue;
        };
        for item in items {
            let Some(name) = item.get("name").and_then(|value| value.as_str()) else {
                continue;
            };
            let installed = item
                .get("installed_versions")
                .and_then(|value| value.as_array())
                .and_then(|items| items.first())
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .trim()
                .to_string();
            let available = version_of(item.get("current_version"));
            if available.is_empty() {
                continue;
            }
            rows.push(PackageRow {
                provider: Provider::Brew,
                kind,
                id: name.to_string(),
                name: name.to_string(),
                installed_version: installed,
                available_version: available,
                state: PackageState::Upgradable,
                duplicate: false,
            });
        }
    }
    rows
}

/// Parses `brew missing`, the formulae whose dependencies are not installed.
pub fn parse_brew_missing(output: &str) -> Vec<PackageRow> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let name = line.trim();
        if name.is_empty() || !package_id_is_safe(name) {
            continue;
        }
        rows.push(PackageRow {
            provider: Provider::Brew,
            kind: PackageKind::Formula,
            id: name.to_string(),
            name: name.to_string(),
            installed_version: String::new(),
            available_version: String::new(),
            state: PackageState::Broken,
            duplicate: false,
        });
    }
    rows
}

/// Parses the sizes of `brew cleanup -n`, which lists what a cleanup frees.
pub fn parse_brew_cleanup(output: &str) -> u64 {
    let mut bytes = 0u64;
    for line in output.lines() {
        let Some(size) = line.rsplit_once('(').map(|(_, tail)| tail) else {
            continue;
        };
        let Some(size) = size.split(')').next() else {
            continue;
        };
        let size = size.trim();
        let (number, unit) = size.split_at(size.len().saturating_sub(2));
        let (number, unit) = (number.trim(), unit.trim());
        let Ok(value) = number.parse::<f64>() else {
            continue;
        };
        let factor = match unit.to_ascii_uppercase().as_str() {
            "KB" => 1024,
            "MB" => 1024 * 1024,
            "GB" => 1024 * 1024 * 1024,
            "TB" => 1024u64 * 1024 * 1024 * 1024,
            _ => continue,
        };
        bytes += (value * factor as f64) as u64;
    }
    bytes
}

/// Splits a table row into its columns.
///
/// The managers pad their columns with spaces, and the names contain spaces
/// themselves, so a column is a run of two or more spaces.
fn split_columns(line: &str) -> Vec<String> {
    let mut columns = Vec::new();
    let mut current = String::new();
    let mut spaces = 0usize;
    for ch in line.chars() {
        if ch == ' ' {
            spaces += 1;
            continue;
        }
        if spaces > 0 {
            if spaces >= 2 && !current.is_empty() {
                columns.push(std::mem::take(&mut current));
            } else if spaces == 1 && !current.is_empty() {
                // A single space belongs to the name of the package.
                current.push(' ');
            }
            spaces = 0;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        columns.push(current);
    }
    columns
}

fn is_separator(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && trimmed.chars().all(|c| c == '-' || c == '=' || c == '─')
}

/// Parses `winget list --upgrade-available`.
///
/// The table is printed in the language of the system, so the columns are
/// read by their position and not by their name. The first line is the
/// header and the second one the separator; both are dropped.
pub fn parse_winget_upgrades(output: &str) -> Vec<PackageRow> {
    let mut rows = Vec::new();
    for (index, line) in output.lines().enumerate() {
        if index < 2 || is_separator(line) {
            continue;
        }
        let columns = split_columns(line);
        if columns.len() < 4 {
            continue;
        }
        let name = columns[0].trim();
        let id = columns[1].trim();
        let installed = columns[2].trim();
        let available = columns[3].trim();
        if name.is_empty() || id.is_empty() || available.is_empty() {
            continue;
        }
        rows.push(PackageRow {
            provider: Provider::Winget,
            kind: PackageKind::Program,
            id: id.to_string(),
            name: name.to_string(),
            installed_version: installed.to_string(),
            available_version: available.to_string(),
            state: PackageState::Upgradable,
            duplicate: false,
        });
    }
    rows
}

/// Parses `scoop status`.
///
/// The table has the name, the installed version and the latest version; a
/// package whose versions are the same is not listed as outdated.
pub fn parse_scoop_status(output: &str) -> Vec<PackageRow> {
    let mut rows = Vec::new();
    for (index, line) in output.lines().enumerate() {
        if index < 2 || is_separator(line) {
            continue;
        }
        let columns = split_columns(line);
        if columns.len() < 3 {
            continue;
        }
        let name = columns[0].trim();
        let installed = columns[1].trim();
        let latest = columns[2].trim().trim_start_matches('→').trim();
        if name.is_empty() || installed.is_empty() || latest.is_empty() {
            continue;
        }
        if installed == latest {
            continue;
        }
        rows.push(PackageRow {
            provider: Provider::Scoop,
            kind: PackageKind::Program,
            id: name.to_string(),
            name: name.to_string(),
            installed_version: installed.to_string(),
            available_version: latest.to_string(),
            state: PackageState::Upgradable,
            duplicate: false,
        });
    }
    rows
}

/// Parses `choco outdated --limit-output`, which prints one package per line
/// as `name|installed|available|pinned`.
pub fn parse_choco_outdated(output: &str) -> Vec<PackageRow> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let fields: Vec<&str> = trimmed.split('|').collect();
        if fields.len() < 3 {
            continue;
        }
        let name = fields[0].trim();
        let available = fields[2].trim();
        if name.is_empty() || available.is_empty() {
            continue;
        }
        rows.push(PackageRow {
            provider: Provider::Choco,
            kind: PackageKind::Program,
            id: name.to_string(),
            name: name.to_string(),
            installed_version: fields[1].trim().to_string(),
            available_version: available.to_string(),
            state: PackageState::Upgradable,
            duplicate: false,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_brew_outdated_formulae_and_casks() {
        let sample = r#"{
          "formulae": [
            { "name": "git", "installed_versions": ["2.42.0"], "current_version": "2.43.0" }
          ],
          "casks": [
            { "name": "firefox", "installed_versions": ["121.0"], "current_version": "122.0" }
          ]
        }"#;
        let rows = parse_brew_outdated(sample);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].provider, Provider::Brew);
        assert_eq!(rows[0].kind, PackageKind::Formula);
        assert_eq!(rows[0].id, "git");
        assert_eq!(rows[0].installed_version, "2.42.0");
        assert_eq!(rows[0].available_version, "2.43.0");
        assert_eq!(rows[1].kind, PackageKind::Cask);
        assert_eq!(rows[1].available_version, "122.0");
    }

    #[test]
    fn a_broken_brew_json_yields_no_rows() {
        assert!(parse_brew_outdated("not json").is_empty());
        assert!(parse_brew_outdated(r#"{"formulae": [{"name": "git"}]}"#).is_empty());
    }

    #[test]
    fn parses_brew_missing_as_broken_formulae() {
        let rows = parse_brew_missing("openssl@3\nWarning: something\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "openssl@3");
        assert_eq!(rows[0].state, PackageState::Broken);
    }

    #[test]
    fn sums_the_sizes_of_a_brew_cleanup() {
        let sample = "\
Would remove:
  /opt/homebrew/Cellar/git/2.42.0 (150MB)
  /opt/homebrew/Cellar/wget/1.21 (1.5GB)
";
        let bytes = parse_brew_cleanup(sample);
        assert_eq!(bytes, 150 * 1024 * 1024 + 1536 * 1024 * 1024);
    }

    #[test]
    fn parses_the_winget_table_by_column_position() {
        let sample = "\
Name                 Id                   Version      Available   Source
-------------------------------------------------------------------------------
7-Zip 23.01          7zip.7zip            23.01        24.09       winget
Visual Studio Code   Microsoft.VisualStudioCode  1.85.0      1.86.0      winget
";
        let rows = parse_winget_upgrades(sample);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].provider, Provider::Winget);
        assert_eq!(rows[0].id, "7zip.7zip");
        assert_eq!(rows[0].name, "7-Zip 23.01");
        assert_eq!(rows[0].installed_version, "23.01");
        assert_eq!(rows[0].available_version, "24.09");
        assert_eq!(rows[1].available_version, "1.86.0");
    }

    #[test]
    fn parses_the_scoop_table_and_skips_equal_versions() {
        let sample = "\
Name              Installed   Latest   Notes
----------------------------------------------
git               2.42.0      2.43.0   Update
7zip              23.01       23.01
";
        let rows = parse_scoop_status(sample);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].provider, Provider::Scoop);
        assert_eq!(rows[0].id, "git");
        assert_eq!(rows[0].available_version, "2.43.0");
    }

    #[test]
    fn parses_the_choco_outdated_lines() {
        let sample = "git|2.42.0|2.43.0|false\nnotepadplusplus|8.6.0|8.6.5|true\n";
        let rows = parse_choco_outdated(sample);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].provider, Provider::Choco);
        assert_eq!(rows[0].available_version, "2.43.0");
        assert_eq!(rows[1].id, "notepadplusplus");
    }

    #[test]
    fn marks_the_packages_of_two_providers_as_duplicates() {
        let mut rows = vec![
            PackageRow {
                provider: Provider::Brew,
                kind: PackageKind::Formula,
                id: "git".to_string(),
                name: "git".to_string(),
                installed_version: "2.42.0".to_string(),
                available_version: "2.43.0".to_string(),
                state: PackageState::Upgradable,
                duplicate: false,
            },
            PackageRow {
                provider: Provider::Winget,
                kind: PackageKind::Program,
                id: "Git.Git".to_string(),
                name: "Git".to_string(),
                installed_version: "2.42.0".to_string(),
                available_version: "2.43.0".to_string(),
                state: PackageState::Upgradable,
                duplicate: false,
            },
            PackageRow {
                provider: Provider::Brew,
                kind: PackageKind::Formula,
                id: "wget".to_string(),
                name: "wget".to_string(),
                installed_version: "1.21".to_string(),
                available_version: "1.22".to_string(),
                state: PackageState::Upgradable,
                duplicate: false,
            },
        ];
        mark_duplicates(&mut rows);
        assert!(rows[0].duplicate);
        assert!(rows[1].duplicate);
        assert!(!rows[2].duplicate);
    }

    #[test]
    fn locks_the_view_to_the_chosen_provider() {
        let available = [Provider::Winget, Provider::Scoop];
        assert_eq!(
            select_providers("auto", &available),
            vec![Provider::Winget, Provider::Scoop]
        );
        assert_eq!(
            select_providers("scoop", &available),
            vec![Provider::Scoop]
        );
        assert!(select_providers("brew", &available).is_empty());
    }

    #[test]
    fn refuses_ids_that_could_carry_a_shell_word() {
        assert!(package_id_is_safe("git"));
        assert!(package_id_is_safe("openssl@3"));
        assert!(package_id_is_safe("Microsoft.VisualStudioCode"));
        assert!(!package_id_is_safe("git; rm -rf /"));
        assert!(!package_id_is_safe("git && echo"));
        assert!(!package_id_is_safe(""));
        assert!(!package_id_is_safe(&"x".repeat(129)));
    }
}
