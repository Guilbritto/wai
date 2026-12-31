//! Routine schedules, filters, presets, and limits.
use std::time::Duration;

use chrono::{DateTime, Datelike, Duration as Span, Local, NaiveTime, TimeZone, Utc, Weekday};
use gpui_kit::assets::IconName as Lucide;
use serde::{Deserialize, Serialize};

use super::super::runs::{Run, RunStatus, hour};

pub(in crate::bots) const POLL: Duration = Duration::from_secs(60);
/// A run that starts this long after it was due counts as resumed.
pub(in crate::bots) const LATE: i64 = 120;
/// Failures in a row that switch an automation off.
pub(in crate::bots) const STRIKES: usize = 3;

/// An automation. The first four fields are what a routine was before: a task repeated on an
/// interval; files written then still load and run the same way.
#[derive(Clone, Serialize, Deserialize)]
pub(in crate::bots) struct Routine {
    pub bot: usize,
    pub task: String,
    #[serde(default)]
    pub interval: Interval,
    pub due: Option<i64>,
    /// A stable identity for the runs; old files get one on load (`assign_ids`).
    #[serde(default)]
    pub id: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// The bold words of the sentence ("revisa e escreve um resumo"); the task's start when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
    /// A shell command run in the project first: a non-zero exit skips the run.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub check: String,
    /// "Nova conversa": the run does not see the conversation so far.
    #[serde(default)]
    pub fresh: bool,
    #[serde(default)]
    pub dest: Dest,
    #[serde(default)]
    pub limits: Limits,
    /// None means what routines were: on when they have a next time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// One of the `presets` the bot has by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// The events already seen (or handled) by an event trigger.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<String>,
    /// The first poll only records what already exists.
    #[serde(default)]
    pub primed: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::bots) enum Interval {
    Hour,
    #[default]
    Day,
    Week,
}
impl Interval {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hour => "A cada hora",
            Self::Day => "Diária",
            Self::Week => "Semanal",
        }
    }
    fn seconds(self) -> i64 {
        match self {
            Self::Hour => 3600,
            Self::Day => 86400,
            Self::Week => 604800,
        }
    }
}

/// The trigger.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::bots) enum When {
    /// What a routine was: every hour, day or week from when it was switched on.
    Every(Interval),
    Agenda(Schedule),
    Event(EventSpec),
    Once(OnceSpec),
    Webhook(WebhookSpec),
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::bots) struct WebhookSpec {
    /// Optional event/topic filter (matches header `X-Wai-Event`, `?event=`, or JSON `"event"`).
    /// Empty means any authenticated POST to `/hooks/<handle>` triggers this automation.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub topic: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::bots) enum Days {
    Every,
    Weekdays,
    /// 0 is Monday.
    Weekly(u8),
}
impl Days {
    pub const ALL: [Days; 9] = [
        Self::Every,
        Self::Weekdays,
        Self::Weekly(0),
        Self::Weekly(1),
        Self::Weekly(2),
        Self::Weekly(3),
        Self::Weekly(4),
        Self::Weekly(5),
        Self::Weekly(6),
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Every => "Todos os dias",
            Self::Weekdays => "Dias úteis",
            Self::Weekly(0) => "Segundas",
            Self::Weekly(1) => "Terças",
            Self::Weekly(2) => "Quartas",
            Self::Weekly(3) => "Quintas",
            Self::Weekly(4) => "Sextas",
            Self::Weekly(5) => "Sábados",
            Self::Weekly(_) => "Domingos",
        }
    }
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|d| *d == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
    fn on(self, day: Weekday) -> bool {
        match self {
            Self::Every => true,
            Self::Weekdays => day.num_days_from_monday() < 5,
            Self::Weekly(d) => day.num_days_from_monday() == u32::from(d),
        }
    }
}

/// Days and times of the day, in minutes since midnight, local time.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::bots) struct Schedule {
    pub days: Days,
    pub times: Vec<u16>,
}

impl Schedule {
    /// The first moment after `after` the schedule names.
    pub fn next_after(&self, after: DateTime<Local>) -> Option<DateTime<Local>> {
        let mut times = self.times.clone();
        times.sort_unstable();
        for offset in 0..8 {
            let date = after.date_naive() + Span::days(offset);
            if !self.days.on(date.weekday()) {
                continue;
            }
            for t in &times {
                let time = NaiveTime::from_hms_opt(u32::from(*t / 60), u32::from(*t % 60), 0)?;
                if let Some(at) = Local.from_local_datetime(&date.and_time(time)).earliest()
                    && at > after
                {
                    return Some(at);
                }
            }
        }
        None
    }

