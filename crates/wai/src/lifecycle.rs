//! A session's lifecycle: whether it is in play, parked until a time, or put away.

use chrono::{DateTime, Datelike, Duration, Local, NaiveTime};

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

/// The wall clock in Unix seconds.
pub fn unix_now() -> i64 {
    Local::now().timestamp()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Hour,
    Evening,
    Tomorrow,
    Monday,
}

fn at_hour(now: DateTime<Local>, days_ahead: i64, hour: u32) -> Option<DateTime<Local>> {
    (now.date_naive() + Duration::days(days_ahead))
        .and_time(NaiveTime::from_hms_opt(hour, 0, 0)?)
        .and_local_timezone(Local)
        .earliest()
}

/// When a preset wakes the session; `None` when that moment already passed.
pub fn preset_until(p: Preset, now: DateTime<Local>) -> Option<DateTime<Local>> {
    match p {
        Preset::Hour => Some(now + Duration::minutes(60)),
        Preset::Evening => at_hour(now, 0, 18).filter(|t| *t > now),
        Preset::Tomorrow => at_hour(now, 1, 9),
        Preset::Monday => at_hour(now, 7 - i64::from(now.weekday().num_days_from_monday()), 9),
    }
}

/// A custom moment has to be at least a minute ahead.
pub fn custom_ok(at: DateTime<Local>, now: DateTime<Local>) -> bool {
    at - now >= Duration::seconds(60)
}

fn local(t: i64, now: DateTime<Local>) -> DateTime<Local> {
    DateTime::from_timestamp(t, 0).map_or(now, |d| d.with_timezone(&Local))
}

fn clock(t: DateTime<Local>) -> String {
    t.format("%-H:%M").to_string()
}

fn weekday_or_date(t: DateTime<Local>, days: i64) -> String {
    t.format(if (2..=6).contains(&days) {
        "%A"
    } else {
        "%b %-d"
    })
    .to_string()
}

/// "today", "tomorrow", a weekday within the next 6 days, else "Dec 24".
fn day_ahead(t: DateTime<Local>, now: DateTime<Local>) -> String {
    match (t.date_naive() - now.date_naive()).num_days() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        days => weekday_or_date(t, days),
    }
}

/// "Today", "Yesterday", a weekday within the last 6 days, else "Dec 2".
#[allow(dead_code)] // TEMP: the topbar, inspector and banner call it in Phase 5
fn day_behind(t: DateTime<Local>, now: DateTime<Local>) -> String {
    match (now.date_naive() - t.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        days => weekday_or_date(t, days),
    }
}

/// The row's subtitle: "Until tomorrow, 9:00".
pub fn row_until(until: i64, now: DateTime<Local>) -> String {
    let t = local(until, now);
    format!("Until {}, {}", day_ahead(t, now), clock(t))
}

/// The snooze banner: "Snoozed until tomorrow at 9:00."
#[allow(dead_code)] // TEMP: the topbar, inspector and banner call it in Phase 5
pub fn banner(until: i64, now: DateTime<Local>) -> String {
    let t = local(until, now);
    format!("Snoozed until {} at {}.", day_ahead(t, now), clock(t))
}

/// The topbar status: "Snoozed until 16:20" today, "Snoozed until tomorrow" otherwise.
#[allow(dead_code)] // TEMP: the topbar, inspector and banner call it in Phase 5
pub fn topbar(until: i64, now: DateTime<Local>) -> String {
    let t = local(until, now);
    match day_ahead(t, now).as_str() {
        "today" => format!("Snoozed until {}", clock(t)),
        day => format!("Snoozed until {day}"),
    }
}

