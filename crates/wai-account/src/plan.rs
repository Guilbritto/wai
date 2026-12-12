//! Which side wins each synced item: the settings file, the extensions list, each extension's
//! data. Pure: the engine reads both snapshots and carries the plan out.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// When an item last changed (unix ms, the changing computer's clock) and its content hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub changed_at: i64,
    pub hash: String,
}

/// Item name (`settings`, `extensions`, `ext.<id>`) to its stamp.
pub type Snapshot = BTreeMap<String, Stamp>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Write the gist's copy here.
    Apply,
    /// Send the local copy to the gist.
    Upload,
    /// Both sides hold the same content.
    Keep,
}

pub type Plan = BTreeMap<String, Action>;

/// Per item, the later `changed_at` wins; an equal hash needs nothing. An item on one side only
/// goes to the other.
pub fn plan(local: &Snapshot, remote: &Snapshot) -> Plan {
    let mut plan = Plan::new();
    for (item, mine) in local {
        let action = match remote.get(item) {
            None => Action::Upload,
            Some(theirs) if theirs.hash == mine.hash => Action::Keep,
            // A tie goes to the gist, so every computer ends on the same copy.
            Some(theirs) if theirs.changed_at >= mine.changed_at => Action::Apply,
            Some(_) => Action::Upload,
        };
        plan.insert(item.clone(), action);
    }
    for item in remote.keys() {
        plan.entry(item.clone()).or_insert(Action::Apply);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(changed_at: i64, hash: &str) -> Stamp {
        Stamp {
            changed_at,
            hash: hash.into(),
        }
    }

    fn snapshot(items: &[(&str, i64, &str)]) -> Snapshot {
        items
            .iter()
            .map(|(item, at, hash)| (item.to_string(), stamp(*at, hash)))
            .collect()
    }

    #[test]
    fn newer_remote_items_apply() {
        let local = snapshot(&[("settings", 100, "a"), ("extensions", 100, "b")]);
        let remote = snapshot(&[
            ("settings", 200, "a2"),
            ("extensions", 300, "b2"),
            ("ext.wai-notes", 50, "n"),
        ]);
        let got = plan(&local, &remote);
        assert_eq!(got.len(), 3);
        assert_eq!(got["settings"], Action::Apply);
        assert_eq!(got["extensions"], Action::Apply);
        // Not here at all: older than nothing, so it applies.
        assert_eq!(got["ext.wai-notes"], Action::Apply);
    }

    #[test]
    fn later_change_wins_per_item() {
        // Settings changed later here, the extensions list later on the other computer.
        let local = snapshot(&[
            ("settings", 500, "mine"),
            ("extensions", 100, "mine"),
            ("ext.wai-todo", 10, "t"),
        ]);
        let remote = snapshot(&[("settings", 400, "theirs"), ("extensions", 200, "theirs")]);
        let got = plan(&local, &remote);
        assert_eq!(got.len(), 3);
        assert_eq!(got["settings"], Action::Upload);
        assert_eq!(got["extensions"], Action::Apply);
        // Missing from the gist: uploaded.
        assert_eq!(got["ext.wai-todo"], Action::Upload);
    }

    #[test]
    fn equal_hash_does_nothing() {
        // Same content: nothing moves, whichever time is later.
        let local = snapshot(&[("settings", 900, "same"), ("extensions", 100, "list")]);
        let remote = snapshot(&[("settings", 100, "same"), ("extensions", 900, "list")]);
        let got = plan(&local, &remote);
        assert_eq!(got.len(), 2);
        assert_eq!(got["settings"], Action::Keep);
        assert_eq!(got["extensions"], Action::Keep);
        assert!(plan(&Snapshot::new(), &Snapshot::new()).is_empty());
    }
}
