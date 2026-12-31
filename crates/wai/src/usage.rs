//! The limits of the account's plan: what the agent reports of them, how long a report holds, and
//! the rings the footer draws. A ring shows only a number the agent gave; without one the footer
//! has today's words.

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::time::Duration;

use chrono::{DateTime, Local};
use gpui_kit::*;
use serde_json::Value;
use wai_ext::panel::{Tone, clamp};

use crate::aurora;
use crate::lifecycle::{clock, day_ahead};
use crate::sidebar::now;
use crate::workspace::Workspace;

/// A limit that starts over by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Limit {
    FiveHours,
    Week,
}

impl Limit {
    const ALL: [Self; 2] = [Self::FiveHours, Self::Week];

    /// What the agent calls it.
    fn key(self) -> &'static str {
        match self {
            Self::FiveHours => "five_hour",
            Self::Week => "seven_day",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::FiveHours => "bottombar-usage-five-hours",
            Self::Week => "bottombar-usage-week",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::FiveHours => "Claude 5-hour limit",
            Self::Week => "Claude weekly limit",
        }
    }
}

/// How much of a limit is used, and when it starts over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Level {
    pub percent: u32,
    pub resets_at: Option<i64>,
}

/// What the agent reports of the account's limits. Times are Unix seconds.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RateLimit {
    /// `allowed`, `allowed_warning` or `rejected`: whether it answers now.
    pub status: String,
    /// The limit `status` speaks of, when it is one wai knows.
    pub limit: Option<Limit>,
    pub resets_at: Option<i64>,
    /// The limits that came with a number.
    pub levels: BTreeMap<Limit, Level>,
}

/// Unix seconds; above 10^12 they are milliseconds.
fn seconds(v: Option<&Value>) -> Option<i64> {
    let t = v?;
    let t = t.as_i64().or_else(|| t.as_f64().map(|f| f as i64))?;
    Some(if t > 1_000_000_000_000 { t / 1000 } else { t })
}

/// The report in an agent's `_claude/rateLimit` metadata, which is the Claude Agent SDK's
/// `SDKRateLimitInfo` as it came; none without a string `status`. `utilization` is a fraction,
/// past 1 when more was used than the plan gives, of the one limit `rateLimitType` names. Its
/// `unifiedWindows` has every limit's, but Claude marks it internal and the SDK does not declare
/// it: wai does not read it.
pub(crate) fn rate_limit(meta: &Value) -> Option<RateLimit> {
    let status = meta.get("status")?.as_str()?.to_string();
    let resets_at = seconds(meta.get("resetsAt"));
    // Ten times the plan is no fraction of it: a number wai cannot read is not shown.
    let level = (meta.get("utilization").and_then(Value::as_f64))
        .filter(|used| (0. ..10.).contains(used))
        .map(|used| Level {
            percent: (used * 100.).round() as u32,
            resets_at,
        });
    let named = meta.get("rateLimitType").and_then(Value::as_str);
    let limit = Limit::ALL.into_iter().find(|l| named == Some(l.key()));
    Some(RateLimit {
        status,
        limit,
        resets_at,
        levels: limit.zip(level).into_iter().collect(),
    })
}

/// The account's limits as last reported, each until its own reset.
#[derive(Default)]
pub(crate) struct Usage {
    /// The last report, its levels moved to `levels`.
    last: Option<RateLimit>,
    levels: BTreeMap<Limit, Level>,
    /// Drops what the next reset ends.
    wake: Option<Task<()>>,
}

impl Usage {
    /// Takes `report` in; a limit it has no number for keeps the last one. Whether anything
    /// changed.
    fn take(&mut self, mut report: RateLimit, now: i64) -> bool {
        let before = (self.last.clone(), self.levels.clone());
        self.levels.append(&mut report.levels);
        self.last = Some(report);
        self.expire(now);
        before != (self.last.clone(), self.levels.clone())
    }

