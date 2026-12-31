//! Draft state and editable rows for the automation editor.
use chrono::{DateTime, Local, NaiveTime, TimeZone, Utc};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;

use super::super::Bots;
use super::super::routines::{
    Days, EventKind, EventSpec, OnceSpec, Routine, Schedule, When, parse_filter, parse_time,
};

/// One line of the rehearsal: `Eventos · 3 nos últimos 7 dias · execuções 1182, 1179 e 1175`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::bots) struct Row {
    pub key: String,
    pub value: String,
    pub small: String,
    /// The held actions are drawn in amber with a shield.
    pub held: bool,
    pub failed: bool,
}

#[derive(Default)]
pub(in crate::bots) enum Rehearsal {
    /// "Nenhum ensaio desde a última edição."
    #[default]
    Idle,
    Reading,
    Showing {
        rows: Vec<Row>,
        shown: usize,
        approved: bool,
    },
}

/// The editor's state: the draft and its fields.
pub(in crate::bots) struct AutoEdit {
    /// None while the automation is new.
    pub id: Option<u64>,
    pub draft: Routine,
    pub(super) title: Entity<InputState>,
    pub(super) check: Entity<InputState>,
    pub(super) task: Entity<TextareaState>,
    pub(super) time: Entity<InputState>,
    pub(super) once_time: Entity<InputState>,
    pub(super) once_pr: Entity<InputState>,
    pub(super) filter: Entity<InputState>,
    pub(super) webhook_topic: Entity<InputState>,
    pub(super) adding: bool,
    /// The last trigger of each kind, so switching back restores it.
    pub(super) stash: [Option<When>; 3],
    pub rehearsal: Rehearsal,
    pub(super) _subs: Vec<Subscription>,
}

pub(in crate::bots) fn kind_of(when: &When) -> usize {
    match when {
        When::Every(_) | When::Agenda(_) => 0,
        When::Event(_) | When::Webhook(_) => 1,
        When::Once(_) => 2,
    }
}

/// The default trigger of each of the three kinds.
pub(in crate::bots) fn default_when(kind: usize, now: DateTime<Local>) -> When {
    match kind {
        0 => When::Agenda(Schedule {
            days: Days::Weekdays,
            times: vec![8 * 60 + 30],
        }),
        1 => When::Event(EventSpec {
            kind: EventKind::CiFailed,
            filters: Vec::new(),
        }),
        _ => {
            let today = now
                .date_naive()
                .and_time(NaiveTime::from_hms_opt(18, 0, 0).unwrap_or_default());
            let at = Local
                .from_local_datetime(&today)
                .earliest()
                .map_or(now, |t| {
                    if t > now {
                        t
                    } else {
                        t + chrono::Duration::days(1)
                    }
                });
            When::Once(OnceSpec {
                at: at.timestamp(),
                pr: None,
            })
        }
    }
}

