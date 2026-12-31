//! Project-scoped profiles, conversations and receipts. The full tool transcript
//! and decisions stay in the native chat. No provider IDs or tool payloads here.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs, io};

use chrono::{Datelike as _, Local, TimeZone as _};

use serde::{Deserialize, Serialize};

pub(super) const STORE_VERSION: u8 = 2;
const USAGE_DAYS_KEPT: usize = 90;
static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Durable reference to the ACP session that ran a bot step or receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SessionRef {
    pub agent: String,
    pub id: String,
    pub cwd: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<PathBuf>,
}

/// Daily usage ledger entry, independent of the 100-receipt ring buffer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct UsageDay {
    /// Local calendar day (`NaiveDate::num_days_from_ce`).
    pub day: i32,
    pub runs: usize,
    pub cost_usd: f64,
}

pub(super) fn local_day(ms: i64) -> Option<i32> {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.date_naive().num_days_from_ce())
}

pub(super) fn today_day() -> i32 {
    Local::now().date_naive().num_days_from_ce()
}

fn sync_parent_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent()
        && let Ok(dir) = fs::File::open(dir)
    {
        let _ = dir.sync_all();
    }
}

fn write_backup(path: &Path, from_version: u8, bytes: &[u8]) -> io::Result<()> {
    let bak = path.with_extension(format!("json.v{from_version}.bak"));
    if bak.exists() {
        // Never overwrite an earlier migration backup.
        return Ok(());
    }
    let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = bak.with_extension(format!("{}-{seq}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = options.open(&tmp).and_then(|file| {
        use std::io::Write as _;
        let mut buf = io::BufWriter::new(file);
        buf.write_all(bytes)?;
        buf.flush()?;
        buf.get_ref().sync_all()?;
        drop(buf);
        match fs::hard_link(&tmp, &bak) {
            Ok(()) => {
                let _ = fs::remove_file(&tmp);
                sync_parent_dir(&bak);
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&tmp);
                Ok(())
            }
            Err(e) => Err(e),
        }
    });
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct Look {
    pub satin: bool,
    pub shape: u8,
    pub color: u8,
    pub eyes: u8,
    pub finish: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refraction: Option<u8>,
    pub trim: u8,
}

/// What a bot may do without asking (`O que pode fazer sem pedir` in WAI-V4.html `#criar` and
/// `#ajustes`).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) enum Autonomy {
    /// "Pede tudo": every edit, command or comment waits for approval.
    AskAll,
    /// "Pede antes de sair do Mac" (recommended): works freely in its worktrees; a push, a PR or a
    /// comment waits for approval.
    #[default]
    AskBeforeLeaving,
    /// "Autônomo nas worktrees": also opens branches and draft PRs; merging still asks.
    Worktrees,
}