    /// Every moment of `day` the schedule fires at.
    pub fn on_day(&self, day: chrono::NaiveDate) -> Vec<DateTime<Local>> {
        if !self.days.on(day.weekday()) {
            return Vec::new();
        }
        let mut out: Vec<_> = self
            .times
            .iter()
            .filter_map(|t| {
                let time = NaiveTime::from_hms_opt(u32::from(*t / 60), u32::from(*t % 60), 0)?;
                Local.from_local_datetime(&day.and_time(time)).earliest()
            })
            .collect();
        out.sort();
        out
    }
}

/// `8h30`, `9h`.
pub(in crate::bots) fn minutes_label(t: u16) -> String {
    match t % 60 {
        0 => format!("{}h", t / 60),
        m => format!("{}h{m:02}", t / 60),
    }
}

/// `08:30` → minutes since midnight.
pub(in crate::bots) fn parse_time(text: &str) -> Option<u16> {
    let (h, m) = text.trim().split_once([':', 'h'])?;
    let (h, m) = (
        h.trim().parse::<u16>().ok()?,
        m.trim().parse::<u16>().unwrap_or(0),
    );
    (h < 24 && m < 60).then_some(h * 60 + m)
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::bots) enum EventKind {
    CiFailed,
    PrOpened,
}
impl EventKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::CiFailed => "Falha na CI",
            Self::PrOpened => "PR aberto",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::CiFailed => Self::PrOpened,
            Self::PrOpened => Self::CiFailed,
        }
    }
    /// When it is next expected, for the "próxima:" line.
    pub fn next_text(self) -> &'static str {
        match self {
            Self::CiFailed => "na próxima falha",
            Self::PrOpened => "no próximo PR",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::bots) enum FilterKey {
    Repo,
    Branch,
    Except,
}
impl FilterKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Repo => "repositório",
            Self::Branch => "branch",
            Self::Except => "exceto",
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::bots) struct Filter {
    pub key: FilterKey,
    pub value: String,
}

/// `branch: main` → a filter. The key may be written in either language.
pub(in crate::bots) fn parse_filter(text: &str) -> Option<Filter> {
    let (key, value) = text.split_once(':')?;
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let key = match key.trim().to_lowercase().as_str() {
        "repositório" | "repositorio" | "repo" => FilterKey::Repo,
        "branch" | "ramo" => FilterKey::Branch,
        "exceto" | "except" => FilterKey::Except,
        _ => return None,
    };
    Some(Filter {
        key,
        value: value.to_owned(),
    })
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::bots) struct EventSpec {
    pub kind: EventKind,
    pub filters: Vec<Filter>,
}

/// "Uma vez": at a time, or when the checks of a PR pass before it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::bots) struct OnceSpec {
    /// Seconds since the epoch: the time, or the deadline when `pr` is set.
    pub at: i64,
    pub pr: Option<u32>,
}

/// Where the result goes.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::bots) enum Dest {
    #[default]
    Item,
    Inbox,
    PrComment,
    Chat,
}
impl Dest {
    pub const ALL: [Dest; 4] = [Self::Item, Self::Inbox, Self::PrComment, Self::Chat];
    pub fn label(self) -> &'static str {
        match self {
            Self::Item => "Item",
            Self::Inbox => "Caixa de entrada",
            Self::PrComment => "Comentário no PR",
            Self::Chat => "Só a conversa",
        }
    }
    /// The words of the sentence: "no **quadro de itens**".
    pub fn sentence(self) -> (&'static str, &'static str) {
        match self {
            Self::Item => ("no ", "quadro de itens"),
            Self::Inbox => ("na ", "caixa de entrada"),
            Self::PrComment => ("como ", "comentário no PR"),
            Self::Chat => ("só na ", "conversa"),
        }
    }
    /// What the agent is told about the destination.
    pub(in crate::bots) fn directive(self) -> Option<&'static str> {
        match self {
            Self::Item => Some(
                "Destino do resultado: um item de trabalho. Termine com a causa e a proposta, de forma que caiba num item.",
            ),
            Self::Inbox => Some(
                "Destino do resultado: a caixa de entrada do usuário. Termine com um resumo curto do que ele precisa decidir.",
            ),
            Self::PrComment => Some(
                "Destino do resultado: um comentário no PR relacionado. Prepare o texto e peça aprovação antes de publicar.",
            ),
            Self::Chat => None,
        }
    }
}