    /// Drops what started over by `at`.
    fn expire(&mut self, at: i64) {
        let holds = |resets_at: Option<i64>| resets_at.is_none_or(|t| t > at);
        self.last.take_if(|r| !holds(r.resets_at));
        self.levels.retain(|_, l| holds(l.resets_at));
    }

    fn next_reset(&self) -> Option<i64> {
        let levels = self.levels.values().map(|l| l.resets_at);
        levels
            .chain([self.last.as_ref().and_then(|r| r.resets_at)])
            .flatten()
            .min()
    }

    /// What the footer shows: a ring for each limit with a number, and today's words when there is
    /// none, or when they are about a limit without one. `wide` leaves room for the reset beside
    /// what waits for it.
    pub(crate) fn items(&self, wide: bool) -> Vec<UsageItem> {
        let now = now();
        let held = |resets_at: Option<i64>| resets_at.is_none_or(|t| t > now.timestamp());
        let last = self.last.as_ref().filter(|r| held(r.resets_at));
        let levels = self.levels.iter().filter(|(_, l)| held(l.resets_at));
        let mut items: Vec<UsageItem> = levels
            .map(|(&limit, level)| {
                let percent = level.percent;
                let status = last.filter(|r| r.limit == Some(limit));
                let (short, said, tone) = match status.map(|r| r.status.as_str()) {
                    Some("rejected") => {
                        let said = "Limit reached".to_string();
                        (said.clone(), said, Tone::Danger)
                    }
                    Some("allowed_warning") => (
                        format!("Near limit, {percent}%"),
                        format!("Near limit, {percent}% used"),
                        Tone::Warning,
                    ),
                    _ => (
                        format!("{percent}%"),
                        format!("{percent}% used"),
                        Tone::Neutral,
                    ),
                };
                let line = format!("{said}{}", resets(level.resets_at, now));
                UsageItem {
                    id: limit.id(),
                    percent: Some(percent),
                    words: match tone != Tone::Neutral && wide {
                        true => line.clone(),
                        false => short,
                    },
                    tone,
                    title: limit.name(),
                    line,
                }
            })
            .collect();
        if let Some(r) = last {
            let ringed = r.limit.is_some_and(|l| self.levels.contains_key(&l));
            if items.is_empty() || (r.status != "allowed" && !ringed) {
                items.push(words(r, wide, now));
            }
        }
        items
    }
}

/// An item of the footer about the account's limits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsageItem {
    pub id: &'static str,
    /// Its ring's; none without a number.
    pub percent: Option<u32>,
    pub words: String,
    pub tone: Tone,
    /// Its card's heading and the line under it; together, its name aloud.
    pub title: &'static str,
    pub line: String,
}

/// ", resets 14:20" today, ", resets Monday, 9:00" later on; nothing without a time.
fn resets(at: Option<i64>, now: DateTime<Local>) -> String {
    let Some(at) = at.and_then(|t| DateTime::from_timestamp(t, 0)) else {
        return String::new();
    };
    let at = at.with_timezone(&Local);
    match at.date_naive() == now.date_naive() {
        true => format!(", resets {}", clock(at)),
        false => format!(", resets {}, {}", day_ahead(at, now), clock(at)),
    }
}

/// A report without a number, in words.
fn words(r: &RateLimit, wide: bool, now: DateTime<Local>) -> UsageItem {
    let (said, tone) = match r.status.as_str() {
        "allowed" => ("Usage ok".to_string(), Tone::Neutral),
        "allowed_warning" => ("Near usage limit".into(), Tone::Warning),
        "rejected" => ("Usage limit reached".into(), Tone::Danger),
        other => (clamp(other, 32), Tone::Neutral),
    };
    let line = format!("{said}{}", resets(r.resets_at, now));
    UsageItem {
        id: "bottombar-usage",
        percent: None,
        words: match tone != Tone::Neutral && wide {
            true => line.clone(),
            false => said,
        },
        tone,
        title: r.limit.map_or("Claude usage limit", Limit::name),
        line,
    }
}

/// Over this much a ring is red.
const HIGH: u32 = 80;