/// When it was snoozed, for the inspector: "Today, 16:20".
#[allow(dead_code)] // TEMP: the topbar, inspector and banner call it in Phase 5
pub fn snoozed_on(at: i64, now: DateTime<Local>) -> String {
    let t = local(at, now);
    format!("{}, {}", day_behind(t, now), clock(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    use chrono::TimeZone;

    fn at(d: u32, h: u32, m: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap()
    }

    #[test]
    fn hour_is_sixty_minutes_ahead() {
        let now = at(16, 10, 15);
        assert_eq!(preset_until(Preset::Hour, now), Some(at(16, 11, 15)));
    }

    #[test]
    fn evening_is_six_pm_today() {
        assert_eq!(
            preset_until(Preset::Evening, at(16, 9, 0)),
            Some(at(16, 18, 0))
        );
    }

    #[test]
    fn evening_is_none_from_six_pm() {
        assert_eq!(
            preset_until(Preset::Evening, at(16, 17, 59)),
            Some(at(16, 18, 0))
        );
        assert_eq!(preset_until(Preset::Evening, at(16, 18, 0)), None);
        assert_eq!(preset_until(Preset::Evening, at(16, 23, 0)), None);
    }

    #[test]
    fn tomorrow_is_nine_am_next_day() {
        assert_eq!(
            preset_until(Preset::Tomorrow, at(16, 10, 0)),
            Some(at(17, 9, 0))
        );
        assert_eq!(
            preset_until(Preset::Tomorrow, at(16, 23, 30)),
            Some(at(17, 9, 0))
        );
    }

    #[test]
    fn monday_is_next_monday_nine_am() {
        // 2026-12-16 is a Wednesday, the 20th a Sunday, the 21st a Monday.
        assert_eq!(
            preset_until(Preset::Monday, at(16, 10, 0)),
            Some(at(21, 9, 0))
        );
        assert_eq!(
            preset_until(Preset::Monday, at(20, 10, 0)),
            Some(at(21, 9, 0))
        );
        assert_eq!(
            preset_until(Preset::Monday, at(21, 10, 0)),
            Some(at(28, 9, 0))
        );
    }

    #[test]
    fn custom_needs_a_minute_ahead() {
        let now = at(16, 10, 0);
        assert!(!custom_ok(now + Duration::seconds(59), now));
        assert!(custom_ok(now + Duration::seconds(60), now));
    }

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

    // now is Wednesday 2026-12-16 10:00.
    #[test]
    fn day_words_ahead() {
        let now = at(16, 10, 0);
        assert_eq!(day_ahead(at(16, 18, 0), now), "today");
        assert_eq!(day_ahead(at(17, 9, 0), now), "tomorrow");
        assert_eq!(day_ahead(at(18, 9, 0), now), "Friday");
        assert_eq!(day_ahead(at(22, 9, 0), now), "Tuesday");
        assert_eq!(day_ahead(at(24, 9, 0), now), "Dec 24");
        assert_eq!(day_ahead(at(23, 9, 0), now), "Dec 23");
    }

    #[test]
    fn day_words_behind() {
        let now = at(16, 10, 0);
        assert_eq!(day_behind(at(16, 8, 0), now), "Today");
        assert_eq!(day_behind(at(15, 8, 0), now), "Yesterday");
        assert_eq!(day_behind(at(12, 8, 0), now), "Saturday");
        assert_eq!(day_behind(at(10, 8, 0), now), "Thursday");
        assert_eq!(day_behind(at(9, 8, 0), now), "Dec 9");
        assert_eq!(day_behind(at(2, 8, 0), now), "Dec 2");
    }

    #[test]
    fn row_until_reads_until_day_time() {
        let now = at(16, 10, 0);
        assert_eq!(
            row_until(at(17, 9, 0).timestamp(), now),
            "Until tomorrow, 9:00"
        );
        assert_eq!(
            row_until(at(16, 18, 5).timestamp(), now),
            "Until today, 18:05"
        );
    }

    #[test]
    fn banner_reads_snoozed_until_day_at_time() {
        let now = at(16, 10, 0);
        assert_eq!(
            banner(at(17, 9, 0).timestamp(), now),
            "Snoozed until tomorrow at 9:00."
        );
    }

    #[test]
    fn topbar_reads_time_today_or_day() {
        let now = at(16, 10, 0);
        assert_eq!(
            topbar(at(16, 16, 20).timestamp(), now),
            "Snoozed until 16:20"
        );
        assert_eq!(
            topbar(at(17, 9, 0).timestamp(), now),
            "Snoozed until tomorrow"
        );
        assert_eq!(
            topbar(at(18, 9, 0).timestamp(), now),
            "Snoozed until Friday"
        );
    }

    #[test]
    fn snoozed_on_reads_day_and_time() {
        let now = at(16, 17, 0);
        assert_eq!(snoozed_on(at(16, 16, 20).timestamp(), now), "Today, 16:20");
        assert_eq!(snoozed_on(at(15, 8, 5).timestamp(), now), "Yesterday, 8:05");
    }
}
