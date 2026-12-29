use std::cmp::Ordering;

use crate::model::Command;

pub const FRECENCY_HALF_LIFE_HOURS: f64 = 24.0;
pub const SUGGESTION_MAX_AGE_SECONDS: i64 = 14 * 24 * 3600;
pub const SUGGESTION_LIMIT: usize = 6;

const SUGGESTION_EXCLUDED_IDS: &[&str] = &[
    "builtin:import",
    "builtin:clear-history",
    "builtin:rescan",
    "builtin:quit",
];

#[derive(Debug, Clone)]
pub struct RankedCommand {
    pub command: Command,
    pub score: i32,
    pub exact: bool,
    pub frecency: f64,
    pub positions: Vec<usize>,
}

pub fn frecency(use_count: u32, last_used: i64, now: i64) -> f64 {
    if use_count == 0 {
        return 0.0;
    }
    let age_hours = ((now - last_used).max(0) as f64) / 3600.0;
    let base = 1.0 + (use_count as f64).ln_1p();
    if age_hours == 0.0 {
        return base;
    }
    let decay = (-age_hours * (std::f64::consts::LN_2 / FRECENCY_HALF_LIFE_HOURS)).exp();
    base * decay
}

pub fn is_suggestion_eligible(command_id: &str, use_count: u32, last_used: i64, now: i64) -> bool {
    if use_count == 0 || SUGGESTION_EXCLUDED_IDS.contains(&command_id) {
        return false;
    }
    let age_seconds = now.saturating_sub(last_used).max(0);
    age_seconds <= SUGGESTION_MAX_AGE_SECONDS
}

pub fn sort_ranked(items: &mut [RankedCommand]) {
    items.sort_by(|left, right| {
        right
            .exact
            .cmp(&left.exact)
            .then(right.score.cmp(&left.score))
            .then(
                right
                    .frecency
                    .partial_cmp(&left.frecency)
                    .unwrap_or(Ordering::Equal),
            )
            .then(
                right
                    .command
                    .kind
                    .priority()
                    .cmp(&left.command.kind.priority()),
            )
            .then(
                left.command
                    .title
                    .to_lowercase()
                    .cmp(&right.command.title.to_lowercase()),
            )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Command;

    fn ranked(
        title: &str,
        score: i32,
        exact: bool,
        frecency: f64,
        kind: crate::model::CommandKind,
    ) -> RankedCommand {
        let mut command = Command::builtin("test", title, None, Vec::new());
        command.kind = kind;
        RankedCommand {
            command,
            score,
            exact,
            frecency,
            positions: Vec::new(),
        }
    }

    #[test]
    fn frecency_decays_with_age() {
        let now = 1_000_000;
        let fresh = frecency(10, now, now);
        let stale = frecency(10, now - 48 * 3600, now);
        assert!(fresh > stale);
        assert_eq!(frecency(0, now, now), 0.0);
    }

    #[test]
    fn frecency_halves_each_day() {
        let now = 1_000_000;
        let fresh = frecency(5, now, now);
        let one_day = frecency(5, now - 24 * 3600, now);
        let ratio = one_day / fresh;
        assert!((ratio - 0.5).abs() < 1e-9);
    }

    #[test]
    fn recent_command_beats_much_older_high_count_command() {
        let now = 1_000_000;
        let recent_once = frecency(1, now - 60, now);
        let old_many = frecency(20, now - 7 * 24 * 3600, now);
        assert!(recent_once > old_many);
    }

    #[test]
    fn suggestion_eligibility_filters_stale_unused_and_maintenance() {
        let now = 1_000_000;
        assert!(is_suggestion_eligible(
            "builtin:clipboard-history",
            1,
            now - 60,
            now
        ));
        assert!(!is_suggestion_eligible(
            "builtin:clipboard-history",
            0,
            now - 60,
            now
        ));
        assert!(!is_suggestion_eligible(
            "builtin:clipboard-history",
            5,
            now - SUGGESTION_MAX_AGE_SECONDS - 1,
            now
        ));
        for excluded in SUGGESTION_EXCLUDED_IDS {
            assert!(!is_suggestion_eligible(excluded, 10, now, now));
        }
    }

    #[test]
    fn exact_beats_higher_score() {
        let mut items = vec![
            ranked("alpha", 40, false, 5.0, crate::model::CommandKind::App),
            ranked("beta", 10, true, 0.0, crate::model::CommandKind::Plugin),
        ];
        sort_ranked(&mut items);
        assert_eq!(items[0].command.title, "beta");
    }

    #[test]
    fn score_beats_frecency() {
        let mut items = vec![
            ranked("alpha", 20, false, 0.0, crate::model::CommandKind::App),
            ranked("beta", 10, false, 9.0, crate::model::CommandKind::App),
        ];
        sort_ranked(&mut items);
        assert_eq!(items[0].command.title, "alpha");
    }

    #[test]
    fn frecency_then_kind_then_title_break_ties() {
        let mut items = vec![
            ranked("zulu", 10, false, 1.0, crate::model::CommandKind::Plugin),
            ranked("alpha", 10, false, 1.0, crate::model::CommandKind::Plugin),
            ranked("beta", 10, false, 1.0, crate::model::CommandKind::App),
            ranked("gamma", 10, false, 2.0, crate::model::CommandKind::Plugin),
        ];
        sort_ranked(&mut items);
        let titles: Vec<&str> = items
            .iter()
            .map(|item| item.command.title.as_str())
            .collect();
        assert_eq!(titles, vec!["gamma", "beta", "alpha", "zulu"]);
    }
}
