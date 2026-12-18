//! A session's lifecycle: whether it is in play, parked until a time, or put away.

/// Times are Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lifecycle {
    #[default]
    Active,
    Snoozed {
        until: i64,
        at: i64,
    },
    Done,
}

pub fn name(l: &Lifecycle) -> &'static str {
    match l {
        Lifecycle::Active => "active",
        Lifecycle::Snoozed { .. } => "snoozed",
        Lifecycle::Done => "done",
    }
}

/// A snooze that ran out while wai was closed comes back Active.
pub fn restored(l: Lifecycle, now: i64) -> Lifecycle {
    match l {
        Lifecycle::Snoozed { until, .. } if until <= now => Lifecycle::Active,
        l => l,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_wakes_a_passed_snooze() {
        let l = Lifecycle::Snoozed { until: 100, at: 40 };
        assert_eq!(restored(l, 100), Lifecycle::Active);
        assert_eq!(restored(l, 500), Lifecycle::Active);
    }

    #[test]
    fn restored_keeps_a_future_snooze_and_done() {
        let l = Lifecycle::Snoozed { until: 100, at: 40 };
        assert_eq!(restored(l, 99), l);
        assert_eq!(restored(Lifecycle::Done, 500), Lifecycle::Done);
        assert_eq!(restored(Lifecycle::Active, 500), Lifecycle::Active);
    }

    #[test]
    fn names_are_active_snoozed_done() {
        assert_eq!(name(&Lifecycle::Active), "active");
        assert_eq!(name(&Lifecycle::Snoozed { until: 2, at: 1 }), "snoozed");
        assert_eq!(name(&Lifecycle::Done), "done");
        assert_eq!(Lifecycle::default(), Lifecycle::Active);
    }
}