fn ring_ink(percent: u32, cx: &App) -> Hsla {
    match percent > HIGH {
        true => aurora::erro(cx),
        false => aurora::tinta_2(cx),
    }
}

/// How much of a limit is used: a 15 px ring that fills clockwise from its top.
pub(crate) fn ring(percent: u32, cx: &App) -> impl IntoElement + use<> {
    const STROKE: f32 = 2.4;
    let (track, ink) = (aurora::borda_forte(cx), ring_ink(percent, cx));
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (center, r) = (bounds.center(), px(5.6));
            let at = |turn: f32| {
                let (sin, cos) = (turn * TAU).sin_cos();
                center + point(r * sin, -r * cos)
            };
            let mut arc = |turn: f32, color: Hsla| {
                let mut path = PathBuilder::stroke(px(STROKE));
                path.move_to(at(0.));
                // By halves: an arc that ends where it starts draws nothing.
                if turn > 0.5 {
                    path.arc_to(point(r, r), px(0.), false, true, at(0.5));
                }
                path.arc_to(point(r, r), px(0.), false, true, at(turn));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            arc(1., track);
            let turn = (percent as f32 / 100.).min(1.);
            if turn > 0. {
                arc(turn, ink);
                // gpui's strokes end square.
                for end in [at(0.), at(turn)] {
                    let cap = Bounds::centered_at(end, size(px(STROKE), px(STROKE)));
                    window.paint_quad(fill(cap, ink).corner_radii(px(STROKE / 2.)));
                }
            }
        },
    )
    .flex_none()
    .size(px(15.))
}

/// The longest wait a wake is scheduled for.
const MAX_WAKE: Duration = Duration::from_secs(30 * 24 * 3600);

impl Workspace {
    /// Stores the report, and drops each part of it at its reset.
    pub(crate) fn set_rate_limit(&mut self, r: RateLimit, cx: &mut Context<Self>) {
        let now = now().timestamp();
        // Nothing changes, and the wake stays: it is for this very reset.
        if self.usage.take(r, now) {
            self.wake_at_reset(now, cx);
            cx.notify();
        }
    }