/// The caps of one automation. None means no cap.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(in crate::bots) struct Limits {
    pub cost: Option<f64>,
    pub minutes: Option<u32>,
    pub per_day: Option<u32>,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            cost: Some(2.),
            minutes: Some(20),
            per_day: Some(3),
        }
    }
}
impl Limits {
    pub const COSTS: [Option<f64>; 6] = [Some(0.5), Some(1.), Some(2.), Some(5.), Some(10.), None];
    pub const MINUTES: [Option<u32>; 6] = [Some(5), Some(10), Some(20), Some(30), Some(60), None];
    pub const PER_DAY: [Option<u32>; 5] = [Some(1), Some(3), Some(5), Some(10), None];

    /// The value after `now` in `options`, wrapping around.
    pub fn step<T: Copy + PartialEq>(options: &[Option<T>], now: Option<T>) -> Option<T> {
        let at = options
            .iter()
            .position(|o| *o == now)
            .unwrap_or(options.len() - 1);
        options[(at + 1) % options.len()]
    }
    pub fn cost_label(&self) -> String {
        match self.cost {
            Some(c) if c.fract() == 0. => format!("US$ {c:.0} por execução"),
            Some(c) => format!("US$ {c:.2} por execução").replace('.', ","),
            None => "Sem limite de custo".into(),
        }
    }
    pub fn minutes_label(&self) -> String {
        self.minutes
            .map_or("Sem limite de tempo".into(), |m| format!("{m} min"))
    }
    pub fn day_label(&self) -> String {
        self.per_day
            .map_or("Sem limite diário".into(), |n| format!("{n} por dia"))
    }
    /// Whether a run may still start after `started_today` runs today.
    pub fn allows(&self, started_today: usize) -> bool {
        self.per_day.is_none_or(|n| started_today < n as usize)
    }
    pub fn over_cost(&self, spent: f64) -> bool {
        self.cost.is_some_and(|c| spent >= c)
    }
}

/// A piece of the sentence of an automation.
pub(in crate::bots) enum Seg {
    Plain(String),
    Bold(String),
    Arrow,
}

/// An automation every bot may have; it exists in the store once someone switches it on.
pub(in crate::bots) struct Preset {
    pub key: &'static str,
    pub title: &'static str,
    pub icon: Lucide,
    pub when: When,
    pub task: &'static str,
    pub sentence: Vec<Seg>,
}

pub(in crate::bots) fn presets() -> Vec<Preset> {
    use Seg::*;
    vec![
        Preset {
            key: "look",
            title: "Explorar projetos",
            icon: Lucide::Telescope,
            when: When::Agenda(Schedule {
                days: Days::Weekdays,
                times: vec![8 * 60, 12 * 60, 16 * 60, 20 * 60],
            }),
            task: "Explore os projetos desta pasta e proponha até 5 sugestões úteis de próximos passos: testes ausentes, dívida técnica, dependências. Não edite nada.",
            sentence: vec![
                Bold("A cada 4 horas".into()),
                Plain(" em dias úteis · 8h, 12h, 16h e 20h".into()),
                Arrow,
                Plain("até ".into()),
                Bold("5 sugestões".into()),
                Plain(" em Hoje".into()),
            ],
        },
        Preset {
            key: "tidy",
            title: "Organizar memória",
            icon: Lucide::Brain,
            when: When::Agenda(Schedule {
                days: Days::Every,
                times: vec![3 * 60],
            }),
            task: "Revise sua memória: una duplicatas, remova o que ficou obsoleto e resuma o que mudou. Liste cada mudança para que o usuário possa desfazê-la. Não edite arquivos do projeto.",
            sentence: vec![
                Bold("Toda noite".into()),
                Plain(", depois das 3h".into()),
                Arrow,
                Plain("um resumo com ".into()),
                Bold("Desfazer".into()),
            ],
        },
    ]
}

/// A routine that has no identity yet gets one, the lowest free.
pub(in crate::bots) fn assign_ids(routines: &mut [Routine]) {
    let mut next = routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    let mut taken = std::collections::HashSet::new();
    for r in routines.iter_mut() {
        if r.id == 0 || !taken.insert(r.id) {
            r.id = next;
            taken.insert(next);
            next += 1;
        }
    }
}

