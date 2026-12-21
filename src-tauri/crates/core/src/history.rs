//! The rules that decide whether a query is written into the search history.
//!
//! The decision lives in the core so the interface never has to decide it.
//! The frontend only reports the query that was typed; the backend decides
//! whether it becomes part of the history.

/// The command id of the builtin that clears the history.
pub const CLEAR_HISTORY_COMMAND: &str = "builtin:clear-history";

/// True when a successful activation of `command_id` with `query` should be
/// remembered in the search history.
///
/// * A disabled history never records anything.
/// * An empty query is not a search.
/// * Clearing the history must not write itself back into it.
/// * A calculation is a copy action, not a search worth remembering.
pub fn should_record(kind: &str, command_id: &str, query: &str, enabled: bool) -> bool {
    if !enabled {
        return false;
    }
    if query.trim().is_empty() {
        return false;
    }
    if command_id == CLEAR_HISTORY_COMMAND {
        return false;
    }
    if kind == "calculator" {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_normal_result_is_remembered() {
        assert!(should_record("app", "app:com.apple.Safari", "safari", true));
    }

    #[test]
    fn a_disabled_history_records_nothing() {
        assert!(!should_record(
            "app",
            "app:com.apple.Safari",
            "safari",
            false
        ));
    }

    #[test]
    fn an_empty_query_is_not_a_search() {
        assert!(!should_record("app", "app:com.apple.Safari", "   ", true));
    }

    #[test]
    fn clearing_the_history_does_not_write_itself_back() {
        assert!(!should_record(
            "builtin",
            CLEAR_HISTORY_COMMAND,
            "clear",
            true
        ));
    }

    #[test]
    fn a_calculation_is_not_a_search() {
        assert!(!should_record("calculator", "calculator:1+1", "1+1", true));
    }
}