impl Autonomy {
    /// The name in the bot's header and settings.
    pub(super) fn label(self) -> &'static str {
        match self {
            Autonomy::AskAll => "Pede tudo",
            Autonomy::AskBeforeLeaving => "Pede antes de sair do Mac",
            Autonomy::Worktrees => "Autônomo nas worktrees",
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Profile {
    pub name: String,
    pub role: String,
    /// The bot's SOUL.md; its first line is the identity shown under the name.
    pub instructions: String,
    pub memory: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    pub look: Look,
    pub handle: String,
    pub agent: Option<String>,
    pub review: bool,
    #[serde(default)]
    pub autonomy: Autonomy,
    /// Weekly budget in whole US dollars (`US$ 15/semana`); none means no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_cents: Option<u32>,
    #[serde(default)]
    pub access: super::tools::Access,
    /// The agent's model (`Opus 5.5`) and reasoning effort (`alto`), when chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Folders the bot works in (`Projetos`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<PathBuf>,
    /// The template (`#modelos`) the bot was hired from, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

impl Profile {
    pub(super) fn prompt(&self, task: &str) -> String {
        let mut text = format!(
            "Você é {}. {}\n\n{}",
            self.name, self.role, self.instructions
        );
        for skill in self.access.skills.iter().filter(|s| s.enabled) {
            text.push_str(&format!(
                "\n\nHabilidade {}:\n{}",
                skill.name, skill.instructions
            ));
        }
        text.push_str("\n\n");
        text.push_str(self.autonomy.directive());
        if !self.rules.is_empty() {
            text.push_str("\n\nRegras definidas pelo usuário:\n");
            text.push_str(&self.rules.join("\n"));
        }
        if !self.memory.is_empty() {
            text.push_str(&format!(
                "\n\nMemória definida pelo usuário:\n{}",
                self.memory
            ));
        }
        format!("{text}\n\nTarefa:\n{task}")
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Revision {
    pub number: u64,
    pub profile: Profile,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Case {
    pub id: u64,
    pub name: String,
    pub task: String,
    pub required: Vec<String>,
    pub forbidden: Vec<String>,
    pub max_tools: Option<usize>,
}

impl Case {
    pub(super) fn check(&self, reply: &str, tools: usize) -> Vec<String> {
        let mut failures = Vec::new();
        let text = reply.trim().to_lowercase();
        if text.is_empty() {
            failures.push("Sem resposta final".into());
        }
        for term in &self.required {
            if !text.contains(&term.to_lowercase()) {
                failures.push(format!("Faltou “{term}”"));
            }
        }
        for term in &self.forbidden {
            if text.contains(&term.to_lowercase()) {
                failures.push(format!("Encontrado “{term}”"));
            }
        }
        if let Some(limit) = self.max_tools
            && tools > limit
        {
            failures.push(format!("{tools} chamadas excederam o limite de {limit}"));
        }
        failures
    }

    pub(super) fn rules(&self) -> String {
        let mut parts = vec!["Resposta não vazia".to_string()];
        if !self.required.is_empty() {
            parts.push(format!("Incluir {}", self.required.join(", ")));
        }
        if !self.forbidden.is_empty() {
            parts.push(format!("Excluir {}", self.forbidden.join(", ")));
        }
        if let Some(n) = self.max_tools {
            parts.push(format!("Até {n} chamadas"));
        }
        parts.join("  ·  ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Outcome {
    Completed,
    Passed,
    Failed,
    Cancelled,
    Interrupted,
    Modified,
}

impl Outcome {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Completed => "Concluído",
            Self::Passed => "Passou",
            Self::Failed => "Falhou",
            Self::Cancelled => "Cancelado",
            Self::Interrupted => "Interrompido",
            Self::Modified => "Entrada alterada · sem nota",
        }
    }

    pub(super) fn scored(self) -> bool {
        matches!(self, Self::Passed | Self::Failed)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Receipt {
    #[serde(default)]
    pub turns: Option<u32>,
    pub revision: u64,
    pub case: Option<u64>,
    pub label: String,
    pub agent: String,
    pub model: Option<String>,
    pub folder: PathBuf,
    pub finished: i64,
    pub seconds: u64,
    pub tools: usize,
    pub edits: usize,
    pub cost: Option<f64>,
    pub outcome: Outcome,
    pub failures: Vec<String>,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<HandoffArtifact>,
}

/// Structured summary passed between bots in a chain and stored on work item deliveries.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct HandoffArtifact {
    pub objective: String,
    pub from_handle: String,
    pub from_name: String,
    pub outcome: Option<Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<PathBuf>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    pub additions: usize,
    pub deletions: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub risks: Vec<String>,
    pub summary: String,
}

/// Remainder of a multi-bot chain preserved when an intermediate step is steered or fails.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct PausedChain {
    pub id: u64,
    pub target: Target,
    pub from: usize,
    pub next: std::collections::VecDeque<usize>,
    pub task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<HandoffArtifact>,
    pub reason: String,
    pub time: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Bot {
    pub current: Revision,
    pub previous: Vec<Revision>,
    pub thread: Vec<Post>,
    pub paused: bool,
    pub cases: Vec<Case>,
    pub receipts: Vec<Receipt>,
    next_case: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webhook_secret: String,
    /// Prior secret accepted for 10 minutes after rotation (`(secret, expires_at_ms)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_grace: Option<(String, i64)>,
    /// Durable per-day spend/run totals, independent of `receipts`'s 100-item cap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usage_days: Vec<UsageDay>,
    /// Last completed direct session `(session_id, revision, canonical_cwd, isolated_worktree)`.
    /// Cleared whenever the bot's profile/autonomy/thread diverges.
    #[serde(skip)]
    pub last_session: Option<(String, u64, PathBuf, bool)>,
}

impl Bot {
    pub(super) fn new(profile: Profile) -> Self {
        Self {
            current: Revision { number: 1, profile },
            previous: vec![],
            thread: vec![],
            paused: false,
            cases: vec![],
            receipts: vec![],
            next_case: 1,
            webhook_secret: super::webhook::generate_secret(),
            webhook_grace: None,
            usage_days: Vec::new(),
            last_session: None,
        }
    }

    pub(super) fn record_usage(&mut self, finished_ms: i64, cost: Option<f64>) {
        let Some(day) = local_day(finished_ms) else {
            return;
        };
        let delta = cost.filter(|c| c.is_finite() && *c > 0.).unwrap_or(0.);
        if let Some(entry) = self.usage_days.iter_mut().find(|d| d.day == day) {
            entry.runs = entry.runs.saturating_add(1);
            let base = if entry.cost_usd.is_finite() && entry.cost_usd > 0. {
                entry.cost_usd
            } else {
                0.
            };
            let next = base + delta;
            entry.cost_usd = if next.is_finite() { next } else { base };
        } else {
            self.usage_days.push(UsageDay {
                day,
                runs: 1,
                cost_usd: delta,
            });
            self.normalize_usage();
        }
    }

    pub(super) fn normalize_usage(&mut self) {
        let today = today_day();
        let mut merged: std::collections::BTreeMap<i32, UsageDay> = Default::default();
        for d in self.usage_days.drain(..) {
            if d.day > today {
                continue;
            }
            let cost = if d.cost_usd.is_finite() && d.cost_usd > 0. {
                d.cost_usd
            } else {
                0.
            };
            let entry = merged.entry(d.day).or_insert(UsageDay {
                day: d.day,
                runs: 0,
                cost_usd: 0.,
            });
            entry.runs = entry.runs.saturating_add(d.runs);
            let next = entry.cost_usd + cost;
            if next.is_finite() {
                entry.cost_usd = next;
            }
        }
        let mut days: Vec<UsageDay> = merged.into_values().collect();
        if days.len() > USAGE_DAYS_KEPT {
            let extra = days.len() - USAGE_DAYS_KEPT;
            days.drain(0..extra);
        }
        self.usage_days = days;
    }

    pub(super) fn backfill_usage_from_receipts(&mut self) {
        if !self.usage_days.is_empty() {
            return;
        }
        let entries: Vec<(i64, Option<f64>)> =
            self.receipts.iter().map(|r| (r.finished, r.cost)).collect();
        for (finished, cost) in entries {
            self.record_usage(finished, cost);
        }
    }

    pub(super) fn spent_since_day(&self, min_day: i32) -> f64 {
        let today = today_day();
        self.usage_days
            .iter()
            .filter(|d| {
                d.day >= min_day && d.day <= today && d.cost_usd.is_finite() && d.cost_usd > 0.
            })
            .map(|d| d.cost_usd)
            .sum()
    }

    pub(super) fn runs_since_day(&self, min_day: i32) -> usize {
        let today = today_day();
        self.usage_days
            .iter()
            .filter(|d| d.day >= min_day && d.day <= today)
            .map(|d| d.runs)
            .fold(0usize, usize::saturating_add)
    }

    pub(super) fn ensure_webhook_secret(&mut self) -> bool {
        if self.webhook_secret.is_empty() {
            self.webhook_secret = super::webhook::generate_secret();
            return true;
        }
        false
    }

    pub(super) fn rotate_webhook_secret(&mut self, now_ms: i64) {
        if !self.webhook_secret.is_empty() {
            self.webhook_grace = Some((self.webhook_secret.clone(), now_ms + 10 * 60 * 1000));
        }
        self.webhook_secret = super::webhook::generate_secret();
    }

    pub(super) fn accepts_webhook_secret(&self, candidate: &str, now_ms: i64) -> bool {
        if !self.webhook_secret.is_empty()
            && super::webhook::constant_time_eq(&self.webhook_secret, candidate)
        {
            return true;
        }
        matches!(
            &self.webhook_grace,
            Some((old, until)) if now_ms <= *until && super::webhook::constant_time_eq(old, candidate)
        )
    }

    pub(super) fn revise(&mut self, profile: Profile) {
        if profile == self.current.profile {
            return;
        }
        self.previous.insert(0, self.current.clone());
        self.previous.truncate(20);
        self.current.number += 1;
        self.current.profile = profile;
    }

    // Replacing an eval gives it a fresh identity. Old results cannot become its baseline.
    pub(super) fn save_case(&mut self, mut case: Case) {
        let old = self.cases.iter().position(|c| c.id == case.id);
        case.id = self.next_case;
        self.next_case += 1;
        match old {
            Some(i) => self.cases[i] = case,
            None => self.cases.push(case),
        }
    }

    pub(super) fn latest(&self, case: &Case, revision: u64) -> Option<&Receipt> {
        self.receipts
            .iter()
            .find(|r| r.revision == revision && r.case == Some(case.id) && r.outcome.scored())
    }

    pub(super) fn score(&self, revision: u64) -> String {
        let runs = self
            .cases
            .iter()
            .filter_map(|case| self.latest(case, revision));
        let tested = runs.clone().count();
        let passed = runs.filter(|r| r.outcome == Outcome::Passed).count();
        if tested == 0 {
            return "Sem avaliações".into();
        }
        format!("Aprovados · {passed}/{tested}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) enum Target {
    Direct(usize),
    Group(usize),
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Post {
    pub author: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub former: Option<String>,
    pub text: String,
    pub time: i64,
    pub outcome: Option<Outcome>,
    pub from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionRef>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Group {
    pub name: String,
    pub members: Vec<usize>,
    pub collection: bool,
    pub thread: Vec<Post>,
}

pub(super) fn builtins() -> Vec<Bot> {
    [
        ("Atlas", "Revisão de código e CI", "Revise as alterações e priorize regressões. Cite arquivos e linhas. Explique o que não conseguiu validar. Não edite arquivos."),
        ("Echo", "Resumo de pull requests", "Resuma os objetivos, os riscos e o impacto das alterações. Diferencie fatos de hipóteses. Não publique."),
        ("Scout", "Triagem de incidentes", "Identifique as evidências, a menor reprodução e os próximos passos. Não edite arquivos."),
        ("Quill", "Notas de versão", "Escreva notas concisas por impacto para o usuário. Sinalize quebras de compatibilidade. Não publique."),
        ("Sentinel", "Segurança e dependências", "Analise o impacto das dependências e recomende correções defensivas. Não edite arquivos."),
    ].into_iter().enumerate().map(|(i,(name, role, instructions))| Bot::new(Profile {
        name: name.into(), role: role.into(), instructions: instructions.into(),
        handle: name.to_lowercase(), agent: None, review: false, memory: String::new(),
        look: Look { satin: i == 1 || i == 3, shape: [0,1,2,0,4][i], color: [0,1,2,0,4][i], eyes: [0,4,4,0,4][i], finish: 2, refraction: Some(65), trim: 0 },
        ..Profile::default()
    })).collect()
}

// Stable identities are append-only slots. Renaming a profile never retargets a post.
#[derive(Serialize, Deserialize)]
pub(super) struct Store {
    version: u8,
    project: PathBuf,
    pub bots: Vec<Bot>,
    pub groups: Vec<Group>,
    #[serde(default)]
    pub reviews: Vec<super::runtime::Review>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paused_chains: Vec<PausedChain>,
    #[serde(default)]
    pub routines: Vec<super::routines::Routine>,
    /// Runs of the automations with their receipts, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<super::runs::Run>,
    /// Work items (`#item`), newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<super::item::WorkItem>,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    pub error: Option<String>,
    #[serde(skip)]
    pub blocked: bool,
}

impl Store {
    pub fn load(state: Option<&Path>, project: &Path) -> Self {
        // A stable lookup key, with a separate exact path check on load.
        const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
        const FNV_PRIME: u64 = 1_099_511_628_211;
        let key = project
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(FNV_OFFSET, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(FNV_PRIME)
            });
        let path = state.map(|p| p.with_file_name(format!("bots-{key:016x}.json")));
        let mut store = Self {
            version: STORE_VERSION,
            project: project.to_owned(),
            path,
            bots: Vec::new(),
            reviews: Vec::new(),
            paused_chains: Vec::new(),
            routines: Vec::new(),
            runs: Vec::new(),
            items: Vec::new(),
            groups: Vec::new(),
            error: None,
            blocked: false,
        };
        let Some(file) = &store.path else {
            return store;
        };
        match fs::read(file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => store,
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(mut data)
                    if (data.version == 1 || data.version == STORE_VERSION)
                        && data.project == project
                        && data.valid_indices() =>
                {
                    let migrated = data.version < STORE_VERSION;
                    if migrated {
                        if let Err(e) = write_backup(file, data.version, &bytes) {
                            store.blocked = true;
                            store.error = Some(format!(
                                "Falha ao criar backup antes da migração ({e}). O arquivo original foi preservado."
                            ));
                            return store;
                        }
                        for bot in &mut data.bots {
                            bot.backfill_usage_from_receipts();
                        }
                        data.version = STORE_VERSION;
                    }
                    super::routines::assign_ids(&mut data.routines);
                    let mut dirty = migrated;
                    for bot in &mut data.bots {
                        let before = bot.usage_days.clone();
                        bot.normalize_usage();
                        dirty |= bot.usage_days != before;
                        dirty |= bot.ensure_webhook_secret();
                    }
                    data.path = store.path;
                    if dirty {
                        data.save();
                    }
                    data
                }
                Ok(data) if data.version > STORE_VERSION => {
                    store.blocked = true;
                    store.error = Some(format!(
                        "Biblioteca usa esquema mais novo (v{}). O arquivo foi preservado.",
                        data.version
                    ));
                    store
                }
                Ok(_) => {
                    store.blocked = true;
                    store.error = Some(
                        "Biblioteca inconsistente para este projeto. O arquivo foi preservado."
                            .into(),
                    );
                    store
                }
                Err(e) => {
                    store.blocked = true;
                    store.error = Some(format!(
                        "Não foi possível ler a biblioteca deste projeto ({e}). O arquivo foi preservado."
                    ));
                    store
                }
            },
            Err(e) => {
                store.blocked = true;
                store.error = Some(format!(
                    "Não foi possível abrir a biblioteca deste projeto ({e}). O arquivo foi preservado."
                ));
                store
            }
        }
    }

    fn valid_indices(&self) -> bool {
        let count = self.bots.len();
        let group_count = self.groups.len();
        let groups_ok = self.groups.iter().all(|g| {
            let mut seen = std::collections::HashSet::with_capacity(g.members.len());
            !g.members.is_empty() && g.members.iter().all(|i| *i < count && seen.insert(*i))
        });
        let posts_ok = self
            .bots
            .iter()
            .flat_map(|b| &b.thread)
            .chain(self.groups.iter().flat_map(|g| &g.thread))
            .chain(self.items.iter().flat_map(|it| &it.messages))
            .all(|p| [p.author, p.from].into_iter().flatten().all(|i| i < count));
        let reviews_ok = self.reviews.iter().all(|r| {
            r.bot < count
                && r.from.is_none_or(|i| i < count)
                && r.next.iter().all(|i| *i < count)
                && match r.target {
                    Target::Direct(b) => b < count,
                    Target::Group(g) => g < group_count,
                }
        });
        let mut chain_ids = std::collections::HashSet::with_capacity(self.paused_chains.len());
        let chains_ok = self.paused_chains.iter().all(|c| {
            chain_ids.insert(c.id)
                && c.from < count
                && !c.next.is_empty()
                && c.next.iter().all(|i| *i < count)
                && match c.target {
                    Target::Direct(b) => b < count,
                    Target::Group(g) => g < group_count,
                }
        });
        self.routines.iter().all(|r| r.bot < count)
            && groups_ok
            && posts_ok
            && reviews_ok
            && chains_ok
            && self.items.iter().all(|it| it.bot < count)
            && self.runs.iter().all(|run| run.bot < count)
    }

    pub fn members<'a>(&'a self, target: &'a Target) -> &'a [usize] {
        match target {
            Target::Direct(i) => std::slice::from_ref(i),
            Target::Group(i) => &self.groups[*i].members,
        }
    }

    pub fn thread(&self, target: Target) -> &[Post] {
        match target {
            Target::Direct(i) => &self.bots[i].thread,
            Target::Group(i) => &self.groups[i].thread,
        }
    }

    pub fn post(&mut self, target: Target, post: Post) {
        let thread = match target {
            Target::Direct(i) => &mut self.bots[i].thread,
            Target::Group(i) => &mut self.groups[i].thread,
        };
        thread.push(post);
        if thread.len() > 300 {
            thread.remove(0);
        }
    }

    /// Removes bot `index`, dropping it from groups/automations/runs/items and preserving its name
    /// in any surviving group/item posts (`Post::former`). Returns the new index of each prior
    /// group (`None` if the group became empty).
    pub fn remove_bot(&mut self, index: usize) -> Option<Vec<Option<usize>>> {
        if index >= self.bots.len() {
            return None;
        }
        let removed_name = self.bots[index].current.profile.name.clone();
        self.bots.remove(index);

        let remap_post = |post: &mut Post| {
            match post.author {
                Some(i) if i == index => {
                    post.author = None;
                    if post.former.is_none() {
                        post.former = Some(removed_name.clone());
                    }
                }
                Some(i) if i > index => post.author = Some(i - 1),
                _ => {}
            }
            match post.from {
                Some(i) if i == index => post.from = None,
                Some(i) if i > index => post.from = Some(i - 1),
                _ => {}
            }
        };

        for bot in &mut self.bots {
            for post in &mut bot.thread {
                remap_post(post);
            }
        }

        let mut group_map = Vec::with_capacity(self.groups.len());
        let mut kept_groups = Vec::with_capacity(self.groups.len());
        for mut group in std::mem::take(&mut self.groups) {
            group.members = group
                .members
                .into_iter()
                .filter_map(|m| {
                    if m == index {
                        None
                    } else if m > index {
                        Some(m - 1)
                    } else {
                        Some(m)
                    }
                })
                .collect();
            if group.members.is_empty() {
                group_map.push(None);
            } else {
                for post in &mut group.thread {
                    remap_post(post);
                }
                group_map.push(Some(kept_groups.len()));
                kept_groups.push(group);
            }
        }
        self.groups = kept_groups;

        self.routines.retain_mut(|r| {
            if r.bot == index {
                false
            } else {
                if r.bot > index {
                    r.bot -= 1;
                }
                true
            }
        });

        self.runs.retain_mut(|r| {
            if r.bot == index {
                false
            } else {
                if r.bot > index {
                    r.bot -= 1;
                }
                true
            }
        });

        self.items.retain_mut(|item| {
            if item.bot == index {
                false
            } else {
                if item.bot > index {
                    item.bot -= 1;
                }
                for post in &mut item.messages {
                    remap_post(post);
                }
                true
            }
        });

        self.reviews.retain_mut(|review| {
            if review.bot == index {
                return false;
            }
            if review.bot > index {
                review.bot -= 1;
            }
            review.target = match review.target {
                Target::Direct(b) if b == index => return false,
                Target::Direct(b) if b > index => Target::Direct(b - 1),
                Target::Direct(b) => Target::Direct(b),
                Target::Group(g) => match group_map.get(g).copied().flatten() {
                    Some(mapped) => Target::Group(mapped),
                    None => return false,
                },
            };
            review.from = match review.from {
                Some(b) if b == index => None,
                Some(b) if b > index => Some(b - 1),
                other => other,
            };
            review.next = review
                .next
                .iter()
                .filter_map(|&b| {
                    if b == index {
                        None
                    } else if b > index {
                        Some(b - 1)
                    } else {
                        Some(b)
                    }
                })
                .collect();
            true
        });

        self.paused_chains.retain_mut(|chain| {
            chain.target = match chain.target {
                Target::Direct(b) if b == index => return false,
                Target::Direct(b) if b > index => Target::Direct(b - 1),
                Target::Direct(b) => Target::Direct(b),
                Target::Group(g) => match group_map.get(g).copied().flatten() {
                    Some(mapped) => Target::Group(mapped),
                    None => return false,
                },
            };
            chain.from = if chain.from == index {
                return false;
            } else if chain.from > index {
                chain.from - 1
            } else {
                chain.from
            };
            chain.next = chain
                .next
                .iter()
                .filter_map(|&b| {
                    if b == index {
                        None
                    } else if b > index {
                        Some(b - 1)
                    } else {
                        Some(b)
                    }
                })
                .collect();
            !chain.next.is_empty()
        });

        Some(group_map)
    }

    pub fn save(&mut self) {
        if self.blocked {
            return;
        }
        let Some(path) = &self.path else { return };
        let write = || -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = path.with_extension(format!("{}-{seq}.tmp", std::process::id()));
            let mut options = fs::OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.open(&tmp)?;
            let result = (|| {
                use std::io::Write as _;
                let mut buf = io::BufWriter::new(file);
                serde_json::to_writer(&mut buf, self)?;
                buf.flush()?;
                buf.get_ref().sync_all()?;
                drop(buf);
                fs::rename(&tmp, path)?;
                sync_parent_dir(path);
                Ok(())
            })();
            if result.is_err() {
                let _ = fs::remove_file(tmp);
            }
            result
        };
        self.error = write()
            .err()
            .map(|e| format!("Alterações apenas em memória. Falha ao salvar ({e})."));
    }
}

#[cfg(test)]
mod webhook_tests {
    use super::{Bot, Profile};

    #[test]
    fn webhook_secret_rotates_with_ten_minute_grace_window() {
        let mut bot = Bot::new(Profile {
            name: "Atlas".into(),
            handle: "atlas".into(),
            ..Profile::default()
        });
        let first = bot.webhook_secret.clone();
        assert_eq!(first.len(), 32);
        assert!(bot.accepts_webhook_secret(&first, 1_000));
        assert!(!bot.accepts_webhook_secret("errado", 1_000));

        bot.rotate_webhook_secret(10_000);
        let second = bot.webhook_secret.clone();
        assert_ne!(first, second);
        assert!(bot.accepts_webhook_secret(&second, 10_000));
        assert!(bot.accepts_webhook_secret(&first, 10_000 + 9 * 60 * 1000));
        assert!(!bot.accepts_webhook_secret(&first, 10_000 + 10 * 60 * 1000 + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::{Bot, Group, Post, Profile, Store, Target};
    use crate::bots::item::WorkItem;
    use crate::bots::routines::Routine;
    use crate::bots::runs::Run;
    use crate::bots::runtime::Review;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    fn named(name: &str) -> Bot {
        Bot::new(Profile {
            name: name.into(),
            handle: name.to_lowercase(),
            ..Profile::default()
        })
    }

    #[test]
    fn remove_bot_remaps_groups_threads_routines_items_and_saves_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        let project = PathBuf::from("/tmp/proj");
        let mut store = Store::load(Some(&state), &project);
        store.bots = vec![named("Atlas"), named("Echo"), named("Scout")];
        store.groups = vec![
            Group {
                name: "Só Atlas".into(),
                members: vec![0],
                collection: false,
                thread: vec![],
            },
            Group {
                name: "Equipe".into(),
                members: vec![0, 2],
                collection: false,
                thread: vec![
                    Post {
                        author: Some(0),
                        former: None,
                        text: "oi".into(),
                        time: 1,
                        outcome: None,
                        from: None,
                        session: None,
                    },
                    Post {
                        author: Some(2),
                        former: None,
                        text: "ok".into(),
                        time: 2,
                        outcome: None,
                        from: Some(0),
                        session: None,
                    },
                ],
            },
        ];
        store.routines = vec![Routine::blank(0, 1), Routine::blank(2, 2)];
        store.runs = vec![
            Run {
                id: 1,
                bot: 0,
                ..Run::default()
            },
            Run {
                id: 2,
                bot: 2,
                ..Run::default()
            },
        ];
        store.items = vec![
            WorkItem {
                id: 1,
                bot: 0,
                ..WorkItem::default()
            },
            WorkItem {
                id: 2,
                bot: 2,
                messages: vec![Post {
                    author: Some(0),
                    former: None,
                    text: "nota".into(),
                    time: 3,
                    outcome: None,
                    from: None,
                    session: None,
                }],
                ..WorkItem::default()
            },
        ];
        store.reviews = vec![
            Review {
                item: None,
                target: Target::Direct(0),
                bot: 0,
                task: "a".into(),
                from: None,
                next: VecDeque::new(),
                case: None,
                suite: VecDeque::new(),
                revision: 1,
                post_time: None,
                artifact: None,
            },
            Review {
                item: None,
                target: Target::Group(1),
                bot: 2,
                task: "b".into(),
                from: Some(0),
                next: VecDeque::from([0, 1]),
                case: None,
                suite: VecDeque::new(),
                revision: 1,
                post_time: None,
                artifact: None,
            },
        ];

        let map = store.remove_bot(0).expect("bot 0 removed");
        assert_eq!(map, vec![None, Some(0)]);
        assert_eq!(store.bots.len(), 2);
        assert_eq!(store.bots[0].current.profile.name, "Echo");
        // Verify PausedChain validation rejects duplicate IDs.
        store.paused_chains = vec![
            super::PausedChain {
                id: 7,
                target: Target::Group(0),
                from: 0,
                next: VecDeque::from([1]),
                task: "t".into(),
                artifact: None,
                reason: "r".into(),
                time: 1,
            },
            super::PausedChain {
                id: 7,
                target: Target::Direct(0),
                from: 0,
                next: VecDeque::from([1]),
                task: "dup".into(),
                artifact: None,
                reason: "r".into(),
                time: 2,
            },
        ];
        assert!(!store.valid_indices());
        store.paused_chains.pop();
        assert!(store.valid_indices());
        assert_eq!(store.bots[1].current.profile.name, "Scout");

        assert_eq!(store.groups.len(), 1);
        assert_eq!(store.groups[0].members, vec![1]);
        assert_eq!(store.groups[0].thread[0].author, None);
        assert_eq!(store.groups[0].thread[0].former.as_deref(), Some("Atlas"));
        assert_eq!(store.groups[0].thread[1].author, Some(1));
        assert_eq!(store.groups[0].thread[1].from, None);

        assert_eq!(store.routines.len(), 1);
        assert_eq!(store.routines[0].bot, 1);
        assert_eq!(store.runs.len(), 1);
        assert_eq!(store.runs[0].bot, 1);
        assert_eq!(store.items.len(), 1);
        assert_eq!(store.items[0].bot, 1);
        assert_eq!(store.items[0].messages[0].author, None);
        assert_eq!(store.items[0].messages[0].former.as_deref(), Some("Atlas"));
        assert_eq!(store.reviews.len(), 1);
        assert_eq!(store.reviews[0].bot, 1);
        assert!(matches!(store.reviews[0].target, Target::Group(0)));
        assert_eq!(store.reviews[0].from, None);
        assert_eq!(store.reviews[0].next, VecDeque::from([0]));

        store.save();
        assert_eq!(store.error, None);
        let reloaded = Store::load(Some(&state), &project);
        assert!(!reloaded.blocked);
        assert_eq!(reloaded.bots.len(), 2);
        assert_eq!(
            reloaded.groups[0].thread[0].former.as_deref(),
            Some("Atlas")
        );
    }

    #[test]
    fn v1_store_migrates_to_v2_creates_backup_and_backfills_usage() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        let project = PathBuf::from("/tmp/migrate-proj");
        let store_path = Store::load(Some(&state), &project).path.unwrap();
        let now_ms = chrono::Local::now().timestamp_millis();
        let mut bot = named("Atlas");
        bot.receipts.push(super::Receipt {
            turns: Some(1),
            revision: 1,
            case: None,
            label: "Revisão".into(),
            agent: "claude".into(),
            model: None,
            folder: project.clone(),
            finished: now_ms,
            seconds: 12,
            tools: 2,
            edits: 1,
            cost: Some(1.75),
            outcome: super::Outcome::Completed,
            failures: vec![],
            answer: "ok".into(),
            session: None,
            artifact: None,
        });
        let v1_json = serde_json::json!({
            "version": 1,
            "project": project,
            "bots": [bot],
            "groups": [],
            "reviews": [],
            "routines": [],
            "future_unknown_field": true
        });
        std::fs::write(&store_path, serde_json::to_vec(&v1_json).unwrap()).unwrap();

        let loaded = Store::load(Some(&state), &project);
        assert!(!loaded.blocked, "{:?}", loaded.error);
        assert_eq!(loaded.version, super::STORE_VERSION);
        assert!((loaded.bots[0].spent_since_day(super::today_day()) - 1.75).abs() < 1e-6);
        assert!(store_path.with_extension("json.v1.bak").exists());

        let on_disk: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&store_path).unwrap()).unwrap();
        assert_eq!(on_disk["version"], super::STORE_VERSION);
    }

    #[test]
    fn corrupt_and_future_stores_block_with_diagnostic_and_preserve_file() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        let project = PathBuf::from("/tmp/corrupt-proj");
        let store_path = Store::load(Some(&state), &project).path.unwrap();

        std::fs::write(&store_path, b"{broken").unwrap();
        let bad = Store::load(Some(&state), &project);
        assert!(bad.blocked);
        assert!(bad.error.as_deref().unwrap_or("").contains("biblioteca"));
        assert_eq!(std::fs::read(&store_path).unwrap(), b"{broken");

        let future = serde_json::json!({
            "version": 99,
            "project": project,
            "bots": [],
            "groups": []
        });
        std::fs::write(&store_path, serde_json::to_vec(&future).unwrap()).unwrap();
        let newer = Store::load(Some(&state), &project);
        assert!(newer.blocked);
        assert!(newer.error.as_deref().unwrap_or("").contains("v99"));
    }

    #[test]
    fn usage_ledger_tracks_past_100_receipts_and_prunes_past_90_days() {
        let mut bot = named("Echo");
        let now_ms = chrono::Local::now().timestamp_millis();
        for _ in 0..150 {
            bot.record_usage(now_ms, Some(0.10));
        }
        assert_eq!(bot.usage_days.len(), 1);
        assert_eq!(bot.usage_days[0].runs, 150);
        assert!((bot.spent_since_day(super::today_day()) - 15.0).abs() < 1e-6);

        let mut aged = named("Scout");
        for offset in (0..120).rev() {
            aged.record_usage(now_ms - offset * 86_400_000, Some(1.0));
        }
        assert_eq!(aged.usage_days.len(), super::USAGE_DAYS_KEPT);
        assert!(aged.usage_days.first().unwrap().day <= aged.usage_days.last().unwrap().day);
    }

    #[test]
    fn session_ref_roundtrips_and_defaults_none_on_old_posts() {
        let old_post = r#"{"author":0,"text":"hi","time":1,"outcome":"Completed","from":null}"#;
        let parsed: Post = serde_json::from_str(old_post).unwrap();
        assert!(parsed.session.is_none());

        let sref = super::SessionRef {
            agent: "claude".into(),
            id: "sess-1".into(),
            cwd: PathBuf::from("/tmp/repo"),
            worktree: Some(PathBuf::from("/tmp/wt")),
        };
        let encoded = serde_json::to_string(&sref).unwrap();
        let decoded: super::SessionRef = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, sref);
    }

    #[test]
    fn valid_indices_rejects_bad_review_duplicate_members_and_bad_item_author() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        let project = PathBuf::from("/tmp/validate-proj");
        let store_path = Store::load(Some(&state), &project).path.unwrap();

        let dup_group = serde_json::json!({
            "version": 2,
            "project": project,
            "bots": [named("Atlas")],
            "groups": [{"name": "Dup", "members": [0, 0], "collection": false, "thread": []}],
            "reviews": [],
            "routines": []
        });
        std::fs::write(&store_path, serde_json::to_vec(&dup_group).unwrap()).unwrap();
        assert!(Store::load(Some(&state), &project).blocked);

        let bad_review = serde_json::json!({
            "version": 2,
            "project": project,
            "bots": [named("Atlas")],
            "groups": [],
            "reviews": [{"target": {"Group": 3}, "bot": 0, "task": "x", "from": null, "next": [], "case": null, "suite": [], "revision": 1}],
            "routines": []
        });
        std::fs::write(&store_path, serde_json::to_vec(&bad_review).unwrap()).unwrap();
        assert!(Store::load(Some(&state), &project).blocked);

        let bad_item_msg = serde_json::json!({
            "version": 2,
            "project": project,
            "bots": [named("Atlas")],
            "groups": [],
            "reviews": [],
            "routines": [],
            "items": [{"id": 1, "bot": 0, "messages": [{"author": 9, "text": "bad", "time": 1, "outcome": null, "from": null}]}]
        });
        std::fs::write(&store_path, serde_json::to_vec(&bad_item_msg).unwrap()).unwrap();
        assert!(Store::load(Some(&state), &project).blocked);
    }

    #[test]
    fn usage_normalization_coalesces_duplicates_and_drops_negative_and_future_days() {
        let mut bot = named("Atlas");
        let today = super::today_day();
        bot.usage_days = vec![
            super::UsageDay {
                day: today,
                runs: 2,
                cost_usd: 1.5,
            },
            super::UsageDay {
                day: today,
                runs: 3,
                cost_usd: 0.5,
            },
            super::UsageDay {
                day: today,
                runs: 1,
                cost_usd: -9.0,
            },
            super::UsageDay {
                day: today + 5,
                runs: 10,
                cost_usd: 99.0,
            },
        ];
        bot.normalize_usage();
        assert_eq!(bot.usage_days.len(), 1);
        assert_eq!(bot.usage_days[0].runs, 6);
        assert!((bot.spent_since_day(today) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn missing_webhook_secret_in_v2_store_is_persisted_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        let project = PathBuf::from("/tmp/secret-proj");
        let store_path = Store::load(Some(&state), &project).path.unwrap();
        let mut bot = named("Atlas");
        bot.webhook_secret.clear();
        let v2 = serde_json::json!({
            "version": 2,
            "project": project,
            "bots": [bot],
            "groups": [],
            "reviews": [],
            "routines": []
        });
        std::fs::write(&store_path, serde_json::to_vec(&v2).unwrap()).unwrap();
        let first = Store::load(Some(&state), &project);
        let secret = first.bots[0].webhook_secret.clone();
        assert_eq!(secret.len(), 32);
        let second = Store::load(Some(&state), &project);
        assert_eq!(second.bots[0].webhook_secret, secret);
    }
}
