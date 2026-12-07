//! View-model of the flag table: apply results, status texts, filtering, sorting and editing.
//! (The C++ version split this over QAbstractTableModel + QSortFilterProxyModel.)

use std::collections::HashMap;

use super::store::FlagStore;
use crate::core::apply::{FlagResult, FlagStatus, is_failed};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Value,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOutcome {
    /// The value was stored (the old apply result is dropped: the flag is pending again).
    Changed,
    /// The text equals the current value.
    Unchanged,
    /// Empty text or unknown flag.
    Rejected,
}

#[derive(Debug, Default)]
pub struct FlagTable {
    results: HashMap<String, FlagResult>,
}

/// Ascending sort order: failed first, then pending, finally applied.
fn sort_rank(status: FlagStatus) -> u8 {
    match status {
        FlagStatus::Applied => 2,
        FlagStatus::Pending => 1,
        _ => 0,
    }
}

impl FlagTable {
    pub fn status_text(status: FlagStatus) -> &'static str {
        match status {
            FlagStatus::Applied => "✓ Applied",
            FlagStatus::Pending => "— Pending",
            _ => "✗ Failed",
        }
    }

    pub fn status_of(&self, name: &str) -> FlagStatus {
        self.results.get(name).map_or(FlagStatus::Pending, |result| result.status)
    }

    pub fn result_of(&self, name: &str) -> Option<&FlagResult> {
        self.results.get(name)
    }

    pub fn set_apply_results(&mut self, results: HashMap<String, FlagResult>) {
        self.results = results;
    }

    pub fn clear_apply_results(&mut self) {
        self.results.clear();
    }

    /// Drops the results of flags that no longer exist (after add / remove).
    pub fn prune(&mut self, store: &FlagStore) {
        self.results.retain(|name, _| store.entries().contains_key(name));
    }

    pub fn failed_count(&self, store: &FlagStore) -> usize {
        store.entries().keys().filter(|name| is_failed(self.status_of(name))).count()
    }

    /// Applies an edit of the VALUE column.
    pub fn edit_value(&mut self, store: &mut FlagStore, name: &str, text: &str) -> EditOutcome {
        let text = text.trim();
        if text.is_empty() {
            return EditOutcome::Rejected; // a value cannot be blanked out
        }
        match store.value(name) {
            None => return EditOutcome::Rejected,
            Some(current) if current == text => return EditOutcome::Unchanged,
            Some(_) => {}
        }
        if !store.set_value(name, text) {
            return EditOutcome::Rejected;
        }
        self.results.remove(name);
        EditOutcome::Changed
    }

    /// The names to show: filtered (case-insensitive text over name, value and status text,
    /// optionally only failed flags) and sorted.
    pub fn rows(
        &self,
        store: &FlagStore,
        query: &str,
        failed_only: bool,
        sort: SortColumn,
        ascending: bool,
    ) -> Vec<String> {
        let needle = query.to_lowercase();
        let mut rows: Vec<&String> = store
            .entries()
            .iter()
            .filter(|(name, value)| {
                let status = self.status_of(name);
                if failed_only && !is_failed(status) {
                    return false;
                }
                needle.is_empty()
                    || name.to_lowercase().contains(&needle)
                    || value.to_lowercase().contains(&needle)
                    || Self::status_text(status).to_lowercase().contains(&needle)
            })
            .map(|(name, _)| name)
            .collect();

        // `sort_by` is stable: ties keep the alphabetical order of the store.
        rows.sort_by(|a, b| {
            let ordering = match sort {
                SortColumn::Name => a.cmp(b),
                SortColumn::Value => store.value(a).cmp(&store.value(b)),
                SortColumn::Status => sort_rank(self.status_of(a)).cmp(&sort_rank(self.status_of(b))),
            };
            if ascending { ordering } else { ordering.reverse() }
        });
        rows.into_iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store_with(flags: serde_json::Value) -> FlagStore {
        let mut store = FlagStore::default();
        store.merge(flags.as_object().unwrap());
        store
    }

    fn result(status: FlagStatus) -> FlagResult {
        FlagResult { status, detail: String::new() }
    }

    #[test]
    fn status_defaults_to_pending() {
        let table = FlagTable::default();
        assert_eq!(table.status_of("anything"), FlagStatus::Pending);
        assert_eq!(FlagTable::status_text(FlagStatus::Pending), "— Pending");
        assert_eq!(FlagTable::status_text(FlagStatus::Applied), "✓ Applied");
        assert_eq!(FlagTable::status_text(FlagStatus::VerifyFailed), "✗ Failed");
    }

    #[test]
    fn failed_count_ignores_unknown_flags() {
        let store = store_with(json!({"A": 1, "B": 2}));
        let mut table = FlagTable::default();
        table.set_apply_results(HashMap::from([
            ("A".to_string(), result(FlagStatus::MissingOffset)),
            ("B".to_string(), result(FlagStatus::Applied)),
            ("Gone".to_string(), result(FlagStatus::WriteFailed)),
        ]));
        assert_eq!(table.failed_count(&store), 1);
    }

    #[test]
    fn prune_drops_results_of_removed_flags() {
        let store = store_with(json!({"A": 1}));
        let mut table = FlagTable::default();
        table.set_apply_results(HashMap::from([
            ("A".to_string(), result(FlagStatus::Applied)),
            ("Gone".to_string(), result(FlagStatus::Applied)),
        ]));
        table.prune(&store);
        assert!(table.result_of("Gone").is_none());
        assert_eq!(table.status_of("A"), FlagStatus::Applied);
    }

    #[test]
    fn edit_value_rules() {
        let mut store = store_with(json!({"A": 1}));
        let mut table = FlagTable::default();
        table.set_apply_results(HashMap::from([("A".to_string(), result(FlagStatus::Applied))]));

        assert_eq!(table.edit_value(&mut store, "A", "   "), EditOutcome::Rejected);
        assert_eq!(table.edit_value(&mut store, "Nope", "5"), EditOutcome::Rejected);
        assert_eq!(table.edit_value(&mut store, "A", " 1 "), EditOutcome::Unchanged);
        assert_eq!(table.status_of("A"), FlagStatus::Applied);

        assert_eq!(table.edit_value(&mut store, "A", " 9 "), EditOutcome::Changed);
        assert_eq!(store.value("A"), Some("9"));
        assert_eq!(table.status_of("A"), FlagStatus::Pending, "editing resets the result");
    }

    #[test]
    fn rows_filter_by_name_value_and_status() {
        let store = store_with(json!({"Alpha": 1, "Beta": 200, "Gamma": true}));
        let mut table = FlagTable::default();
        table.set_apply_results(HashMap::from([("Beta".to_string(), result(FlagStatus::Applied))]));

        let all = table.rows(&store, "", false, SortColumn::Name, true);
        assert_eq!(all, ["Alpha", "Beta", "Gamma"]);
        assert_eq!(table.rows(&store, "ALP", false, SortColumn::Name, true), ["Alpha"]);
        assert_eq!(table.rows(&store, "200", false, SortColumn::Name, true), ["Beta"]);
        assert_eq!(table.rows(&store, "applied", false, SortColumn::Name, true), ["Beta"]);
        assert_eq!(table.rows(&store, "pending", false, SortColumn::Name, true), ["Alpha", "Gamma"]);
    }

    #[test]
    fn failed_only_filter() {
        let store = store_with(json!({"A": 1, "B": 2, "C": 3}));
        let mut table = FlagTable::default();
        table.set_apply_results(HashMap::from([
            ("A".to_string(), result(FlagStatus::Applied)),
            ("B".to_string(), result(FlagStatus::VerifyFailed)),
        ]));
        assert_eq!(table.rows(&store, "", true, SortColumn::Name, true), ["B"]);
    }

    #[test]
    fn sorting_by_name_value_and_status() {
        let store = store_with(json!({"A": 30, "B": 10, "C": 20}));
        let mut table = FlagTable::default();
        table.set_apply_results(HashMap::from([
            ("A".to_string(), result(FlagStatus::Applied)),
            ("C".to_string(), result(FlagStatus::MissingOffset)),
        ]));

        assert_eq!(table.rows(&store, "", false, SortColumn::Name, false), ["C", "B", "A"]);
        assert_eq!(table.rows(&store, "", false, SortColumn::Value, true), ["B", "C", "A"]);
        // failed (C), pending (B), applied (A)
        assert_eq!(table.rows(&store, "", false, SortColumn::Status, true), ["C", "B", "A"]);
        assert_eq!(table.rows(&store, "", false, SortColumn::Status, false), ["A", "B", "C"]);
    }
}