impl Routine {
    pub fn blank(bot: usize, id: u64) -> Self {
        Self {
            bot,
            task: String::new(),
            interval: Interval::Day,
            due: None,
            id,
            title: String::new(),
            summary: String::new(),
            when: Some(When::Event(EventSpec {
                kind: EventKind::CiFailed,
                filters: Vec::new(),
            })),
            check: String::new(),
            fresh: false,
            dest: Dest::Item,
            limits: Limits::default(),
            enabled: Some(false),
            builtin: None,
            seen: Vec::new(),
            primed: false,
        }
    }

    pub fn on(&self) -> bool {
        self.enabled.unwrap_or(self.due.is_some())
    }

    pub fn when(&self) -> When {
        self.when.clone().unwrap_or(When::Every(self.interval))
    }

    /// The name on the card: the title, or the task's first words for a routine of old.
    pub fn name(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.trim().to_owned();
        }
        clip(self.task.lines().next().unwrap_or_default(), 48)
    }

    /// The bold words of the middle part of the sentence.
    pub fn does(&self) -> String {
        if !self.summary.trim().is_empty() {
            return self.summary.trim().to_owned();
        }
        let first = self
            .task
            .split(['.', '\n'])
            .next()
            .unwrap_or_default()
            .trim();
        let mut chars = first.chars();
        let lowered = chars
            .next()
            .map(|c| c.to_lowercase().collect::<String>() + chars.as_str())
            .unwrap_or_default();
        clip(&lowered, 56)
    }

    /// Switches it on or off, arming the next time of a timed trigger.
    pub fn set_on(&mut self, on: bool, now: DateTime<Local>) {
        self.enabled = Some(on);
        self.primed = false;
        self.due = None;
        if on {
            self.arm(now);
        }
    }

    /// Computes the next time of a timed trigger after `now`.
    pub fn arm(&mut self, now: DateTime<Local>) {
        if !self.on() {
            self.due = None;
            return;
        }
        self.due = match self.when() {
            When::Every(i) => Some(now.timestamp() + i.seconds()),
            When::Agenda(s) => s.next_after(now).map(|t| t.timestamp()),
            When::Once(o) => Some(o.at),
            When::Event(_) | When::Webhook(_) => None,
        };
    }

    /// The `kind` chip: agenda, evento, webhook or uma vez.
    pub fn kind(&self) -> &'static str {
        match self.when() {
            When::Every(_) | When::Agenda(_) => "agenda",
            When::Event(_) => "evento",
            When::Webhook(_) => "webhook",
            When::Once(_) => "uma vez",
        }
    }

    pub fn icon(&self) -> Lucide {
        if let Some(p) = presets()
            .into_iter()
            .find(|p| Some(p.key) == self.builtin.as_deref())
        {
            return p.icon;
        }
        match self.when() {
            When::Event(e) if e.kind == EventKind::PrOpened => Lucide::GitPullRequest,
            When::Event(_) => Lucide::TriangleAlert,
            When::Webhook(_) => Lucide::Webhook,
            When::Once(_) => Lucide::Hourglass,
            _ => Lucide::CalendarClock,
        }
    }

    /// The "Quando" part of the sentence.
    pub fn when_segs(&self, now: DateTime<Local>) -> Vec<Seg> {
        use Seg::*;
        match self.when() {
            When::Every(i) => vec![Bold(i.label().to_owned())],
            When::Agenda(s) => {
                let times = list(s.times.iter().map(|t| minutes_label(*t)).collect());
                vec![Bold(format!("{} às {times}", s.days.label()))]
            }
            When::Event(e) => {
                let branch = e.filters.iter().find(|f| f.key == FilterKey::Branch);
                let repos: Vec<_> = e
                    .filters
                    .iter()
                    .filter(|f| f.key == FilterKey::Repo)
                    .map(|f| f.value.clone())
                    .collect();
                let mut what = match e.kind {
                    EventKind::CiFailed => "a CI falha".to_owned(),
                    EventKind::PrOpened => "um PR é aberto".to_owned(),
                };
                if let Some(b) = branch {
                    what += &format!(" na {}", b.value);
                }
                let mut out = vec![Plain("Quando ".into()), Bold(what)];
                if !repos.is_empty() {
                    out.push(Plain(format!(" no {}", repos.join(" ou no "))));
                }
                let except: Vec<_> = e
                    .filters
                    .iter()
                    .filter(|f| f.key == FilterKey::Except)
                    .map(|f| f.value.clone())
                    .collect();
                if !except.is_empty() {
                    out.push(Plain(format!(", exceto {}", list(except))));
                }
                out
            }
            When::Once(o) => {
                let at = Utc
                    .timestamp_opt(o.at, 0)
                    .single()
                    .map(|t| t.with_timezone(&Local));
                let until = at.map_or(String::new(), hour);
                match o.pr {
                    Some(n) => vec![
                        Plain("Quando ".into()),
                        Bold(format!("as verificações do #{n} passarem")),
                        Plain(format!(", até {until}")),
                    ],
                    None => {
                        let day = at.map_or("hoje", |t| {
                            if t.date_naive() == now.date_naive() {
                                "hoje"
                            } else {
                                "amanhã"
                            }
                        });
                        vec![Plain("Uma vez, ".into()), Bold(format!("{day} às {until}"))]
                    }
                }
            }
            When::Webhook(w) => {
                let mut out = vec![Plain("Quando ".into()), Bold("chega um webhook".into())];
                let topic = w.topic.trim();
                if !topic.is_empty() {
                    out.push(Plain(format!(" ({topic})")));
                }
                out
            }
        }
    }

    /// The whole sentence: when, what the bot does, where it goes.
    pub fn sentence(&self, bot: &str, now: DateTime<Local>) -> Vec<Seg> {
        if let Some(p) = presets()
            .into_iter()
            .find(|p| Some(p.key) == self.builtin.as_deref())
        {
            return p.sentence;
        }
        let mut out = self.when_segs(now);
        out.push(Seg::Arrow);
        out.push(Seg::Plain(format!("{bot} ")));
        out.push(Seg::Bold(self.does()));
        out.push(Seg::Arrow);
        let (lead, bold) = self.dest.sentence();
        out.push(Seg::Plain(lead.into()));
        out.push(Seg::Bold(bold.into()));
        out
    }

    /// The "próxima:" text.
    pub fn next_text(&self, now: DateTime<Local>) -> String {
        if !self.on() {
            return "desligada".into();
        }
        match self.when() {
            When::Event(e) => e.kind.next_text().into(),
            When::Webhook(_) => "no próximo webhook".into(),
            When::Once(o) => match Utc.timestamp_opt(o.at, 0).single() {
                Some(t) => format!("até {}", hour(t.with_timezone(&Local))),
                None => String::new(),
            },
            _ => self
                .due
                .and_then(|d| Utc.timestamp_opt(d, 0).single())
                .map(|t| day_word(t.with_timezone(&Local), now))
                .unwrap_or_default(),
        }
    }
}