impl AutoEdit {
    pub(in crate::bots) fn new(
        id: Option<u64>,
        mut draft: Routine,
        window: &mut Window,
        cx: &mut Context<Bots>,
    ) -> Self {
        let now = Local::now();
        if matches!(draft.when(), When::Every(_)) {
            // A routine of old becomes a daily schedule when it is opened for editing.
            draft.when = Some(default_when(0, now));
            if let Some(t) = draft
                .due
                .and_then(|d| Utc.timestamp_opt(d, 0).single())
                .map(|t| t.with_timezone(&Local))
            {
                use chrono::Timelike;
                draft.when = Some(When::Agenda(Schedule {
                    days: Days::Every,
                    times: vec![(t.hour() * 60 + t.minute()) as u16],
                }));
            }
        }
        let (times, once, pr) = match draft.when() {
            When::Agenda(s) => (
                s.times
                    .iter()
                    .map(|t| format!("{:02}:{:02}", t / 60, t % 60))
                    .collect::<Vec<_>>()
                    .join(", "),
                String::new(),
                String::new(),
            ),
            When::Once(o) => (
                String::new(),
                Utc.timestamp_opt(o.at, 0)
                    .single()
                    .map(|t| t.with_timezone(&Local).format("%H:%M").to_string())
                    .unwrap_or_default(),
                o.pr.map(|n| n.to_string()).unwrap_or_default(),
            ),
            _ => (String::new(), String::new(), String::new()),
        };
        let line = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Bots>| {
            let state =
                cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.to_owned()));
            state.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            state
        };
        let title = line(&draft.title, "Nome da automação", window, cx);
        let check = line(
            &draft.check,
            "Comando, por exemplo scripts/ci-still-red.sh",
            window,
            cx,
        );
        let time = line(
            &if times.is_empty() {
                "08:30".into()
            } else {
                times
            },
            "08:30",
            window,
            cx,
        );
        let once_time = line(
            &if once.is_empty() {
                "18:00".into()
            } else {
                once
            },
            "18:00",
            window,
            cx,
        );
        let once_pr = line(&pr, "476", window, cx);
        let filter = line("", "branch: main", window, cx);
        let initial_topic = match draft.when() {
            When::Webhook(w) => w.topic,
            _ => String::new(),
        };
        let webhook_topic = line(
            &initial_topic,
            "qualquer evento (ou ex.: deploy)",
            window,
            cx,
        );
        let task = cx.new(|cx| TextareaState::new(window, cx).rows(3));
        task.update(cx, |s, cx| s.set_value(draft.task.clone(), window, cx));
        let mut subs = Vec::new();
        for input in [&title, &check, &time, &once_time, &once_pr, &webhook_topic] {
            subs.push(cx.subscribe(input, |this, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    this.edited(cx);
                }
            }));
        }
        subs.push(cx.subscribe(&task, |this, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                this.edited(cx);
            }
        }));
        subs.push(cx.subscribe_in(
            &filter,
            window,
            |this, state, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    let text = state.read(cx).value().to_string();
                    if let Some(f) = parse_filter(&text) {
                        if let Some(edit) = this.auto.edit.as_mut()
                            && let Some(When::Event(spec)) = edit.draft.when.as_mut()
                            && !spec.filters.contains(&f)
                        {
                            spec.filters.push(f);
                            edit.adding = false;
                        }
                        state.update(cx, |s, cx| s.set_value("", window, cx));
                        this.edited(cx);
                    }
                }
            },
        ));
        let mut stash = [None, None, None];
        let kind = kind_of(&draft.when());
        stash[kind] = Some(draft.when());
        Self {
            id,
            draft,
            title,
            check,
            task,
            time,
            once_time,
            once_pr,
            filter,
            webhook_topic,
            adding: false,
            stash,
            rehearsal: Rehearsal::Idle,
            _subs: subs,
        }
    }

    /// The draft with what is typed in the fields.
    pub fn collect(&self, cx: &App) -> Routine {
        let mut r = self.draft.clone();
        r.title = self.title.read(cx).value().trim().to_owned();
        r.check = self.check.read(cx).value().trim().to_owned();
        r.task = self.task.read(cx).value().trim().to_owned();
        match r.when.as_mut() {
            Some(When::Agenda(s)) => {
                let times: Vec<u16> = self
                    .time
                    .read(cx)
                    .value()
                    .split([',', ';', ' '])
                    .filter_map(parse_time)
                    .collect();
                if !times.is_empty() {
                    s.times = times;
                }
            }
            Some(When::Once(o)) => {
                if let Some(t) = parse_time(&self.once_time.read(cx).value()) {
                    let day = Utc
                        .timestamp_opt(o.at, 0)
                        .single()
                        .map(|d| d.with_timezone(&Local).date_naive())
                        .unwrap_or_else(|| Local::now().date_naive());
                    let time = NaiveTime::from_hms_opt(u32::from(t / 60), u32::from(t % 60), 0)
                        .unwrap_or_default();
                    if let Some(at) = Local.from_local_datetime(&day.and_time(time)).earliest() {
                        o.at = at.timestamp();
                    }
                }
                o.pr = self
                    .once_pr
                    .read(cx)
                    .value()
                    .trim()
                    .trim_start_matches('#')
                    .parse()
                    .ok();
            }
            Some(When::Webhook(w)) => {
                w.topic = self.webhook_topic.read(cx).value().trim().to_owned();
            }
            _ => {}
        }
        r
    }
}
