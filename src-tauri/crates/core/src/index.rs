use std::collections::HashMap;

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
        CommandIndex { commands }
    }

    pub fn replace(&mut self, commands: Vec<Command>) {
        self.commands = commands;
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

    pub fn search(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        usage: &UsageMap,
        now: i64,
        limit: usize,
    ) -> Vec<RankedCommand> {
        let trimmed = query.trim();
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

            let title_match = fuzzy::matches(trimmed, &command.title, sensitivity);
            let mut best: Option<MatchScore> = title_match.clone();
            for field in command
                .subtitle
                .iter()
                .chain(command.keywords.iter())
            {
                if let Some(result) = fuzzy::matches(trimmed, field, sensitivity) {
                    let better = match &best {
                        None => true,
                        Some(current) => {
                            (result.exact && !current.exact) || result.score > current.score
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

    fn index() -> CommandIndex {
        CommandIndex::new(vec![
            Command::app("/Applications/Xcode.app", Some("com.apple.dt.Xcode".into()), "Xcode"),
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
    fn search_latency_over_ten_thousand_entries() {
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
        assert!(p95 < std::time::Duration::from_millis(200), "p95 too slow: {p95:?}");
    }
}