/// `hoje, 16h`, `amanhã, 8h30`, `segunda, 9h`.
pub(in crate::bots) fn day_word(t: DateTime<Local>, now: DateTime<Local>) -> String {
    let days = (t.date_naive() - now.date_naive()).num_days();
    let word = match days {
        0 => "hoje".to_owned(),
        1 => "amanhã".to_owned(),
        _ => [
            "segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo",
        ][t.weekday().num_days_from_monday() as usize]
            .to_owned(),
    };
    format!("{word}, {}", hour(t))
}

/// `8h, 12h e 16h`.
pub(in crate::bots) fn list(mut items: Vec<String>) -> String {
    match items.pop() {
        None => String::new(),
        Some(last) if items.is_empty() => last,
        Some(last) => format!("{} e {last}", items.join(", ")),
    }
}

pub(in crate::bots) fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// Runs of `routine` that started since local midnight and spent something (skipped ones did not).
pub(in crate::bots) fn started_today(runs: &[Run], routine: u64, now: DateTime<Local>) -> usize {
    let midnight = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|t| Local.from_local_datetime(&t).earliest())
        .map_or(0, |t| t.timestamp_millis());
    runs.iter()
        .filter(|r| r.routine == routine && r.started >= midnight && r.status != RunStatus::Skipped)
        .count()
}

/// Consecutive failures at the head of the history (skipped and budget/time-capped runs do not count).
pub(in crate::bots) fn failure_streak(runs: &[Run], routine: u64) -> usize {
    runs.iter()
        .filter(|r| r.routine == routine && r.status != RunStatus::Skipped && r.limit.is_none())
        .take_while(|r| r.status == RunStatus::Failed)
        .count()
}
