use std::collections::HashMap;

mod pinyin;

use crate::fuzzy::{self, Sensitivity};
use crate::model::{Command, CommandKind};
use crate::rank::{frecency, is_suggestion_eligible, RankedCommand, SUGGESTION_LIMIT};

pub type UsageMap = HashMap<String, (u32, i64)>;

#[derive(Default)]
pub struct HomeScope<'a> {
    pub kind: Option<CommandKind>,
    pub exclude_apps: bool,
    pub favorites: &'a [String],
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeRow {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub subtitle: Option<String>,
    pub positions: Vec<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub suggested: bool,
}

struct Hit<'a> {
    command: &'a Command,
    title_key: &'a str,
    score: i32,
    exact: bool,
    frecency: f64,
    positions: Vec<usize>,
    count: u32,
    last: i64,
}

#[derive(Debug, Default)]
pub struct CommandIndex {
    commands: Vec<Command>,
    title_keys: Vec<String>,
    by_id: HashMap<String, usize>,
}

impl CommandIndex {
    pub fn new(commands: Vec<Command>) -> Self {
        let mut index = Self::default();
        for command in commands {
            if !index.by_id.contains_key(&command.id) {
                index.upsert(command);
            }
        }
        index
    }

    pub fn replace(&mut self, commands: Vec<Command>) {
        *self = Self::new(commands);
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    pub fn find(&self, id: &str) -> Option<&Command> {
        self.by_id.get(id).map(|&i| &self.commands[i])
    }

    /// Adds a user alias to a command, keeping the list free of duplicates.
    pub fn attach_alias(&mut self, id: &str, alias: &str) -> bool {
        let Some(command) = self.commands.iter_mut().find(|command| command.id == id) else {
            return false;
        };
        if command.aliases.iter().any(|value| value == alias) {
            return true;
        }
        command.aliases.push(alias.to_string());
        true
    }

    /// Removes a user alias from a command. Platform keywords are untouched.
    pub fn detach_alias(&mut self, id: &str, alias: &str) -> bool {
        let Some(command) = self.commands.iter_mut().find(|command| command.id == id) else {
            return false;
        };
        let before = command.aliases.len();
        command.aliases.retain(|value| value != alias);
        before != command.aliases.len()
    }

    /// Replaces the whole alias list of a command. Used when the index is
    /// rebuilt from the stored aliases.
    pub fn replace_aliases(&mut self, id: &str, aliases: Vec<String>) -> bool {
        let Some(command) = self.commands.iter_mut().find(|command| command.id == id) else {
            return false;
        };
        command.aliases = aliases;
        true
    }

    /// Replaces the alias list of every command with the given mapping.
    ///
    /// The index is published from the stored aliases, so an alias that was
    /// renamed or removed while a scan was running is never left behind.
    pub fn set_aliases(&mut self, aliases: &HashMap<String, Vec<String>>) {
        for command in self.commands.iter_mut() {
            command.aliases = aliases.get(&command.id).cloned().unwrap_or_default();
        }
    }

    /// Inserts a command, replacing an existing one with the same id.
    pub fn upsert(&mut self, command: Command) {
        let command = pinyin::expand(command);
        let key = command.title.to_lowercase();
        if let Some(&i) = self.by_id.get(&command.id) {
            self.title_keys[i] = key;
            self.commands[i] = command;
        } else {
            self.by_id.insert(command.id.clone(), self.commands.len());
            self.title_keys.push(key);
            self.commands.push(command);
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let Some(i) = self.by_id.remove(id) else {
            return false;
        };
        self.title_keys.remove(i);
        self.commands.remove(i);
        for position in self.by_id.values_mut() {
            if *position > i {
                *position -= 1;
            }
        }
        true
    }

    pub fn search(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        usage: &UsageMap,
        now: i64,
        limit: usize,
    ) -> Vec<RankedCommand> {
        self.ranked(query, sensitivity, usage, now, |_| true)
            .into_iter()
            .take(limit)
            .map(|hit| RankedCommand {
                command: hit.command.clone(),
                score: hit.score,
                exact: hit.exact,
                frecency: hit.frecency,
                positions: hit.positions,
            })
            .collect()
    }

    /// All visible matches in display order. A suggestion budget never limits the tail.
    pub fn home(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        usage: &UsageMap,
        now: i64,
        scope: HomeScope<'_>,
    ) -> Vec<HomeRow> {
        let hits = self.ranked(query, sensitivity, usage, now, |cmd| {
            (!scope.exclude_apps || cmd.kind != CommandKind::App)
                && (scope.kind.is_none() || scope.kind == Some(cmd.kind))
        });
        let empty = query.trim().is_empty();
        let order: HashMap<_, _> = scope
            .favorites
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        let mut pinned = Vec::new();
        let mut suggestions = Vec::new();
        let mut rows = Vec::with_capacity(hits.len() + 1);
        if scope.kind.is_none() && crate::calculator::looks_like_expression(query) {
            if let Some(result) = crate::calculator::evaluate_text(query) {
                rows.push(HomeRow {
                    id: format!("calculator:{query}"),
                    kind: "calculator",
                    title: format!("= {result}"),
                    subtitle: Some(query.trim().into()),
                    positions: vec![],
                    favorite: false,
                    suggested: false,
                });
            }
        }
        for hit in hits {
            let cmd = hit.command;
            let position = order.get(cmd.id.as_str());
            let suggested = empty
                && position.is_none()
                && suggestions.len() < SUGGESTION_LIMIT
                && is_suggestion_eligible(&cmd.id, hit.count, hit.last, now);
            let row = HomeRow {
                id: cmd.id.clone(),
                kind: match cmd.kind {
                    CommandKind::App => "app",
                    CommandKind::Link => "link",
                    CommandKind::Plugin => "plugin",
                    CommandKind::Builtin => "builtin",
                },
                title: cmd.title.clone(),
                subtitle: cmd.subtitle.clone(),
                positions: hit.positions,
                favorite: position.is_some(),
                suggested,
            };
            if let Some(&i) = position.filter(|_| empty) {
                pinned.push((i, row));
            } else if suggested {
                suggestions.push(row);
            } else {
                rows.push(row);
            }
        }
        if pinned.is_empty() && suggestions.is_empty() {
            return rows;
        }
        pinned.sort_unstable_by_key(|(i, _)| *i);
        let mut output = Vec::with_capacity(pinned.len() + suggestions.len() + rows.len());
        output.extend(pinned.into_iter().map(|(_, row)| row));
        output.extend(suggestions);
        output.extend(rows);
        output
    }

    fn ranked(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        usage: &UsageMap,
        now: i64,
        include: impl Fn(&Command) -> bool,
    ) -> Vec<Hit<'_>> {
        let trimmed = query.trim();
        let prepared = fuzzy::prepare_query(trimmed);
        let mut results = Vec::new();

        for (command, title_key) in self.commands.iter().zip(&self.title_keys) {
            if !include(command) {
                continue;
            }
            let (use_count, last_used) = usage.get(&command.id).copied().unwrap_or((0, 0));
            let entry_frecency = frecency(use_count, last_used, now);

            if trimmed.is_empty() {
                results.push(Hit {
                    command,
                    title_key,
                    count: use_count,
                    last: last_used,
                    score: 0,
                    exact: false,
                    frecency: entry_frecency,
                    positions: Vec::new(),
                });
                continue;
            }

            let title_match = fuzzy::matches_prepared(&prepared, &command.title, sensitivity);
            let mut best = title_match.as_ref().map(|m| (m.exact, m.score));
            for field in command
                .subtitle
                .iter()
                .chain(command.keywords.iter())
                .chain(command.aliases.iter())
            {
                if let Some(result) = fuzzy::matches_prepared(&prepared, field, sensitivity) {
                    best = best.max(Some((result.exact, result.score)));
                }
            }

            let Some((exact, score)) = best else { continue };
            results.push(Hit {
                command,
                title_key,
                count: use_count,
                last: last_used,
                score,
                exact,
                frecency: entry_frecency,
                positions: title_match.map(|value| value.positions).unwrap_or_default(),
            });
        }

        // The index owns folded title keys. ID also breaks equal title ties.
        results.sort_unstable_by(|a, b| {
            b.exact
                .cmp(&a.exact)
                .then_with(|| b.score.cmp(&a.score))
                .then_with(|| b.frecency.total_cmp(&a.frecency))
                .then_with(|| b.command.kind.priority().cmp(&a.command.kind.priority()))
                .then_with(|| a.title_key.cmp(b.title_key))
                .then_with(|| a.command.id.cmp(&b.command.id))
        });
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Command;

    static TIMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn localized_app_names_support_full_pinyin_and_initials() {
        let notes = Command::app("notes", None, "Notes").with_keywords(vec!["备忘录".into()]);
        let mut index = CommandIndex::new(vec![notes]);
        let search = |index: &CommandIndex, query: &str| {
            index.search(query, Sensitivity::Medium, &UsageMap::new(), 0, 5)
        };
        for query in ["备忘", "bwl", "beiwanglu", "BEIWANG"] {
            let results = search(&index, query);
            assert_eq!(results[0].command.title, "Notes");
            assert!(results[0].positions.is_empty());
        }
        index.replace(vec![Command::app("wx", None, "微信")]);
        assert!(search(&index, "bwl").is_empty());
        index.upsert(Command::app("settings", None, "设置"));
        for query in ["wx", "weixin", "sz", "shezhi"] {
            assert!(search(&index, query)[0].exact);
        }
    }

    #[test]
    fn fuzzy_keyword_cannot_displace_exact_title() {
        let command = Command::app("demo", None, "abcd").with_keywords(vec!["aBcDmore".into()]);
        let index = CommandIndex::new(vec![command]);
        assert!(index.search("abcd", Sensitivity::Medium, &UsageMap::new(), 0, 1)[0].exact);
    }

    #[test]
    fn mixed_pinyin_search_budget() {
        let _guard = TIMING.lock().unwrap_or_else(|error| error.into_inner());
        let titles = ["微信", "设置", "备忘录"];
        let commands = (0..10_000)
            .map(|number| {
                let title = if number % 10 == 0 {
                    titles[number % titles.len()].to_owned()
                } else {
                    format!("Application Number {number}")
                };
                Command::app(format!("sample-{number}"), None, title)
            })
            .collect();
        let index = CommandIndex::new(commands);
        let queries = ["wx", "sz", "bwl", "weixin", "shezhi", "beiwanglu"];
        let usage = UsageMap::new();
        let mut durations = Vec::new();
        for query in queries.iter().cycle().take(30) {
            let start = std::time::Instant::now();
            let results = index.search(query, Sensitivity::Medium, &usage, 0, 50);
            durations.push(start.elapsed());
            assert_eq!(results.len(), 50);
            assert!(results.iter().all(|entry| entry.exact));
        }
        durations.sort();
        println!(
            "Mixed pinyin median {:?}, P95 {:?}",
            durations[15], durations[28]
        );
        if !cfg!(debug_assertions) {
            assert!(durations[28] <= std::time::Duration::from_millis(20));
        }
    }

    fn index() -> CommandIndex {
        CommandIndex::new(vec![
            Command::app(
                "/Applications/Xcode.app",
                Some("com.apple.dt.Xcode".into()),
                "Xcode",
            ),
            Command::app(
                "/Applications/Visual Studio Code.app",
                Some("com.microsoft.VSCode".into()),
                "Visual Studio Code",
            ),
            Command::plugin(
                "hello",
                "greet",
                "/plugins/hello/greet.js",
                crate::model::PluginMode::View,
                "Greet",
                Some("Hello World".into()),
                vec!["hello".into()],
            ),
        ])
    }

    #[test]
    fn empty_query_returns_everything_sorted() {
        let results = index().search("", Sensitivity::Medium, &UsageMap::new(), 0, 10);
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn empty_query_prefers_used_commands() {
        let mut usage = UsageMap::new();
        usage.insert("plugin:hello/greet".into(), (5, 100));
        let results = index().search("", Sensitivity::Medium, &usage, 100, 10);
        assert_eq!(results[0].command.id, "plugin:hello/greet");
    }

    #[test]
    fn query_matches_title_and_keyword() {
        let results = index().search("vsc", Sensitivity::Medium, &UsageMap::new(), 0, 10);
        assert_eq!(results[0].command.title, "Visual Studio Code");

        let results = index().search("hello", Sensitivity::Medium, &UsageMap::new(), 0, 10);
        assert_eq!(results[0].command.id, "plugin:hello/greet");
    }

    #[test]
    fn limit_truncates_results() {
        let results = index().search("", Sensitivity::Medium, &UsageMap::new(), 0, 2);
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn unmatched_query_returns_nothing() {
        let results = index().search("zzzz", Sensitivity::Low, &UsageMap::new(), 0, 10);
        assert!(results.is_empty());
    }

    #[test]
    fn title_positions_are_reported_for_highlighting() {
        let results = index().search("code", Sensitivity::Medium, &UsageMap::new(), 0, 10);
        let xcode = results
            .iter()
            .find(|item| item.command.title == "Xcode")
            .expect("xcode result");
        assert_eq!(xcode.positions, vec![1, 2, 3, 4]);
    }

    #[test]
    fn highlights_use_original_title_code_points() {
        let long = format!("{}ＡＢZ", "😀".repeat(254));
        for (query, title, expected) in [
            ("ＡＢ", "😀Ab", [1, 2]),
            ("ab", "A- _／Ｂ", [0, 5]),
            ("ab", long.as_str(), [254, 255]),
        ] {
            let command = Command::app("demo", None, title).with_keywords(vec!["ab".into()]);
            let index = CommandIndex::new(vec![command]);
            let results = index.search(query, Sensitivity::Medium, &UsageMap::new(), 0, 1);
            let positions = &results[0].positions;
            assert_eq!(positions, &expected);
            assert!(positions.iter().all(|&pos| pos < title.chars().count()));
        }
        let index = CommandIndex::new(vec![Command::app("demo", None, long)]);
        assert!(index
            .search("z", Sensitivity::Low, &UsageMap::new(), 0, 1)
            .is_empty());
    }

    #[test]
    fn search_latency_over_ten_thousand_entries() {
        let _guard = TIMING.lock().unwrap_or_else(|error| error.into_inner());
        let commands: Vec<Command> = (0..10_000)
            .map(|index| {
                Command::app(
                    format!("/Applications/App{index}.app"),
                    Some(format!("com.example.app{index}")),
                    format!("Application Number {index}"),
                )
            })
            .collect();
        let index = CommandIndex::new(commands);
        let usage = UsageMap::new();
        let mut durations = Vec::new();
        for round in 0..30 {
            let query = format!("app{}", (round * 7) % 1000);
            let started = std::time::Instant::now();
            let results = index.search(&query, Sensitivity::Medium, &usage, 0, 50);
            durations.push(started.elapsed());
            assert!(!results.is_empty());
        }
        durations.sort();
        let median = durations[15];
        let p95 = durations[28];
        println!("10k entries: median {median:?}, p95 {p95:?}");
        // The shipping target is "10k local matches P95 <= 20 ms". Unoptimized
        // test builds are several times slower, so the debug bound is looser
        // while the release bound enforces the real budget.
        let budget = if cfg!(debug_assertions) { 80 } else { 20 };
        assert!(
            p95 < std::time::Duration::from_millis(budget),
            "p95 too slow: {p95:?} (budget {budget} ms)"
        );
    }

    /// The empty query clones every command before it sorts and truncates.
    /// This measurement decides whether that copy has to be avoided: the
    /// budget is the same as the matching path.
    #[test]
    fn empty_query_latency_over_ten_thousand_entries() {
        let _guard = TIMING.lock().unwrap_or_else(|error| error.into_inner());
        let commands: Vec<Command> = (0..10_000)
            .map(|index| {
                Command::app(
                    format!("/Applications/App{index}.app"),
                    Some(format!("com.example.app{index}")),
                    format!("Application Number {index}"),
                )
            })
            .collect();
        let index = CommandIndex::new(commands);
        let usage = UsageMap::new();
        let mut durations = Vec::new();
        for _ in 0..30 {
            let started = std::time::Instant::now();
            let results = index.search("", Sensitivity::Medium, &usage, 0, 50);
            durations.push(started.elapsed());
            assert_eq!(results.len(), 50);
        }
        durations.sort();
        let median = durations[15];
        let p95 = durations[28];
        println!("10k entries, empty query: median {median:?}, p95 {p95:?}");
        let budget = if cfg!(debug_assertions) { 80 } else { 20 };
        assert!(
            p95 < std::time::Duration::from_millis(budget),
            "empty query p95 too slow: {p95:?} (budget {budget} ms)"
        );
    }

    #[test]
    fn aliases_can_be_attached_and_detached() {
        let mut index = index();
        assert!(index.attach_alias("app:com.apple.dt.Xcode", "编程"));
        assert!(index.attach_alias("app:com.apple.dt.Xcode", "编程"));
        assert!(index.detach_alias("app:com.apple.dt.Xcode", "编程"));
        assert!(!index.detach_alias("app:com.apple.dt.Xcode", "编程"));
        assert!(!index.attach_alias("app:missing", "x"));
    }

    #[test]
    fn attached_aliases_take_part_in_matching() {
        let mut index = index();
        index.attach_alias("app:com.apple.dt.Xcode", "编程");
        let results = index.search("编程", Sensitivity::Medium, &UsageMap::new(), 0, 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].command.title, "Xcode");
    }

    #[test]
    fn detaching_an_alias_keeps_platform_keywords() {
        let mut index = index();
        index.attach_alias("plugin:hello/greet", "hello");
        assert!(index.detach_alias("plugin:hello/greet", "hello"));
        let command = index.find("plugin:hello/greet").expect("command");
        assert_eq!(command.keywords, vec!["hello".to_string()]);
        assert!(command.aliases.is_empty());
    }

    #[test]
    fn aliases_can_be_replaced_wholesale() {
        let mut index = index();
        assert!(index.replace_aliases(
            "app:com.apple.dt.Xcode",
            vec!["编程".to_string(), "ide".to_string()]
        ));
        assert!(!index.replace_aliases("app:missing", Vec::new()));
        let results = index.search("ide", Sensitivity::Medium, &UsageMap::new(), 0, 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].command.title, "Xcode");
    }

    #[test]
    fn aliases_can_be_published_in_one_go() {
        let mut index = index();
        let mut aliases = HashMap::new();
        aliases.insert(
            "app:com.apple.dt.Xcode".to_string(),
            vec!["编程".to_string()],
        );
        index.set_aliases(&aliases);
        let command = index.find("app:com.apple.dt.Xcode").expect("command");
        assert_eq!(command.aliases, vec!["编程".to_string()]);
        // A command without an entry loses its old aliases.
        index.set_aliases(&HashMap::new());
        let command = index.find("app:com.apple.dt.Xcode").expect("command");
        assert!(command.aliases.is_empty());
    }

    #[test]
    fn commands_can_be_upserted_and_removed() {
        let mut index = index();
        let link = Command::link("link:1", "Docs", "https://example.com", vec![]);
        index.upsert(link.clone());
        assert_eq!(index.len(), 4);
        index.upsert(link);
        assert_eq!(index.len(), 4);
        assert!(index.remove("link:1"));
        assert_eq!(index.len(), 3);
        assert!(!index.remove("link:1"));
    }
}

#[cfg(test)]
mod home_tests {
    use super::*;
    use crate::model::CommandKind;

    #[test]
    fn all_matches_include_the_51st_tail_and_filtered_commands() {
        let mut commands: Vec<_> = (0..100)
            .map(|i| Command::builtin(format!("cmd-{i:03}"), format!("Tool {i:03}"), None, vec![]))
            .collect();
        commands.push(Command::app("last", None, "Tool Extra"));
        commands.push(commands[0].clone());
        let index = CommandIndex::new(commands);
        let usage = UsageMap::new();
        for query in ["", "tool"] {
            let all = index.home(
                query,
                Sensitivity::Medium,
                &usage,
                100,
                HomeScope::default(),
            );
            assert_eq!(all.len(), 101);
            assert_eq!(all[50].title, "Tool 049");
            assert_eq!(all[100].title, "Tool 099");
            let scoped = index.home(
                query,
                Sensitivity::Medium,
                &usage,
                100,
                HomeScope {
                    kind: Some(CommandKind::Builtin),
                    ..Default::default()
                },
            );
            assert_eq!(scoped.len(), 100);
            assert_eq!(scoped[50].title, "Tool 050");
            assert_eq!(
                index
                    .home(
                        query,
                        Sensitivity::Medium,
                        &usage,
                        100,
                        HomeScope {
                            exclude_apps: true,
                            ..Default::default()
                        }
                    )
                    .len(),
                100
            );
        }
    }

    #[test]
    fn filters_before_ranking_and_never_truncates_the_tail() {
        let mut commands: Vec<_> = (0..100)
            .map(|i| {
                Command::link(
                    format!("link:{i}"),
                    "Same",
                    "https://example.invalid",
                    vec![],
                )
            })
            .collect();
        commands.push(Command::app("deep", None, "Same"));
        let index = CommandIndex::new(commands);
        let usage = UsageMap::new();
        let app = HomeScope {
            kind: Some(CommandKind::App),
            ..Default::default()
        };
        assert_eq!(
            index.home("same", Sensitivity::Medium, &usage, 0, HomeScope::default())[100].id,
            "app:deep"
        );
        assert_eq!(
            index.home("same", Sensitivity::Medium, &usage, 0, app)[0].id,
            "app:deep"
        );
        assert!(index
            .home(
                "2+2",
                Sensitivity::Medium,
                &usage,
                0,
                HomeScope {
                    kind: Some(CommandKind::App),
                    ..Default::default()
                }
            )
            .is_empty());
        assert_eq!(
            index.home("2+2", Sensitivity::Medium, &usage, 0, HomeScope::default())[0].kind,
            "calculator"
        );
    }

    #[test]
    fn favorites_then_six_suggestions_then_unique_deterministic_tail() {
        let mut commands: Vec<_> = (0..100)
            .rev()
            .map(|i| Command::app(format!("{i:02}"), None, "Same"))
            .collect();
        commands.push(Command::builtin("quit", "Same", None, vec![]));
        let usage = commands
            .iter()
            .map(|cmd| (cmd.id.clone(), (2, 99)))
            .collect();
        let favorites = ["app:99".into(), "missing".into(), "app:07".into()];
        let mut index = CommandIndex::new(commands);
        let rows = index.home(
            "",
            Sensitivity::Medium,
            &usage,
            100,
            HomeScope {
                favorites: &favorites,
                ..Default::default()
            },
        );
        assert_eq!(rows.len(), 101);
        assert_eq!((&rows[0].id, &rows[1].id), (&favorites[0], &favorites[2]));
        assert!(rows[..2].iter().all(|r| r.favorite && !r.suggested));
        assert!(rows[2..8].iter().all(|r| r.suggested && !r.favorite));
        assert!(rows[8..].iter().all(|r| !r.suggested && !r.favorite));
        assert_eq!(
            rows.iter()
                .map(|r| &r.id)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            101
        );
        assert_eq!(rows[2].id, "app:00");
        index.remove("app:98");
        index.upsert(Command::app("00", None, "ZZZ"));
        assert_eq!(index.find("app:00").unwrap().title, "ZZZ");
        assert_eq!(
            index.search("", Sensitivity::Medium, &usage, 100, 1)[0]
                .command
                .id,
            "app:01"
        );
    }
}