    /// One timer, for the next reset.
    fn wake_at_reset(&mut self, now: i64, cx: &mut Context<Self>) {
        let wake = |at: i64| {
            let wait = Duration::from_secs(at.abs_diff(now));
            // A reset further away than this is not worth a timer.
            (wait <= MAX_WAKE).then(|| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    this.update(cx, |this, cx| {
                        this.usage.expire(at);
                        this.wake_at_reset(at, cx);
                        cx.notify();
                    })
                    .ok();
                })
            })
        };
        self.usage.wake = self.usage.next_reset().and_then(wake);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use chrono::{DateTime, Local, TimeZone as _};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use serde_json::{Value, json};
    use wai_agent::SessionEvent;
    use wai_ext::panel::Tone;

    use super::{Level, Limit, RateLimit, Usage, rate_limit, resets, ring_ink};
    use crate::aurora;
    use crate::lifecycle::unix_now;
    use crate::sidebar::tests::{label, pin_clock};
    use crate::workspace::tests::{fake_settings, open, start_now};

    fn level(percent: u32, resets_at: Option<i64>) -> Level {
        Level { percent, resets_at }
    }

    fn report(status: &str, resets_at: Option<i64>) -> RateLimit {
        RateLimit {
            status: status.into(),
            resets_at,
            ..Default::default()
        }
    }

    /// `report` with a number for `limit`, which starts over at the same time.
    fn used(limit: Limit, percent: u32, resets_at: Option<i64>) -> RateLimit {
        RateLimit {
            limit: Some(limit),
            levels: [(limit, level(percent, resets_at))].into(),
            ..report("allowed", resets_at)
        }
    }

    #[test]
    fn rate_limit_reads_status_and_reset() {
        let read = |v: Value| rate_limit(&v);
        let warn = |resets_at| Some(report("allowed_warning", resets_at));
        for resets_at in [
            json!(1800000000),
            json!(1800000000000_i64),
            json!(1800000000.0),
        ] {
            assert_eq!(
                read(json!({"status": "allowed_warning", "resetsAt": resets_at})),
                warn(Some(1800000000))
            );
        }
        assert_eq!(read(json!({"status": "allowed_warning"})), warn(None));
        assert_eq!(read(json!({"resetsAt": 1800000000})), None);
    }

    /// The number is the agent's own, of the one limit its report is about.
    #[test]
    fn rate_limit_reads_each_limits_number() {
        let read = |v: Value| rate_limit(&v).unwrap();
        let one = read(json!({
            "status": "rejected", "rateLimitType": "five_hour", "utilization": 1.01,
            "resetsAt": 1800000000,
        }));
        assert_eq!(one.limit, Some(Limit::FiveHours));
        assert_eq!(
            one.levels,
            [(Limit::FiveHours, level(101, Some(1800000000)))].into()
        );
        // A number of a limit wai cannot name, one from a field that is Claude's own business, or
        // no number: no ring.
        for v in [
            json!({"status": "allowed", "rateLimitType": "seven_day_opus", "utilization": 0.5}),
            json!({"status": "allowed", "rateLimitType": "five_hour", "resetsAt": 1800000000}),
            json!({"status": "allowed", "unifiedWindows": {"five_hour": {"utilization": 0.5}}}),
            json!({"status": "allowed", "rateLimitType": "five_hour", "utilization": 52}),
        ] {
            assert_eq!(read(v).levels, BTreeMap::new());
        }
    }

    /// Without a number there is no ring: the words, and their reset when they wait for it.
    #[gpui_kit::test]
    fn no_number_no_ring(_cx: &mut TestAppContext) {
        let now = pin_clock(10, 0);
        let today = now.timestamp() + 4 * 3600 + 20 * 60;
        let shown = |status: &str, resets_at, wide| {
            let mut usage = Usage::default();
            usage.take(report(status, resets_at), now.timestamp());
            let [item] = &usage.items(wide)[..] else {
                panic!("one item")
            };
            assert_eq!((item.id, item.percent), ("bottombar-usage", None));
            (item.words.clone(), item.tone, item.line.clone())
        };
        let words = |words: &str, tone, line: &str| (words.to_string(), tone, line.to_string());
        assert_eq!(
            shown("allowed", None, true),
            words("Usage ok", Tone::Neutral, "Usage ok")
        );
        assert_eq!(
            shown("allowed", Some(today), true),
            words("Usage ok", Tone::Neutral, "Usage ok, resets 14:20")
        );
        let near = "Near usage limit, resets 14:20";
        assert_eq!(
            shown("allowed_warning", Some(today), true),
            words(near, Tone::Warning, near)
        );
        assert_eq!(
            shown("allowed_warning", Some(today), false),
            words("Near usage limit", Tone::Warning, near)
        );
        let reached = "Usage limit reached, resets Friday, 9:00";
        let friday = now.timestamp() + 47 * 3600;
        assert_eq!(
            shown("rejected", Some(friday), true),
            words(reached, Tone::Danger, reached)
        );
        // No time, no suffix.
        for none in [None, Some(i64::MAX)] {
            assert_eq!(shown("rejected", none, true).0, "Usage limit reached");
        }
        assert_eq!(
            shown("weird", None, true),
            words("weird", Tone::Neutral, "weird")
        );
    }

    /// Each limit keeps its last number: a report on the other, or one without a number, leaves
    /// it, and it goes at its own reset.
    #[gpui_kit::test]
    fn limits_stay_apart_until_their_own_reset(_cx: &mut TestAppContext) {
        let now = pin_clock(10, 0).timestamp();
        let (soon, later) = (now + 60, now + 3600);
        let mut usage = Usage::default();
        let shown = |usage: &Usage| {
            let items = usage.items(true).into_iter();
            items.map(|i| (i.id, i.words)).collect::<Vec<_>>()
        };
        let (five, week) = ("bottombar-usage-five-hours", "bottombar-usage-week");
        assert!(usage.take(used(Limit::Week, 31, Some(later)), now));
        assert!(usage.take(used(Limit::FiveHours, 52, Some(soon)), now));
        assert_eq!(shown(&usage), [(five, "52%".into()), (week, "31%".into())]);
        assert!(!usage.take(used(Limit::FiveHours, 52, Some(soon)), now));
        usage.take(report("allowed", None), now);
        assert_eq!(shown(&usage), [(five, "52%".into()), (week, "31%".into())]);
        assert_eq!(usage.next_reset(), Some(soon));
        usage.expire(soon);
        assert_eq!(shown(&usage), [(week, "31%".to_string())]);
        // A number that has already started over is not taken.
        usage.take(used(Limit::FiveHours, 99, Some(now - 5)), now);
        assert_eq!(shown(&usage), [(week, "31%".to_string())]);
        usage.expire(later);
        assert!(shown(&usage).is_empty());
    }

    /// A timer is late when the Mac slept over a reset: what is drawn goes by the clock.
    #[gpui_kit::test]
    fn a_reset_that_passed_shows_nothing(_cx: &mut TestAppContext) {
        let now = pin_clock(10, 0).timestamp();
        let mut usage = Usage::default();
        usage.take(used(Limit::Week, 31, Some(now + 60)), now);
        assert_eq!(usage.items(true).len(), 1);
        pin_clock(10, 2);
        assert_eq!(usage.items(true), []);
    }

    /// What stops the agent says so in words and in red, beside its ring when it has one.
    #[gpui_kit::test]
    fn a_limit_reached_is_said(_cx: &mut TestAppContext) {
        let now = pin_clock(10, 0).timestamp();
        let reset = now + 4 * 3600 + 20 * 60;
        let mut usage = Usage::default();
        usage.take(used(Limit::Week, 31, None), now);
        usage.take(
            RateLimit {
                status: "rejected".into(),
                ..used(Limit::FiveHours, 100, Some(reset))
            },
            now,
        );
        let said = |usage: &Usage, wide| {
            let items = usage.items(wide).into_iter();
            items
                .map(|i| (i.percent, i.words, i.tone))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            said(&usage, true),
            [
                (
                    Some(100),
                    "Limit reached, resets 14:20".into(),
                    Tone::Danger
                ),
                (Some(31), "31%".into(), Tone::Neutral),
            ]
        );
        assert_eq!(said(&usage, false)[0].1, "Limit reached");
        // A limit without a ring keeps its words beside the others' rings.
        usage.take(report("rejected", Some(reset)), now);
        assert_eq!(
            said(&usage, true),
            [
                (Some(100), "100%".into(), Tone::Neutral),
                (Some(31), "31%".into(), Tone::Neutral),
                (
                    None,
                    "Usage limit reached, resets 14:20".into(),
                    Tone::Danger
                ),
            ]
        );
    }

    /// The agent warns when it sees fit, also at a number whose ring is not red yet.
    #[gpui_kit::test]
    fn a_limit_near_is_said_beside_its_ring(_cx: &mut TestAppContext) {
        let now = pin_clock(10, 0).timestamp();
        let mut usage = Usage::default();
        let near = RateLimit {
            status: "allowed_warning".into(),
            ..used(Limit::Week, 75, Some(now + 4 * 3600 + 20 * 60))
        };
        usage.take(near, now);
        let said = |usage: &Usage, wide| {
            let [item] = &usage.items(wide)[..] else {
                panic!("one item")
            };
            assert_eq!(item.percent, Some(75));
            (item.words.clone(), item.tone)
        };
        let line = "Near limit, 75% used, resets 14:20";
        assert_eq!(said(&usage, true), (line.into(), Tone::Warning));
        assert_eq!(
            said(&usage, false),
            ("Near limit, 75%".into(), Tone::Warning)
        );
        // A report on the other limit that is fine ends the warning, not the ring.
        usage.take(used(Limit::FiveHours, 5, None), now);
        assert_eq!(usage.items(true)[1].words, "75%");
    }

    #[gpui_kit::test]
    fn a_ring_is_red_over_80_percent(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::app::init(&Default::default(), cx);
            assert_eq!(ring_ink(80, cx), aurora::tinta_2(cx));
            assert_eq!(ring_ink(81, cx), aurora::erro(cx));
        });
    }

    #[test]
    fn a_reset_on_another_day_names_it() {
        let at = |d, h, m| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap();
        let now = at(16, 10, 0); // a Wednesday
        let resets = |t: DateTime<Local>| resets(Some(t.timestamp()), now);
        assert_eq!(resets(at(16, 14, 20)), ", resets 14:20");
        assert_eq!(resets(at(17, 9, 0)), ", resets tomorrow, 9:00");
        assert_eq!(resets(at(21, 9, 5)), ", resets Monday, 9:05");
    }

    /// A reset over 30 days away shows the report and schedules no wake; an equal report is
    /// ignored.
    #[gpui_kit::test]
    fn far_reset_schedules_no_wake(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let waits =
            |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.usage.wake.is_some());
        let far = report("allowed_warning", Some(unix_now() + 40 * 24 * 3600));
        workspace.update(cx, |w, cx| w.set_rate_limit(far, cx));
        assert!(!waits(cx));
        assert!(label("bottombar-usage", cx).is_some());
        let soon = report("rejected", Some(unix_now() + 60));
        workspace.update(cx, |w, cx| w.set_rate_limit(soon.clone(), cx));
        assert!(waits(cx));
        // The same report again keeps its wake.
        workspace.update(cx, |w, cx| w.set_rate_limit(soon, cx));
        assert!(waits(cx));
    }

    #[gpui_kit::test]
    fn rejected_usage_hides_at_its_reset(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let set = |r, cx: &mut VisualTestContext| {
            workspace.update(cx, |w, cx| w.set_rate_limit(r, cx));
        };
        let pass = |secs, cx: &mut VisualTestContext| {
            cx.executor().advance_clock(Duration::from_secs(secs));
            cx.run_until_parked();
        };
        set(report("rejected", Some(unix_now() + 60)), cx);
        let text = label("bottombar-usage", cx).expect("drawn");
        assert!(text.contains("Usage limit reached, resets "), "{text}");
        pass(61, cx);
        assert_eq!(label("bottombar-usage", cx), None);

        // A newer report without a reset drops the older wake.
        set(report("rejected", Some(unix_now() + 60)), cx);
        set(report("allowed", None), cx);
        pass(61, cx);
        assert!(label("bottombar-usage", cx).is_some());

        // Two limits, two resets: each ring goes at its own.
        let (five, week) = ("bottombar-usage-five-hours", "bottombar-usage-week");
        set(used(Limit::FiveHours, 52, Some(unix_now() + 60)), cx);
        set(used(Limit::Week, 31, Some(unix_now() + 600)), cx);
        assert!(label(five, cx).is_some() && label(week, cx).is_some());
        pass(61, cx);
        assert!(label(five, cx).is_none() && label(week, cx).is_some());
        pass(600, cx);
        assert_eq!(label(week, cx), None);
    }

    /// Review focus 2: a reset at or before now is stale, and nothing shows.
    #[gpui_kit::test]
    fn stale_usage_is_not_shown(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        workspace.update(cx, |w, cx| {
            w.set_rate_limit(report("rejected", Some(unix_now() - 5)), cx)
        });
        assert_eq!(label("bottombar-usage", cx), None);
    }

    #[gpui_kit::test]
    fn rate_limit_event_reaches_the_workspace(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        let usage = SessionEvent::Usage {
            used: 0,
            size: 0,
            cost_usd: None,
            rate_limit: Some(json!({"status": "allowed"})),
        };
        session.update(cx, |s, cx| s.handle_event(&usage, cx));
        assert_eq!(
            label("bottombar-usage", cx).as_deref(),
            Some("Claude usage limit, Usage ok")
        );
    }
}
