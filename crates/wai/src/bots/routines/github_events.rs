//! GitHub event polling and pre-check helpers via the local `gh` CLI.
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use chrono::{DateTime, Utc};

use super::scheduler::{EventKind, EventSpec, Filter, FilterKey, Routine, clip};

/// An event a `gh` trigger saw.
#[derive(Clone)]
pub(in crate::bots) struct Event {
    pub id: String,
    pub branch: String,
    pub author: String,
    pub title: String,
    pub draft: bool,
    /// When it happened, seconds since the epoch.
    pub at: i64,
    /// The line of the receipt: `GitHub › Falha na CI · execução 1182 na main`.
    pub line: String,
    pub data: serde_json::Value,
}

/// Whether `event` passes every filter. The repository filter narrows the query, not the event.
pub(in crate::bots) fn passes(filters: &[Filter], event: &Event) -> bool {
    filters.iter().all(|f| match f.key {
        FilterKey::Repo => true,
        FilterKey::Branch => event.branch.eq_ignore_ascii_case(f.value.trim()),
        FilterKey::Except => {
            let v = f.value.trim().to_lowercase();
            if v == "rascunho" || v == "rascunhos" {
                !event.draft
            } else {
                ![&event.author, &event.title, &event.branch]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&v))
            }
        }
    })
}

fn gh_error(error: String) -> String {
    if error.starts_with("could not run") {
        "O gh não está instalado ou não está no PATH. Instale o GitHub CLI para usar gatilhos de evento.".into()
    } else {
        error
    }
}

pub(in crate::bots) fn gh(project: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("gh");
    cmd.args(args)
        .current_dir(project)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null());
    let (status, out, err) =
        crate::claude_plugins::run(cmd, Duration::from_secs(30)).map_err(gh_error)?;
    if status.success() {
        Ok(out)
    } else {
        let line = err
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("o gh falhou");
        Err(format!("gh: {}", clip(line.trim(), 140)))
    }
}

impl Routine {
    /// What to call it: its title, or the task when it has none.
    pub fn label(&self) -> &str {
        if self.title.is_empty() {
            &self.task
        } else {
            &self.title
        }
    }
    /// When it is next due, as a Unix time in seconds.
    pub fn due_at(&self) -> Option<i64> {
        self.due
    }
}

fn stamp(value: &serde_json::Value, key: &str) -> i64 {
    value[key]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map_or_else(|| Utc::now().timestamp(), |t| t.timestamp())
}

fn text(value: &serde_json::Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// Asks `gh` for the recent events of `kind` (blocking: run it on a background thread).
pub(in crate::bots) fn fetch(
    project: &Path,
    kind: EventKind,
    repos: &[String],
) -> Result<Vec<Event>, String> {
    let mut owner = None;
    let mut targets: Vec<Option<String>> = Vec::new();
    for repo in repos {
        if repo.contains('/') {
            targets.push(Some(repo.clone()));
        } else {
            if owner.is_none() {
                let out = gh(
                    project,
                    &["repo", "view", "--json", "owner", "-q", ".owner.login"],
                )?;
                owner = Some(out.trim().to_owned());
            }
            targets.push(Some(format!(
                "{}/{repo}",
                owner.clone().unwrap_or_default()
            )));
        }
    }
    if targets.is_empty() {
        targets.push(None);
    }
    let mut events = Vec::new();
    for target in targets {
        let mut args = match kind {
            EventKind::CiFailed => vec![
                "run",
                "list",
                "--limit",
                "30",
                "--json",
                "databaseId,workflowName,conclusion,status,headBranch,headSha,createdAt,updatedAt,url,displayTitle,number",
            ],
            EventKind::PrOpened => vec![
                "pr",
                "list",
                "--state",
                "open",
                "--limit",
                "30",
                "--json",
                "number,title,author,isDraft,headRefName,baseRefName,createdAt,url",
            ],
        };
        if let Some(repo) = &target {
            args.extend(["-R", repo]);
        }
        let out = gh(project, &args)?;
        let list: Vec<serde_json::Value> =
            serde_json::from_str(&out).map_err(|e| format!("gh: {e}"))?;
        events.extend(list.iter().filter_map(|v| event(kind, v)));
    }
    Ok(events)
}

fn event(kind: EventKind, v: &serde_json::Value) -> Option<Event> {
    match kind {
        EventKind::CiFailed => {
            if v["status"] != "completed" || v["conclusion"] != "failure" {
                return None;
            }
            let id = v["databaseId"].as_i64()?;
            let (branch, sha) = (text(&v["headBranch"]), text(&v["headSha"]));
            Some(Event {
                id: id.to_string(),
                line: format!("GitHub › Falha na CI · execução {id} na {branch}"),
                author: String::new(),
                title: text(&v["displayTitle"]),
                draft: false,
                at: stamp(v, "updatedAt"),
                data: serde_json::json!({
                    "workflow": text(&v["workflowName"]),
                    "conclusion": "failure",
                    "branch": branch,
                    "head_sha": sha.chars().take(7).collect::<String>(),
                    "run": id,
                    "url": text(&v["url"]),
                }),
                branch,
            })
        }
        EventKind::PrOpened => {
            let number = v["number"].as_i64()?;
            let (title, branch) = (text(&v["title"]), text(&v["headRefName"]));
            let author = text(&v["author"]["login"]);
            let draft = v["isDraft"].as_bool().unwrap_or(false);
            Some(Event {
                id: number.to_string(),
                line: format!("GitHub › PR aberto · #{number} {}", clip(&title, 60)),
                at: stamp(v, "createdAt"),
                data: serde_json::json!({
                    "number": number,
                    "title": title,
                    "author": author,
                    "draft": draft,
                    "branch": branch,
                    "base": text(&v["baseRefName"]),
                    "url": text(&v["url"]),
                }),
                author,
                title,
                draft,
                branch,
            })
        }
    }
}

/// Whether every check of PR `number` passed.
pub(super) fn checks_pass(project: &Path, number: u32) -> Result<bool, String> {
    let out = gh(
        project,
        &["pr", "checks", &number.to_string(), "--json", "bucket"],
    )?;
    let list: Vec<serde_json::Value> =
        serde_json::from_str(&out).map_err(|e| format!("gh: {e}"))?;
    Ok(!list.is_empty()
        && list
            .iter()
            .all(|c| matches!(c["bucket"].as_str(), Some("pass" | "skipping"))))
}

/// The repositories an event trigger is restricted to.
pub(in crate::bots) fn repos(spec: &EventSpec) -> Vec<String> {
    spec.filters
        .iter()
        .filter(|f| f.key == FilterKey::Repo)
        .map(|f| f.value.trim().to_owned())
        .collect()
}

/// Runs a pre-check command through the shell (blocking).
pub(in crate::bots) fn run_check(
    project: &Path,
    command: &str,
    event: &str,
) -> Result<(Option<i32>, String), String> {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(command)
        .current_dir(project)
        .env("WAI_EVENT", event)
        .stdin(Stdio::null());
    let (status, out, err) =
        crate::claude_plugins::run(cmd, Duration::from_secs(60)).map_err(|e| {
            e.replace(
                "could not run claude",
                "não foi possível rodar a verificação",
            )
        })?;
    let line = [out, err]
        .iter()
        .flat_map(|s| s.lines())
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .to_owned();
    Ok((status.code(), line))
}

pub(super) enum Polled {
    Events(Vec<Event>),
    Checks(bool),
}
