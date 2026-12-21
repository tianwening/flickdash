use std::collections::HashMap;

mod pinyin;

use crate::fuzzy::{self, MatchScore, Sensitivity};
use crate::model::Command;
use crate::rank::{frecency, sort_ranked, RankedCommand};

pub type UsageMap = HashMap<String, (u32, i64)>;

#[derive(Debug, Default)]
pub struct CommandIndex {
    commands: Vec<Command>,
}

impl CommandIndex {
    pub fn new(commands: Vec<Command>) -> Self {
        CommandIndex {
            commands: commands.into_iter().map(pinyin::expand).collect(),
        }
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
        self.commands.iter().find(|command| command.id == id)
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
        match self
            .commands
            .iter()
            .position(|existing| existing.id == command.id)
        {
            Some(position) => self.commands[position] = command,
            None => self.commands.push(command),
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.commands.len();
        self.commands.retain(|command| command.id != id);
        before != self.commands.len()
    }

    pub fn search(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        usage: &UsageMap,
        now: i64,
        limit: usize,
    ) -> Vec<RankedCommand> {
        let trimmed = query.trim();
        let prepared = fuzzy::prepare_query(trimmed);
        let mut results = Vec::new();

        for command in &self.commands {
            let (use_count, last_used) = usage.get(&command.id).copied().unwrap_or((0, 0));
            let entry_frecency = frecency(use_count, last_used, now);

            if trimmed.is_empty() {
                results.push(RankedCommand {
                    command: command.clone(),
                    score: 0,
                    exact: false,
                    frecency: entry_frecency,
                    positions: Vec::new(),
                });
                continue;
            }

            let title_match = fuzzy::matches_prepared(&prepared, &command.title, sensitivity);
            let mut best: Option<MatchScore> = title_match.clone();
            for field in command
                .subtitle
                .iter()
                .chain(command.keywords.iter())
                .chain(command.aliases.iter())
            {
                if let Some(result) = fuzzy::matches_prepared(&prepared, field, sensitivity) {
                    let better = match &best {
                        None => true,
                        Some(current) => {
                            (result.exact, result.score) > (current.exact, current.score)
                        }
                    };
                    if better {
                        best = Some(result);
                    }
                }
            }

            let Some(best) = best else { continue };
            results.push(RankedCommand {
                command: command.clone(),
                score: best.score,
                exact: best.exact,
                frecency: entry_frecency,
                positions: title_match.map(|value| value.positions).unwrap_or_default(),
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
