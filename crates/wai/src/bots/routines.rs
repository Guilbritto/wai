//! Automations (the old routines): a trigger, an optional pre-check, what the bot does, where the
//! result goes and the limits. Schedules and `gh` polling run only while wai is open.
mod github_events;
mod runner;
mod scheduler;
mod webhook_dispatch;

pub(super) use github_events::{Event, fetch, gh, passes, repos, run_check};
#[cfg(test)]
use runner::{apply_tidy_memory, parse_tidy_memory};
pub(super) use scheduler::{
    Days, Dest, EventKind, EventSpec, Filter, FilterKey, Limits, OnceSpec, Preset, Routine,
    STRIKES, Schedule, Seg, WebhookSpec, When, assign_ids, day_word, failure_streak, list,
    parse_filter, parse_time, presets,
};
#[cfg(test)]
use scheduler::{Interval, minutes_label, started_today};
#[cfg(test)]
use webhook_dispatch::{push_webhook_delivery, webhook_matches};

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use chrono::{DateTime, Local, TimeZone};

    use super::super::model::Profile;
    use super::super::runs::{Run, RunStatus};
    use super::*;
    use std::prelude::v1::test;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
    }

    fn schedule(days: Days, times: &[u16]) -> Schedule {
        Schedule {
            days,
            times: times.to_vec(),
        }
    }

    #[test]
    fn weekdays_skip_the_weekend() {
        // Friday 2026-12-18 at 9h: the next 8h30 on weekdays is Monday.
        let s = schedule(Days::Weekdays, &[8 * 60 + 30]);
        let next = s.next_after(at(2026, 12, 18, 9, 0)).unwrap();
        assert_eq!(next, at(2026, 12, 21, 8, 30));
        // Earlier the same Friday it is still today.
        let next = s.next_after(at(2026, 12, 18, 7, 0)).unwrap();
        assert_eq!(next, at(2026, 12, 18, 8, 30));
    }

    #[test]
    fn several_times_a_day_pick_the_next_one() {
        let s = schedule(Days::Every, &[12 * 60, 8 * 60, 16 * 60]);
        assert_eq!(
            s.next_after(at(2026, 12, 15, 9, 0)).unwrap(),
            at(2026, 12, 15, 12, 0)
        );
        assert_eq!(
            s.next_after(at(2026, 12, 15, 16, 0)).unwrap(),
            at(2026, 12, 16, 8, 0)
        );
    }

    #[test]
    fn a_weekly_schedule_waits_for_its_day() {
        let s = schedule(Days::Weekly(0), &[9 * 60]);
        // Tuesday 2026-12-15 → Monday 12-21.
        assert_eq!(
            s.next_after(at(2026, 12, 15, 9, 0)).unwrap(),
            at(2026, 12, 21, 9, 0)
        );
    }

    #[test]
    fn times_parse_in_both_spellings() {
        assert_eq!(parse_time("08:30"), Some(510));
        assert_eq!(parse_time("9h"), Some(540));
        assert_eq!(parse_time("9h15"), Some(555));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("nope"), None);
        assert_eq!(minutes_label(510), "8h30");
        assert_eq!(minutes_label(720), "12h");
    }

    fn event(branch: &str, author: &str, title: &str, draft: bool) -> Event {
        Event {
            id: "1".into(),
            branch: branch.into(),
            author: author.into(),
            title: title.into(),
            draft,
            at: 0,
            line: String::new(),
            data: serde_json::Value::Null,
        }
    }

    #[test]
    fn filters_narrow_by_branch_and_exclude_by_text() {
        let filters = vec![
            parse_filter("branch: main").unwrap(),
            parse_filter("exceto: dependabot").unwrap(),
        ];
        assert!(passes(&filters, &event("main", "ana", "Fix flake", false)));
        assert!(!passes(&filters, &event("dev", "ana", "Fix flake", false)));
        assert!(!passes(
            &filters,
            &event("main", "app/dependabot", "Bump", false)
        ));
    }

    #[test]
    fn excluding_drafts_is_a_keyword() {
        let filters = vec![parse_filter("exceto: rascunhos").unwrap()];
        assert!(!passes(&filters, &event("a", "b", "c", true)));
        assert!(passes(&filters, &event("a", "b", "c", false)));
    }

    #[test]
    fn filters_parse_either_language_and_reject_junk() {
        assert!(matches!(
            parse_filter("repositório: wai"),
            Some(Filter {
                key: FilterKey::Repo,
                ..
            })
        ));
        assert!(parse_filter("branch:").is_none());
        assert!(parse_filter("cor: azul").is_none());
        assert!(parse_filter("sem dois pontos").is_none());
    }

    #[test]
    fn the_daily_limit_counts_runs_that_spent_something() {
        let now = at(2026, 12, 15, 12, 0);
        let run = |status, h| Run {
            routine: 7,
            started: at(2026, 12, 15, h, 0).timestamp_millis(),
            status,
            ..Run::default()
        };
        let runs = vec![
            run(RunStatus::Done, 9),
            run(RunStatus::Skipped, 8),
            run(RunStatus::Failed, 3),
            Run {
                routine: 7,
                started: at(2026, 12, 14, 20, 0).timestamp_millis(),
                status: RunStatus::Done,
                ..Run::default()
            },
        ];
        assert_eq!(started_today(&runs, 7, now), 2);
        let limits = Limits {
            per_day: Some(2),
            ..Limits::default()
        };
        assert!(!limits.allows(2));
        assert!(limits.allows(1));
        assert!(
            Limits {
                per_day: None,
                ..limits
            }
            .allows(99)
        );
    }

    #[test]
    fn the_cost_limit_trips_at_the_cap() {
        let limits = Limits::default();
        assert!(!limits.over_cost(1.99));
        assert!(limits.over_cost(2.));
        assert!(
            !Limits {
                cost: None,
                ..limits
            }
            .over_cost(100.)
        );
        assert_eq!(limits.cost_label(), "US$ 2 por execução");
        assert_eq!(limits.minutes_label(), "20 min");
        assert_eq!(limits.day_label(), "3 por dia");
    }

    #[test]
    fn limits_step_through_their_options_and_wrap() {
        assert_eq!(Limits::step(&Limits::PER_DAY, Some(3)), Some(5));
        assert_eq!(Limits::step(&Limits::PER_DAY, Some(10)), None);
        assert_eq!(Limits::step(&Limits::PER_DAY, None), Some(1));
        assert_eq!(Limits::step(&Limits::COSTS, Some(2.)), Some(5.));
    }

    #[test]
    fn three_failures_in_a_row_are_a_streak_but_skips_do_not_break_it() {
        let run = |status| Run {
            routine: 1,
            status,
            ..Run::default()
        };
        let runs = vec![
            run(RunStatus::Failed),
            run(RunStatus::Skipped),
            Run {
                routine: 1,
                status: RunStatus::Failed,
                limit: Some("orçamento atingido".into()),
                ..Run::default()
            },
            run(RunStatus::Failed),
            run(RunStatus::Failed),
            run(RunStatus::Done),
        ];
        assert_eq!(failure_streak(&runs, 1), 3);
        assert_eq!(failure_streak(&runs, 2), 0);
    }

    #[test]
    fn old_routines_load_and_run_as_before() {
        let old = r#"{"bot":0,"task":"Revise a CI","interval":"Day","due":1800000000}"#;
        let r: Routine = serde_json::from_str(old).unwrap();
        assert!(r.on());
        assert_eq!(r.kind(), "agenda");
        assert!(matches!(r.when(), When::Every(Interval::Day)));
        assert_eq!(r.name(), "Revise a CI");
        let off: Routine =
            serde_json::from_str(r#"{"bot":0,"task":"x","interval":"Week","due":null}"#).unwrap();
        assert!(!off.on());
        let mut rs = vec![r, off];
        assign_ids(&mut rs);
        assert_eq!((rs[0].id, rs[1].id), (1, 2));
    }

    #[test]
    fn switching_on_arms_the_next_time_and_off_clears_it() {
        let mut r = Routine::blank(0, 1);
        r.when = Some(When::Agenda(schedule(Days::Every, &[9 * 60])));
        let now = at(2026, 12, 15, 10, 0);
        r.set_on(true, now);
        assert_eq!(r.due, Some(at(2026, 12, 16, 9, 0).timestamp()));
        r.set_on(false, now);
        assert_eq!(r.due, None);
        assert!(!r.on());
    }

    #[test]
    fn the_sentence_reads_like_the_prototypes() {
        let mut r = Routine::blank(0, 1);
        r.task = "Encontre o job que falhou. Abra um item.".into();
        r.summary = "descobre a causa e abre um item".into();
        r.when = Some(When::Event(EventSpec {
            kind: EventKind::CiFailed,
            filters: vec![
                parse_filter("branch: main").unwrap(),
                parse_filter("exceto: dependabot").unwrap(),
            ],
        }));
        let flat: String = r
            .sentence("Atlas", at(2026, 12, 15, 12, 0))
            .iter()
            .map(|s| match s {
                Seg::Plain(t) | Seg::Bold(t) => t.clone(),
                Seg::Arrow => " → ".into(),
            })
            .collect();
        assert_eq!(
            flat,
            "Quando a CI falha na main, exceto dependabot → Atlas descobre a causa e abre um item → no quadro de itens"
        );
        assert_eq!(
            list(vec!["8h".into(), "12h".into(), "16h".into()]),
            "8h, 12h e 16h"
        );
    }

    #[test]
    fn tidy_memory_parses_block_deduplicates_and_preserves_rules() {
        let profile = Profile {
            name: "Atlas".into(),
            rules: vec!["Nunca dar merge na main".into()],
            memory: "Nota A\nNota obsoleta\nNota B".into(),
            ..Profile::default()
        };
        let reply = "Uni duplicatas e removi a nota antiga.\n\n<memory>\nNota A\nNota B\nNota B\nNova nota C\n</memory>";
        let (revised, changes) = apply_tidy_memory(&profile, reply).expect("tidy block parsed");
        assert_eq!(revised.rules, profile.rules);
        assert_eq!(revised.memory, "Nota A\nNota B\nNova nota C");
        assert_eq!(changes, 2);

        let unchanged = "<memory>\nNota A\nNota obsoleta\nNota B\n</memory>";
        let (_, zero) = apply_tidy_memory(&profile, unchanged).unwrap();
        assert_eq!(zero, 0);

        let fenced = "Resumo\n```memory\nSomente X\n```";
        assert_eq!(parse_tidy_memory(fenced).as_deref(), Some("Somente X"));
        assert_eq!(parse_tidy_memory("Sem bloco de memória"), None);
    }

    #[test]
    fn webhook_topic_matching_allows_wildcard_and_case_insensitive_filter() {
        assert!(webhook_matches("", None));
        assert!(webhook_matches("  ", Some("deploy")));
        assert!(webhook_matches("deploy", Some("Deploy")));
        assert!(webhook_matches(" deploy ", Some(" deploy ")));
        assert!(!webhook_matches("deploy", None));
        assert!(!webhook_matches("deploy", Some("build")));
    }

    #[test]
    fn webhook_delivery_log_partitions_untrusted_errors_and_sanitizes_fields() {
        let mut log = VecDeque::new();
        let entry = |handle: &str, topic: Option<&str>, status: u16, detail: &str, test: bool| {
            super::super::webhook::WebhookDelivery {
                time: 0,
                handle: handle.to_owned(),
                topic: topic.map(str::to_owned),
                status,
                detail: detail.to_owned(),
                latency_ms: 1,
                test,
            }
        };
        push_webhook_delivery(
            &mut log,
            entry("atlas", Some("deploy\r\nprod"), 202, "ok\tnow", false),
        );
        for i in 0..30 {
            push_webhook_delivery(
                &mut log,
                entry(
                    &format!("bad-{i}"),
                    Some(&"x".repeat(200)),
                    404,
                    "missing",
                    false,
                ),
            );
        }
        assert!(log.iter().any(|d| d.handle == "atlas" && d.status == 202));
        assert_eq!(
            log.iter().filter(|d| d.status == 404).count(),
            4,
            "untrusted errors must stay capped at 4"
        );
        let atlas = log.iter().find(|d| d.handle == "atlas").unwrap();
        assert_eq!(atlas.topic.as_deref(), Some("deployprod"));
        assert_eq!(atlas.detail, "oknow");
        let capped = log.iter().find(|d| d.status == 404).unwrap();
        assert!(capped.topic.as_deref().unwrap().ends_with('…'));

        for i in 0..16 {
            push_webhook_delivery(
                &mut log,
                entry("atlas", Some("ci"), 200, &format!("run {i}"), false),
            );
        }
        assert_eq!(log.iter().filter(|d| d.handle == "atlas").count(), 12);

        for b in 0..10 {
            for r in 0..8 {
                push_webhook_delivery(
                    &mut log,
                    entry(&format!("bot-{b}"), Some("ok"), 200, &format!("{r}"), false),
                );
            }
        }
        assert_eq!(log.len(), 60);
    }
}
