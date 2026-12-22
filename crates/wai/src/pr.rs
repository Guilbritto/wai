//! A session's pull request: what `gh` reports, the lines the inspector and the row show, and the
//! rules of the watch. Everything here is a pure function of its arguments; wall-clock times come
//! in as `now` (Unix seconds).

// ponytail: Phases 3-4 build the rules before the section, the watch and the row use them; remove
// with Phases 5-8's wiring.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::proc;
use serde_json::Value;
use wai_settings::{Check, CheckStatus, PrReview, PrState, PullRequest};

/// A review or a comment worth reading: changes requested, or with text, or a line comment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    /// Kind-prefixed, so a review and a comment never share an id.
    pub id: String,
    pub author: String,
    pub body: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    /// A review that requests changes.
    pub changes: bool,
}

/// One read of the pull request from `gh`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Read {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub head: String,
    pub base: String,
    pub head_sha: String,
    pub state: PrState,
    pub checks: Vec<Check>,
    pub review: PrReview,
    pub conflict: bool,
    pub items: Vec<Item>,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn login(v: &Value) -> String {
    ["author", "user"]
        .iter()
        .find_map(|k| v.get(k)?.get("login")?.as_str())
        .unwrap_or_default()
        .to_string()
}

/// Unix seconds of an RFC 3339 time; GitHub's zero time ("0001-01-01...") for a check that has
/// not started or finished reads as none.
fn time(v: &Value, key: &str) -> Option<i64> {
    let t = chrono::DateTime::parse_from_rfc3339(v.get(key)?.as_str()?).ok()?;
    (t.timestamp() > 0).then_some(t.timestamp())
}

fn check(v: &Value) -> Check {
    let context = v.get("__typename").and_then(Value::as_str) == Some("StatusContext");
    let status = if context {
        match text(v, "state").as_str() {
            "SUCCESS" => CheckStatus::Passed,
            "FAILURE" | "ERROR" => CheckStatus::Failed,
            _ => CheckStatus::Running,
        }
    } else if text(v, "status") != "COMPLETED" {
        CheckStatus::Running
    } else {
        // ponytail: a cancelled or skipped run counts as passed; only a run that broke is failed.
        match text(v, "conclusion").as_str() {
            "FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED" => CheckStatus::Failed,
            _ => CheckStatus::Passed,
        }
    };
    let (name, link) = if context {
        (text(v, "context"), text(v, "targetUrl"))
    } else {
        (text(v, "name"), text(v, "detailsUrl"))
    };
    Check {
        name,
        status,
        started: time(v, "startedAt"),
        finished: time(v, "completedAt"),
        link,
    }
}

fn array<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// `gh pr view --json ...` and `gh api repos/{owner}/{repo}/pulls/<n>/comments` as one read.
pub(crate) fn parse_view(view: &str, review_comments: &str) -> Result<Read, String> {
    let view: Value = serde_json::from_str(view).map_err(|e| format!("gh pr view: {e}"))?;
    let lines: Value =
        serde_json::from_str(review_comments).map_err(|e| format!("gh api comments: {e}"))?;
    let state = match text(&view, "state").as_str() {
        "MERGED" => PrState::Merged,
        "CLOSED" => PrState::Closed,
        _ => PrState::Open,
    };
    let reviews: Vec<&Value> = array(&view, "reviews").collect();
    let review = match text(&view, "reviewDecision").as_str() {
        "APPROVED" => PrReview::Approved,
        "CHANGES_REQUESTED" => PrReview::ChangesRequested {
            by: (reviews.iter().rev())
                .find(|r| text(r, "state") == "CHANGES_REQUESTED")
                .map(|r| login(r))
                .unwrap_or_default(),
        },
        _ => PrReview::None,
    };
    let mut items = Vec::new();
    for r in &reviews {
        let changes = text(r, "state") == "CHANGES_REQUESTED";
        let body = text(r, "body");
        if changes || !body.trim().is_empty() {
            items.push(Item {
                id: format!("review:{}", text(r, "id")),
                author: login(r),
                body,
                file: None,
                line: None,
                changes,
            });
        }
    }
    for c in array(&view, "comments") {
        items.push(Item {
            id: format!("comment:{}", text(c, "id")),
            author: login(c),
            body: text(c, "body"),
            file: None,
            line: None,
            changes: false,
        });
    }
    for c in lines.as_array().into_iter().flatten() {
        let line = ["line", "original_line"]
            .iter()
            .find_map(|k| c.get(k)?.as_u64())
            .map(|l| l as u32);
        items.push(Item {
            id: format!(
                "line:{}",
                c.get("id").map(Value::to_string).unwrap_or_default()
            ),
            author: login(c),
            body: text(c, "body"),
            file: Some(text(c, "path")).filter(|p| !p.is_empty()),
            line,
            changes: false,
        });
    }
    Ok(Read {
        number: view
            .get("number")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        url: text(&view, "url"),
        title: text(&view, "title"),
        head: text(&view, "headRefName"),
        base: text(&view, "baseRefName"),
        head_sha: text(&view, "headRefOid"),
        state,
        checks: array(&view, "statusCheckRollup").map(check).collect(),
        review,
        conflict: text(&view, "mergeable") == "CONFLICTING",
        items,
    })
}

/// "45s", "2m 3s", "1h 5m".
pub(crate) fn duration(secs: i64) -> String {
    let s = secs.max(0);
    match (s / 3600, s % 3600 / 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, 0) => format!("{m}m"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

fn took(c: &Check) -> String {
    match (c.started, c.finished) {
        (Some(a), Some(b)) => duration(b - a),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FailedCheck {
    pub name: String,
    pub duration: String,
}

/// What the Pull Request section says about the checks, the review and the base.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ChecksLine {
    /// "<N> checks running", "<N> checks passed", "No checks", "Merged", "Closed", or after the
    /// failed list "<N> other checks passed" / "<N> other checks running".
    pub summary: Option<String>,
    /// Checks run and none has failed.
    pub spinner: bool,
    /// Time since the first running check started, as a clock: `0:40`.
    pub since: Option<String>,
    pub failed: Vec<FailedCheck>,
    pub review: Option<String>,
    pub conflict: Option<String>,
}

pub(crate) fn checks_line(pr: &PullRequest, now: i64) -> ChecksLine {
    match pr.state {
        PrState::Merged => {
            return ChecksLine {
                summary: Some("Merged".into()),
                ..Default::default()
            };
        }
        PrState::Closed => {
            return ChecksLine {
                summary: Some("Closed".into()),
                ..Default::default()
            };
        }
        PrState::Open => {}
    }
    let count = |s: CheckStatus| pr.checks.iter().filter(|c| c.status == s).count();
    let (running, passed) = (count(CheckStatus::Running), count(CheckStatus::Passed));
    let failed: Vec<FailedCheck> = (pr.checks.iter())
        .filter(|c| c.status == CheckStatus::Failed)
        .map(|c| FailedCheck {
            name: c.name.clone(),
            duration: took(c),
        })
        .collect();
    let mut line = ChecksLine {
        review: match &pr.review {
            PrReview::ChangesRequested { by } => Some(format!("Changes requested by {by}")),
            _ => None,
        },
        conflict: pr.conflict.then(|| format!("Conflicts with {}", pr.base)),
        ..Default::default()
    };
    if !failed.is_empty() {
        line.summary = if running > 0 {
            Some(format!("{running} other checks running"))
        } else {
            (passed > 0).then(|| format!("{passed} other checks passed"))
        };
        line.failed = failed;
    } else if running > 0 {
        let first = pr
            .checks
            .iter()
            .filter(|c| c.status == CheckStatus::Running);
        line.summary = Some(format!("{running} checks running"));
        line.spinner = true;
        line.since = first
            .filter_map(|c| c.started)
            .min()
            .map(|t| crate::sidebar::clock_age(Duration::from_secs((now - t).max(0) as u64)));
    } else if passed > 0 {
        line.summary = Some(format!("{passed} checks passed"));
    } else {
        line.summary = Some("No checks".into());
    }
    line
}

/// What one read found that the agent should hear about.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Wake {
    pub failed: Vec<Check>,
    /// Checks that passed on the head, for "<N> other checks passed".
    pub passed: usize,
    pub conflict: bool,
    pub items: Vec<Item>,
}

/// The watch's answer to one read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Step {
    /// The record after the read.
    pub record: PullRequest,
    pub wake: Option<Wake>,
    pub settle: Option<PrState>,
    pub stop: bool,
    /// An until-checks snooze ends.
    pub snooze_ended: bool,
}

/// Wakes in a row that came only from reviews and comments before the watch stops.
const COMMENT_WAKES: u32 = 10;
/// Reads in a row that fail before the watch stops.
const READ_FAILURES: u32 = 8;

fn failed_key(sha: &str, check: &Check) -> String {
    format!("{sha}/{}", check.name)
}

/// Applies one read to the watched record. The first read only records what is there.
pub(crate) fn step(record: &PullRequest, read: &Read, me: &str) -> Step {
    let mut r = record.clone();
    let head_changed = r.baselined && r.head_sha != read.head_sha;
    let conflict_on = r.baselined && read.conflict && !r.conflict;
    let failed: Vec<Check> = (read.checks.iter())
        .filter(|c| c.status == CheckStatus::Failed)
        .filter(|c| !r.seen_failed.contains(&failed_key(&read.head_sha, c)))
        .cloned()
        .collect();
    let fresh: Vec<&Item> = (read.items.iter())
        .filter(|i| !r.seen_items.contains(&i.id))
        .collect();
    let items: Vec<Item> = (fresh.iter())
        .filter(|i| i.author != me)
        .map(|i| (*i).clone())
        .collect();
    r.seen_failed
        .extend(failed.iter().map(|c| failed_key(&read.head_sha, c)));
    r.seen_items.extend(fresh.iter().map(|i| i.id.clone()));
    (r.number, r.url, r.title) = (read.number, read.url.clone(), read.title.clone());
    (r.head, r.base, r.head_sha) = (read.head.clone(), read.base.clone(), read.head_sha.clone());
    (r.state, r.checks, r.review) = (read.state, read.checks.clone(), read.review.clone());
    r.conflict = read.conflict;
    let wake =
        (record.baselined && (!failed.is_empty() || conflict_on || !items.is_empty())).then(|| {
            Wake {
                passed: (read.checks.iter())
                    .filter(|c| c.status == CheckStatus::Passed)
                    .count(),
                failed,
                conflict: conflict_on,
                items,
            }
        });
    r.baselined = true;
    r.failures = 0;
    // ponytail: a failed check, a conflict or a new head resets the count when it wakes, not
    // while it merely stays: a PR with one broken check must still end a comment loop.
    if wake
        .as_ref()
        .is_some_and(|w| !w.failed.is_empty() || w.conflict)
        || head_changed
    {
        r.comment_wakes = 0;
    }
    if wake
        .as_ref()
        .is_some_and(|w| w.failed.is_empty() && !w.conflict)
    {
        r.comment_wakes += 1;
    }
    let mut out = Step {
        wake,
        settle: None,
        stop: false,
        snooze_ended: false,
        record: r,
    };
    if read.state != PrState::Open {
        out.settle = Some(read.state);
        out.wake = None;
        out.record.held = None;
        out.stop = true;
    } else if out.record.comment_wakes >= COMMENT_WAKES {
        out.record.stopped = Some(format!(
            "Stopped after {COMMENT_WAKES} wakes from comments alone"
        ));
        out.stop = true;
    }
    let running = read.checks.iter().any(|c| c.status == CheckStatus::Running);
    finish(out, !running)
}

/// A watch that stopped leaves no wake held and ends an until-checks snooze, as does a read that
/// finds no check running.
fn finish(mut out: Step, no_check_running: bool) -> Step {
    if out.stop {
        out.record.watching = false;
    }
    if out.record.until_checks && (out.stop || no_check_running) {
        out.record.until_checks = false;
        out.snooze_ended = true;
    }
    out
}

/// Applies a read that failed: the 8th in a row stops the watch with the error's first line.
pub(crate) fn step_failed(record: &PullRequest, error: &str) -> Step {
    let mut r = record.clone();
    r.failures += 1;
    let stop = r.failures >= READ_FAILURES;
    if stop {
        let line = error
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(error);
        r.stopped = Some(line.trim().to_string());
    }
    let out = Step {
        record: r,
        wake: None,
        settle: None,
        stop,
        snooze_ended: false,
    };
    finish(out, false)
}

/// Start Watching: the next read is a new baseline.
pub(crate) fn restart(record: &PullRequest) -> PullRequest {
    PullRequest {
        watching: true,
        stopped: None,
        baselined: false,
        failures: 0,
        comment_wakes: 0,
        held: None,
        seen_failed: Vec::new(),
        seen_items: Vec::new(),
        ..record.clone()
    }
}

const COMMENT_CHARS: usize = 500;
const TITLES: [&str; 3] = ["Checks failed on #", "Conflict on #", "New review on #"];
const WAKE_ITEMS: usize = 10;
const INSTRUCTION: &str = "Fix only what this branch caused. If no change is needed, answer instead of changing code. Do not commit or push.";

fn cut(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(COMMENT_CHARS) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

/// The message that wakes the agent: the first line `wai: <what happened>` marks it for the
/// transcript, which draws it as the event row (see `parse_wake`).
pub(crate) fn wake_message(wake: &Wake, pr: &PullRequest) -> String {
    let n = pr.number;
    let mut events = Vec::new();
    if !wake.failed.is_empty() {
        events.push(format!("Checks failed on #{n}"));
    }
    if wake.conflict {
        events.push(format!("Conflict on #{n}"));
    }
    if !wake.items.is_empty() {
        events.push(format!("New review on #{n}"));
    }
    let mut out = format!(
        "wai: {}\nPull request #{n}: {}\n",
        events.join(", "),
        pr.url
    );
    if !wake.failed.is_empty() {
        out.push_str("\nFailed checks:\n");
        for c in &wake.failed {
            match took(c).as_str() {
                "" => out.push_str(&format!("- {}\n", c.name)),
                d => out.push_str(&format!("- {} ({d})\n", c.name)),
            }
        }
        if wake.passed > 0 {
            out.push_str(&format!("{} other checks passed\n", wake.passed));
        }
    }
    if wake.conflict {
        out.push_str(&format!(
            "\nConflict: {} conflicts with {base}. Bring {base} into this branch and resolve the conflict.\n",
            pr.head,
            base = pr.base
        ));
    }
    if !wake.items.is_empty() {
        out.push_str("\nReviews and comments:\n");
        for i in wake.items.iter().take(WAKE_ITEMS) {
            let place = match (&i.file, i.line) {
                (Some(f), Some(l)) => format!(" ({f}:{l})"),
                (Some(f), None) => format!(" ({f})"),
                _ => String::new(),
            };
            let kind = if i.changes { " requested changes" } else { "" };
            let body = cut(&i.body).replace('\n', "\n  ");
            out.push_str(&format!("- {}{kind}{place}: {body}\n", i.author));
        }
        if wake.items.len() > WAKE_ITEMS {
            out.push_str(&format!("Read the rest with `gh pr view {n} --comments`\n"));
        }
    }
    out.push_str(&format!("\n{INSTRUCTION}"));
    out
}

/// The transcript's event row for a wake message.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WakeRow {
    /// "Checks failed on #12", "Conflict on #12" or "New review on #12".
    pub title: String,
    /// "<K> failed", "<K> new" or nothing.
    pub meta: String,
    /// Each failed check with its duration, "<N> other checks passed", each comment's author and
    /// first line.
    pub items: Vec<String>,
}

/// `Some` when `text` is a wake message; the first of checks, conflict, review gives the title.
pub(crate) fn parse_wake(text: &str) -> Option<WakeRow> {
    let mut lines = text.lines();
    let first = lines.next()?.strip_prefix("wai: ")?;
    let parts: Vec<&str> = first.split(", ").collect();
    let title = TITLES
        .iter()
        .find_map(|p| {
            (parts.iter()).find(|part| {
                part.strip_prefix(p)
                    .is_some_and(|n| n.parse::<u64>().is_ok())
            })
        })?
        .to_string();
    let (mut section, mut items, mut failed, mut new) = ("", Vec::new(), 0, 0);
    for line in lines {
        match line {
            "Failed checks:" | "Reviews and comments:" => section = line,
            "" => section = "",
            _ if line.starts_with("- ") && section == "Failed checks:" => {
                failed += 1;
                items.push(line[2..].to_string());
            }
            _ if line.starts_with("- ") && section == "Reviews and comments:" => {
                new += 1;
                items.push(line[2..].to_string());
            }
            _ if section == "Failed checks:" && line.ends_with(" other checks passed") => {
                items.push(line.to_string());
            }
            _ => {}
        }
    }
    let meta = match title.split(' ').next() {
        Some("Checks") => format!("{failed} failed"),
        Some("New") => format!("{new} new"),
        _ => String::new(),
    };
    Some(WakeRow { title, meta, items })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Red,
    Green,
    Grey,
}

/// What the session's row shows about its pull request.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowPr {
    /// "#12", drawn after the pull-request icon in place of the agent's name.
    pub tag: String,
    pub tone: Tone,
    /// The merge icon replaces the pull-request icon.
    pub merged_icon: bool,
    pub subtitle: String,
}

pub(crate) fn row(pr: &PullRequest) -> RowPr {
    let n = pr.number;
    let has = |s: CheckStatus| pr.checks.iter().any(|c| c.status == s);
    let changes = matches!(pr.review, PrReview::ChangesRequested { .. });
    let (tone, subtitle) = match pr.state {
        PrState::Merged => (Tone::Green, format!("Merged in #{n}")),
        PrState::Closed => (Tone::Grey, format!("Closed #{n}")),
        PrState::Open => {
            let red = pr.conflict || has(CheckStatus::Failed) || changes;
            let subtitle = if pr.until_checks {
                format!("Until checks finish on #{n}")
            } else if pr.conflict {
                format!("Conflict on #{n}")
            } else if has(CheckStatus::Failed) {
                format!("Checks failed on #{n}")
            } else if changes {
                format!("Changes requested on #{n}")
            } else if has(CheckStatus::Running) {
                format!("Checks running on #{n}")
            } else {
                "Waiting on review".to_string()
            };
            (if red { Tone::Red } else { Tone::Grey }, subtitle)
        }
    };
    RowPr {
        tag: format!("#{n}"),
        tone,
        merged_icon: pr.state == PrState::Merged,
        subtitle,
    }
}

/// The pull request as extensions read it (`sessions/list`, `event/session_pr`, API 1.26).
pub(crate) fn ext_json(pr: &PullRequest) -> serde_json::Value {
    let has = |s: CheckStatus| pr.checks.iter().any(|c| c.status == s);
    let checks = match () {
        _ if has(CheckStatus::Failed) => "failed",
        _ if has(CheckStatus::Running) => "running",
        _ if pr.checks.is_empty() => "none",
        _ => "passed",
    };
    serde_json::json!({
        "number": pr.number,
        "url": pr.url,
        "title": pr.title,
        "state": match pr.state {
            PrState::Open => "open",
            PrState::Merged => "merged",
            PrState::Closed => "closed",
        },
        "checks": checks,
        "review": match pr.review {
            PrReview::None => "none",
            PrReview::Approved => "approved",
            PrReview::ChangesRequested { .. } => "changes_requested",
        },
        "conflict": pr.conflict,
        "watching": pr.watching,
    })
}

/// Every `gh` call goes over the network: creating the pull request and reading it (SC-64).
const GH_TIMEOUT: Duration = Duration::from_secs(120);

/// The pull request a session is linked to.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Link {
    pub number: u64,
    pub url: String,
    pub title: String,
}

/// Runs `gh` in `root` with no prompt and no terminal; the error is the first line it printed.
/// Blocking: run it on a background thread.
fn gh_run(
    gh: &Path,
    root: &Path,
    args: &[&str],
    timeout: Duration,
    stdin: Option<&[u8]>,
) -> Result<String, String> {
    let mut cmd = Command::new(gh);
    cmd.current_dir(root)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    // wai has no console on Windows: without this every gh call flashes one.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // CREATE_NO_WINDOW
    let out = proc::run(cmd, timeout, stdin).map_err(|e| match e {
        proc::RunError::Spawn(e) => format!("Could not run gh: {e}"),
        proc::RunError::TimedOut(_) => proc::timed_out(timeout),
        proc::RunError::Cancelled => "Cancelled".into(),
    })?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if out.status.success() {
        return Ok(text(&out.stdout));
    }
    let first = |bytes: &[u8]| {
        text(bytes)
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
    };
    Err(first(&out.stderr)
        .or_else(|| first(&out.stdout))
        .unwrap_or_else(|| out.status.to_string()))
}

/// The pull request of the branch checked out in `root`.
fn current(gh: &Path, root: &Path) -> Result<Link, String> {
    let json = gh_run(
        gh,
        root,
        &["pr", "view", "--json", "number,url,title"],
        GH_TIMEOUT,
        None,
    )?;
    let v: Value = serde_json::from_str(&json).map_err(|e| format!("gh pr view: {e}"))?;
    Ok(Link {
        number: v.get("number").and_then(Value::as_u64).unwrap_or_default(),
        url: text(&v, "url"),
        title: text(&v, "title"),
    })
}

/// Creates a ready pull request into `base`; without `text` `gh` fills title and body from the
/// commits. A branch that already has one links that one.
pub(crate) fn create(
    gh: &Path,
    root: &Path,
    base: &str,
    text: Option<(&str, &str)>,
) -> Result<Link, String> {
    let made = match text {
        Some((title, body)) => gh_run(
            gh,
            root,
            &[
                "pr",
                "create",
                "--base",
                base,
                "--title",
                title,
                "--body-file",
                "-",
            ],
            GH_TIMEOUT,
            Some(body.as_bytes()),
        ),
        None => gh_run(
            gh,
            root,
            &["pr", "create", "--base", base, "--fill"],
            GH_TIMEOUT,
            None,
        ),
    };
    match made {
        Ok(out) => {
            let url = out.lines().rev().find(|l| !l.trim().is_empty());
            let url = url.map(str::trim).unwrap_or_default();
            let number = url.rsplit('/').next().and_then(|n| n.parse().ok());
            Ok(Link {
                number: number.ok_or("gh did not print the pull request's address")?,
                url: url.to_string(),
                title: text.map(|(t, _)| t.to_string()).unwrap_or_default(),
            })
        }
        Err(e) if e.contains("already exists") => current(gh, root),
        Err(e) => Err(e),
    }
}

const VIEW_FIELDS: &str = "number,url,title,state,headRefName,baseRefName,headRefOid,mergeable,reviewDecision,statusCheckRollup,reviews,comments";

/// One read of pull request `number`: its view and its line comments.
pub(crate) fn read(gh: &Path, root: &Path, number: u64) -> Result<Read, String> {
    let n = number.to_string();
    let view = gh_run(
        gh,
        root,
        &["pr", "view", &n, "--json", VIEW_FIELDS],
        GH_TIMEOUT,
        None,
    )?;
    let lines = gh_run(
        gh,
        root,
        &[
            "api",
            &format!("repos/{{owner}}/{{repo}}/pulls/{n}/comments"),
        ],
        GH_TIMEOUT,
        None,
    )?;
    parse_view(&view, &lines)
}

/// `<owner>/<repo>` of the GitHub repository `root` is in.
pub(crate) fn repo_name(gh: &Path, root: &Path) -> Result<String, String> {
    let out = gh_run(
        gh,
        root,
        &[
            "repo",
            "view",
            "--json",
            "nameWithOwner",
            "-q",
            ".nameWithOwner",
        ],
        GH_TIMEOUT,
        None,
    )?;
    Ok(out.trim().to_string())
}

/// A pull request given as `41`, `#41` or `https://github.com/<owner>/<repo>/pull/41`: its
/// `<owner>/<repo>` when a URL names one, and its number.
pub(crate) fn parse_ref(text: &str) -> Option<(Option<String>, u64)> {
    let text = text.trim();
    if let Ok(n) = text.trim_start_matches('#').parse() {
        return Some((None, n));
    }
    let path = text.strip_prefix("https://github.com/")?;
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut parts = path.split('/');
    let (owner, repo, pull, n) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if pull != "pull" || owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((Some(format!("{owner}/{repo}")), n.parse().ok()?))
}

/// The login `gh` is signed in as.
pub(crate) fn me(gh: &Path, root: &Path) -> Result<String, String> {
    let out = gh_run(
        gh,
        root,
        &["api", "user", "--jq", ".login"],
        GH_TIMEOUT,
        None,
    )?;
    Ok(out.trim().to_string())
}

/// A merged pull request: its head branch and when it merged, in Unix seconds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MergedPr {
    pub number: u64,
    pub head: String,
    pub merged_at: i64,
}

/// The repository's last 200 merged pull requests, in one call.
pub(crate) fn merged(gh: &Path, root: &Path) -> Result<Vec<MergedPr>, String> {
    let json = gh_run(
        gh,
        root,
        &[
            "pr",
            "list",
            "--state",
            "merged",
            "--json",
            "number,headRefName,mergedAt",
            "--limit",
            "200",
        ],
        GH_TIMEOUT,
        None,
    )?;
    let list: Vec<Value> = serde_json::from_str(&json).map_err(|e| format!("gh pr list: {e}"))?;
    Ok(list
        .iter()
        .filter_map(|v| {
            Some(MergedPr {
                number: v.get("number")?.as_u64()?,
                head: text(v, "headRefName"),
                merged_at: time(v, "mergedAt")?,
            })
        })
        .collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    fn run(name: &str, started: &str) -> Value {
        json!({"__typename": "CheckRun", "name": name, "status": "IN_PROGRESS", "conclusion": "",
            "startedAt": started, "completedAt": "0001-01-01T00:00:00Z", "detailsUrl": "https://x/r"})
    }

    fn done(name: &str, conclusion: &str, started: &str, finished: &str) -> Value {
        json!({"__typename": "CheckRun", "name": name, "status": "COMPLETED",
            "conclusion": conclusion, "startedAt": started, "completedAt": finished,
            "detailsUrl": format!("https://x/{name}")})
    }

    fn view(extra: Value) -> String {
        let mut v = json!({"number": 12, "url": "https://github.com/o/r/pull/12",
            "title": "Retry the updater", "state": "OPEN", "headRefName": "feat/retry",
            "baseRefName": "main", "headRefOid": "abc123", "mergeable": "MERGEABLE",
            "reviewDecision": "", "statusCheckRollup": [], "reviews": [], "comments": []});
        for (k, e) in extra.as_object().unwrap() {
            v[k] = e.clone();
        }
        v.to_string()
    }

    fn pr(checks: Vec<Check>) -> PullRequest {
        PullRequest {
            number: 12,
            base: "main".into(),
            checks,
            ..Default::default()
        }
    }

    fn c(name: &str, status: CheckStatus, started: Option<i64>, finished: Option<i64>) -> Check {
        Check {
            name: name.into(),
            status,
            started,
            finished,
            link: String::new(),
        }
    }

    #[test]
    fn cpr_parse_view_reads_state_checks_review_and_conflict() {
        let rollup = json!([
            done("build", "FAILURE", "2026-12-20T10:00:00Z", "2026-12-20T10:03:07Z"),
            done("lint", "SUCCESS", "2026-12-20T10:00:00Z", "2026-12-20T10:00:30Z"),
            run("test", "2026-12-20T10:01:00Z"),
            {"__typename": "StatusContext", "context": "ci/legacy", "state": "ERROR",
             "targetUrl": "https://x/legacy", "startedAt": "2026-12-20T10:00:00Z"},
        ]);
        let reviews = json!([
            {"id": "R1", "author": {"login": "ana"}, "state": "CHANGES_REQUESTED", "body": ""},
            {"id": "R2", "author": {"login": "bob"}, "state": "APPROVED", "body": ""},
            {"id": "R3", "author": {"login": "cy"}, "state": "COMMENTED", "body": "Looks odd"},
        ]);
        let comments = json!([{"id": "C1", "author": {"login": "dee"}, "body": "ping"}]);
        let lines = json!([{"id": 77, "user": {"login": "eve"}, "body": "rename", "path": "src/a.rs", "line": 9}]);
        let read = parse_view(
            &view(
                json!({"statusCheckRollup": rollup, "reviews": reviews, "comments": comments,
                "reviewDecision": "CHANGES_REQUESTED", "mergeable": "CONFLICTING"}),
            ),
            &lines.to_string(),
        )
        .unwrap();
        assert_eq!(
            (read.number, read.title.as_str()),
            (12, "Retry the updater")
        );
        assert_eq!(
            (read.head.as_str(), read.base.as_str()),
            ("feat/retry", "main")
        );
        assert_eq!(read.head_sha, "abc123");
        assert_eq!(read.state, PrState::Open);
        assert!(read.conflict);
        assert_eq!(read.review, PrReview::ChangesRequested { by: "ana".into() });
        let status: Vec<_> = read
            .checks
            .iter()
            .map(|c| (c.name.as_str(), c.status))
            .collect();
        assert_eq!(
            status,
            [
                ("build", CheckStatus::Failed),
                ("lint", CheckStatus::Passed),
                ("test", CheckStatus::Running),
                ("ci/legacy", CheckStatus::Failed),
            ]
        );
        assert_eq!(
            read.checks[0].finished.unwrap() - read.checks[0].started.unwrap(),
            187
        );
        assert_eq!(read.checks[2].finished, None);
        assert_eq!(read.checks[0].link, "https://x/build");
        // The approval without text is not an item; the other review, both comments are.
        let items: Vec<_> = read
            .items
            .iter()
            .map(|i| (i.id.as_str(), i.author.as_str()))
            .collect();
        assert_eq!(
            items,
            [
                ("review:R1", "ana"),
                ("review:R3", "cy"),
                ("comment:C1", "dee"),
                ("line:77", "eve")
            ]
        );
        assert!(read.items[0].changes && !read.items[1].changes);
        assert_eq!(read.items[3].file.as_deref(), Some("src/a.rs"));
        assert_eq!(read.items[3].line, Some(9));

        let merged = parse_view(&view(json!({"state": "MERGED"})), "[]").unwrap();
        assert_eq!(merged.state, PrState::Merged);
        let closed = parse_view(&view(json!({"state": "CLOSED"})), "[]").unwrap();
        assert_eq!(closed.state, PrState::Closed);
        let approved = parse_view(&view(json!({"reviewDecision": "APPROVED"})), "[]").unwrap();
        assert_eq!(approved.review, PrReview::Approved);
        assert!(parse_view("nope", "[]").is_err());
    }

    #[test]
    fn cpr_gh_calls_time_out_at_120s() {
        assert_eq!(proc::timed_out(GH_TIMEOUT), "Timed out after 120s");
    }

    #[test]
    fn cpr_checks_line_running_counts_and_times() {
        let line = checks_line(
            &pr(vec![
                c("a", CheckStatus::Running, Some(1_000), None),
                c("b", CheckStatus::Running, Some(1_060), None),
                c("c", CheckStatus::Passed, Some(1_000), Some(1_010)),
            ]),
            1_000 + 125,
        );
        assert_eq!(line.summary.as_deref(), Some("2 checks running"));
        assert!(line.spinner);
        assert_eq!(line.since.as_deref(), Some("2:05"));
        assert!(line.failed.is_empty());
    }

    #[test]
    fn cpr_checks_line_lists_failed_then_others() {
        let failed = vec![
            c("build", CheckStatus::Failed, Some(100), Some(287)),
            c("lint", CheckStatus::Failed, Some(100), Some(145)),
            c("test", CheckStatus::Passed, Some(100), Some(120)),
            c("docs", CheckStatus::Passed, Some(100), Some(120)),
        ];
        let line = checks_line(&pr(failed.clone()), 500);
        let got: Vec<_> = line
            .failed
            .iter()
            .map(|f| (f.name.as_str(), f.duration.as_str()))
            .collect();
        assert_eq!(got, [("build", "3m 7s"), ("lint", "45s")]);
        assert_eq!(line.summary.as_deref(), Some("2 other checks passed"));
        assert!(!line.spinner);

        let mut running = failed;
        running.push(c("e2e", CheckStatus::Running, Some(100), None));
        let line = checks_line(&pr(running), 500);
        assert_eq!(line.failed.len(), 2);
        assert_eq!(line.summary.as_deref(), Some("1 other checks running"));
        assert!(!line.spinner);
    }

    #[test]
    fn cpr_checks_line_all_passed_or_none() {
        let passed = vec![
            c("a", CheckStatus::Passed, Some(1), Some(2)),
            c("b", CheckStatus::Passed, Some(1), Some(2)),
            c("c", CheckStatus::Passed, Some(1), Some(2)),
        ];
        let line = checks_line(&pr(passed), 10);
        assert_eq!(line.summary.as_deref(), Some("3 checks passed"));
        assert!(!line.spinner && line.since.is_none());
        let line = checks_line(&pr(Vec::new()), 10);
        assert_eq!(line.summary.as_deref(), Some("No checks"));
    }

    #[test]
    fn cpr_checks_line_changes_requested_and_conflict() {
        let mut p = pr(vec![c("a", CheckStatus::Passed, Some(1), Some(2))]);
        p.review = PrReview::ChangesRequested { by: "ana".into() };
        p.conflict = true;
        let line = checks_line(&p, 10);
        assert_eq!(line.review.as_deref(), Some("Changes requested by ana"));
        assert_eq!(line.conflict.as_deref(), Some("Conflicts with main"));
        let line = checks_line(&pr(Vec::new()), 10);
        assert_eq!((line.review, line.conflict), (None, None));
    }

    #[test]
    fn cpr_checks_line_merged_or_closed() {
        let mut p = pr(vec![c("a", CheckStatus::Failed, Some(1), Some(2))]);
        p.conflict = true;
        p.state = PrState::Merged;
        let line = checks_line(&p, 10);
        assert_eq!(line.summary.as_deref(), Some("Merged"));
        assert!(line.failed.is_empty() && line.conflict.is_none() && !line.spinner);
        p.state = PrState::Closed;
        assert_eq!(checks_line(&p, 10).summary.as_deref(), Some("Closed"));
    }

    fn read(head: &str, checks: Vec<Check>) -> Read {
        Read {
            number: 12,
            url: "https://github.com/o/r/pull/12".into(),
            title: "Retry".into(),
            head: "feat/retry".into(),
            base: "main".into(),
            head_sha: head.into(),
            state: PrState::Open,
            checks,
            review: PrReview::None,
            conflict: false,
            items: Vec::new(),
        }
    }

    fn item(id: &str, author: &str, body: &str) -> Item {
        Item {
            id: id.into(),
            author: author.into(),
            body: body.into(),
            file: None,
            line: None,
            changes: false,
        }
    }

    fn failed(name: &str) -> Check {
        c(name, CheckStatus::Failed, Some(100), Some(160))
    }

    /// A record whose first read is behind it.
    fn watched() -> PullRequest {
        let first = read(
            "sha1",
            vec![c("lint", CheckStatus::Passed, Some(1), Some(2))],
        );
        let record = PullRequest {
            watching: true,
            ..Default::default()
        };
        step(&record, &first, "me").record
    }

    #[test]
    fn cpr_first_read_wakes_nothing() {
        let mut first = read("sha1", vec![failed("build")]);
        first.conflict = true;
        first.items = vec![item("comment:1", "ana", "old")];
        let record = PullRequest {
            watching: true,
            ..Default::default()
        };
        let out = step(&record, &first, "me");
        assert_eq!(out.wake, None);
        assert!(out.record.baselined);
        assert_eq!(out.record.number, 12);
        // What was there at the first read never wakes later.
        let next = step(&out.record, &first, "me");
        assert_eq!(next.wake, None);
    }

    #[test]
    fn cpr_new_failed_check_on_head_wakes() {
        let r = read(
            "sha1",
            vec![
                failed("build"),
                c("lint", CheckStatus::Passed, Some(1), Some(2)),
            ],
        );
        let wake = step(&watched(), &r, "me").wake.unwrap();
        let names: Vec<_> = wake.failed.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["build"]);
        assert_eq!(wake.passed, 1);
        assert!(!wake.conflict && wake.items.is_empty());
    }

    #[test]
    fn cpr_same_failed_check_wakes_once() {
        let r = read("sha1", vec![failed("build")]);
        let first = step(&watched(), &r, "me");
        assert!(first.wake.is_some());
        let second = step(&first.record, &r, "me");
        assert_eq!(second.wake, None);
    }

    #[test]
    fn cpr_failed_again_on_a_new_head_wakes_again() {
        let first = step(&watched(), &read("sha1", vec![failed("build")]), "me");
        let again = step(&first.record, &read("sha2", vec![failed("build")]), "me");
        let wake = again.wake.unwrap();
        assert_eq!(wake.failed.len(), 1);
        assert_eq!(again.record.head_sha, "sha2");
    }

    #[test]
    fn cpr_reviews_and_comments_by_others_wake_but_not_mine() {
        let mut r = read("sha1", Vec::new());
        r.items = vec![
            item("comment:1", "me", "my own note"),
            item("comment:2", "ana", "please rename"),
        ];
        let out = step(&watched(), &r, "me");
        let wake = out.wake.unwrap();
        let ids: Vec<_> = wake.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["comment:2"]);
        // Mine is seen: it never wakes later.
        assert_eq!(step(&out.record, &r, "me").wake, None);
        let mut only_mine = read("sha1", Vec::new());
        only_mine.items = vec![item("comment:9", "me", "again")];
        assert_eq!(step(&watched(), &only_mine, "me").wake, None);
    }

    #[test]
    fn cpr_turning_conflicted_wakes_once() {
        let mut r = read("sha1", Vec::new());
        r.conflict = true;
        let first = step(&watched(), &r, "me");
        assert!(first.wake.unwrap().conflict);
        assert_eq!(step(&first.record, &r, "me").wake, None);
        // It clears, then conflicts again: a new wake.
        let clear = step(&first.record, &read("sha1", Vec::new()), "me");
        assert_eq!(clear.wake, None);
        assert!(step(&clear.record, &r, "me").wake.unwrap().conflict);
    }

    #[test]
    fn cpr_several_findings_make_one_wake() {
        let mut r = read("sha1", vec![failed("build"), failed("test")]);
        r.conflict = true;
        r.items = vec![
            item("review:1", "ana", "no"),
            item("comment:2", "bob", "hm"),
        ];
        let wake = step(&watched(), &r, "me").wake.unwrap();
        assert_eq!(wake.failed.len(), 2);
        assert!(wake.conflict);
        assert_eq!(wake.items.len(), 2);
    }

    #[test]
    fn cpr_saved_baseline_wakes_for_items_after_it() {
        // A record saved by an earlier run, then reloaded: it holds what was seen.
        let mut saved = watched();
        saved.seen_items = vec!["comment:1".into()];
        saved.seen_failed = vec!["sha1/build".into()];
        let saved: PullRequest =
            serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let mut r = read("sha1", vec![failed("build")]);
        r.items = vec![
            item("comment:1", "ana", "old"),
            item("comment:2", "ana", "new"),
        ];
        let wake = step(&saved, &r, "me").wake.unwrap();
        let ids: Vec<_> = wake.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["comment:2"]);
        assert!(wake.failed.is_empty());
    }

    /// The watched record after `n` comment-only wakes.
    fn after_comment_wakes(n: u32) -> PullRequest {
        let mut record = watched();
        for i in 0..n {
            let mut r = read("sha1", Vec::new());
            r.items = vec![item(&format!("comment:{i}"), "ana", "hm")];
            record = step(&record, &r, "me").record;
        }
        record
    }

    #[test]
    fn cpr_merged_or_closed_stops_and_settles() {
        for state in [PrState::Merged, PrState::Closed] {
            let mut r = read("sha1", Vec::new());
            r.state = state;
            r.items = vec![item("comment:1", "ana", "late")];
            let mut record = watched();
            record.held = Some("wai: held".into());
            let out = step(&record, &r, "me");
            assert_eq!(out.settle, Some(state));
            assert!(out.stop && !out.record.watching);
            assert_eq!(out.record.state, state);
            assert_eq!(out.record.stopped, None);
            assert_eq!(out.wake, None);
            assert_eq!(out.record.held, None);
        }
        let open = step(&watched(), &read("sha1", Vec::new()), "me");
        assert_eq!((open.settle, open.stop), (None, false));
        assert!(open.record.watching);
    }

    #[test]
    fn cpr_ten_comment_only_wakes_stop_the_watch() {
        let nine = after_comment_wakes(9);
        assert_eq!(nine.comment_wakes, 9);
        assert!(nine.watching && nine.stopped.is_none());
        let mut r = read("sha1", Vec::new());
        r.items = vec![item("comment:last", "ana", "again")];
        let tenth = step(&nine, &r, "me");
        assert!(tenth.wake.is_some());
        assert!(tenth.stop && !tenth.record.watching);
        assert_eq!(
            tenth.record.stopped.as_deref(),
            Some("Stopped after 10 wakes from comments alone")
        );
    }

    #[test]
    fn cpr_failed_check_conflict_or_new_head_resets_the_count() {
        let nine = after_comment_wakes(9);
        let mut failed_check = read("sha1", vec![failed("build")]);
        let out = step(&nine, &failed_check, "me");
        assert_eq!(out.record.comment_wakes, 0);
        assert!(!out.stop);

        let mut conflict = read("sha1", Vec::new());
        conflict.conflict = true;
        assert_eq!(step(&nine, &conflict, "me").record.comment_wakes, 0);

        // A new head with a comment: the count starts again from this wake.
        failed_check.head_sha = "sha2".into();
        failed_check.checks.clear();
        failed_check.items = vec![item("comment:new", "ana", "hm")];
        let out = step(&nine, &failed_check, "me");
        assert_eq!(out.record.comment_wakes, 1);
        assert!(!out.stop);
    }

    #[test]
    fn cpr_eight_failed_reads_stop_with_the_error() {
        let mut record = watched();
        for i in 1..=7 {
            let out = step_failed(&record, "network down\nsecond line");
            assert!(!out.stop, "read {i}");
            record = out.record;
        }
        assert_eq!(record.failures, 7);
        // A good read in between starts the count again.
        let good = step(&record, &read("sha1", Vec::new()), "me").record;
        assert_eq!(good.failures, 0);
        let out = step_failed(&record, "\nHTTP 502: bad gateway\nsecond line");
        assert!(out.stop && !out.record.watching);
        assert_eq!(out.record.stopped.as_deref(), Some("HTTP 502: bad gateway"));
        assert_eq!(out.wake, None);
    }

    #[test]
    fn cpr_no_running_check_ends_until_checks() {
        let mut record = watched();
        record.until_checks = true;
        let running = read("sha1", vec![c("a", CheckStatus::Running, Some(1), None)]);
        let out = step(&record, &running, "me");
        assert!(out.record.until_checks && !out.snooze_ended);
        let done = read("sha1", vec![c("a", CheckStatus::Passed, Some(1), Some(2))]);
        let out = step(&out.record, &done, "me");
        assert!(!out.record.until_checks && out.snooze_ended);
        // Not snoozed: nothing to end.
        assert!(!step(&watched(), &done, "me").snooze_ended);
    }

    #[test]
    fn cpr_stop_ends_until_checks() {
        let mut record = watched();
        record.until_checks = true;
        record.failures = 7;
        let out = step_failed(&record, "boom");
        assert!(out.stop && out.snooze_ended && !out.record.until_checks);

        let mut merged = read("sha1", vec![c("a", CheckStatus::Running, Some(1), None)]);
        merged.state = PrState::Merged;
        let out = step(&record, &merged, "me");
        assert!(out.stop && out.snooze_ended && !out.record.until_checks);

        let mut comments = after_comment_wakes(9);
        comments.until_checks = true;
        let mut r = read("sha1", vec![c("a", CheckStatus::Running, Some(1), None)]);
        r.items = vec![item("comment:last", "ana", "again")];
        let out = step(&comments, &r, "me");
        assert!(out.stop && out.snooze_ended);
    }

    #[test]
    fn cpr_start_watching_takes_a_new_baseline() {
        let mut stopped = after_comment_wakes(3);
        stopped.watching = false;
        stopped.stopped = Some("Stopped after 10 wakes from comments alone".into());
        stopped.failures = 5;
        stopped.held = Some("wai: old".into());
        let record = restart(&stopped);
        assert!(record.watching && !record.baselined);
        assert_eq!(
            (record.stopped, record.failures, record.comment_wakes),
            (None, 0, 0)
        );
        assert_eq!(record.held, None);
        assert_eq!(record.number, 12);
        // The read after Start Watching wakes nothing, though it holds a failed check and a comment.
        let mut r = read("sha2", vec![failed("build")]);
        r.items = vec![item("comment:99", "ana", "hm")];
        let record = restart(&stopped);
        let out = step(&record, &r, "me");
        assert_eq!(out.wake, None);
        assert_eq!(step(&out.record, &r, "me").wake, None);
    }

    fn wake_pr() -> PullRequest {
        PullRequest {
            number: 12,
            url: "https://github.com/o/r/pull/12".into(),
            head: "feat/retry".into(),
            base: "main".into(),
            ..Default::default()
        }
    }

    fn full_wake() -> Wake {
        let mut ana = item("review:1", "ana", "Rename this\nand that");
        ana.changes = true;
        let mut bob = item("line:2", "bob", "typo");
        (bob.file, bob.line) = (Some("src/a.rs".into()), Some(9));
        Wake {
            failed: vec![
                c("build", CheckStatus::Failed, Some(100), Some(287)),
                c("lint", CheckStatus::Failed, None, None),
            ],
            passed: 3,
            conflict: true,
            items: vec![ana, bob],
        }
    }

    #[test]
    fn cpr_wake_message_holds_number_url_items_and_instruction() {
        let msg = wake_message(&full_wake(), &wake_pr());
        assert_eq!(
            msg.lines().next(),
            Some("wai: Checks failed on #12, Conflict on #12, New review on #12")
        );
        assert!(msg.contains("https://github.com/o/r/pull/12"));
        assert!(msg.contains("- build (3m 7s)\n- lint\n3 other checks passed"));
        assert!(msg.contains("feat/retry conflicts with main. Bring main into this branch"));
        assert!(msg.contains("- ana requested changes: Rename this\n  and that"));
        assert!(msg.contains("- bob (src/a.rs:9): typo"));
        assert!(msg.contains("Fix only what this branch caused"));
        assert!(msg.contains("answer instead"));
        assert!(msg.ends_with("Do not commit or push."));
    }

    #[test]
    fn cpr_wake_message_cuts_comments_at_500_and_10_items() {
        let long = "x".repeat(600);
        let wake = Wake {
            items: (0..12)
                .map(|i| item(&format!("c:{i}"), "ana", &long))
                .collect(),
            ..Default::default()
        };
        let msg = wake_message(&wake, &wake_pr());
        let cut = format!("{}…", "x".repeat(500));
        assert_eq!(msg.matches(&cut).count(), 10);
        assert!(!msg.contains(&"x".repeat(501)));
        assert_eq!(msg.matches("\n- ana").count(), 10);
        assert!(msg.contains("Read the rest with `gh pr view 12 --comments`"));
        let few = Wake {
            items: vec![item("c:1", "ana", "short")],
            ..Default::default()
        };
        assert!(!wake_message(&few, &wake_pr()).contains("Read the rest"));
    }

    #[test]
    fn cpr_wake_message_parses_back_into_the_event_row() {
        let row = parse_wake(&wake_message(&full_wake(), &wake_pr())).unwrap();
        assert_eq!(row.title, "Checks failed on #12");
        assert_eq!(row.meta, "2 failed");
        assert_eq!(
            row.items,
            [
                "build (3m 7s)",
                "lint",
                "3 other checks passed",
                "ana requested changes: Rename this",
                "bob (src/a.rs:9): typo",
            ]
        );
    }

    #[test]
    fn cpr_event_row_title_picks_checks_then_conflict_then_review() {
        let pr = wake_pr();
        let both = Wake {
            conflict: true,
            items: vec![item("c:1", "ana", "hm"), item("c:2", "bob", "hm")],
            ..Default::default()
        };
        let row = parse_wake(&wake_message(&both, &pr)).unwrap();
        assert_eq!(
            (row.title.as_str(), row.meta.as_str()),
            ("Conflict on #12", "")
        );
        let review = Wake {
            items: vec![item("c:1", "ana", "hm"), item("c:2", "bob", "hm")],
            ..Default::default()
        };
        let row = parse_wake(&wake_message(&review, &pr)).unwrap();
        assert_eq!(
            (row.title.as_str(), row.meta.as_str()),
            ("New review on #12", "2 new")
        );
        let checks = Wake {
            failed: vec![c("build", CheckStatus::Failed, None, None)],
            ..Default::default()
        };
        assert_eq!(
            parse_wake(&wake_message(&checks, &pr)).unwrap().title,
            "Checks failed on #12"
        );
    }

    #[test]
    fn cpr_ordinary_text_is_not_an_event_row() {
        assert_eq!(parse_wake("Please fix the build"), None);
        assert_eq!(parse_wake("wai: hello there"), None);
        assert_eq!(parse_wake("Checks failed on #12"), None);
        assert_eq!(parse_wake(""), None);
    }

    fn open_pr(checks: Vec<Check>) -> PullRequest {
        PullRequest {
            number: 12,
            checks,
            ..Default::default()
        }
    }

    #[test]
    fn cpr_row_tag_reads_hash_number() {
        let shown = row(&open_pr(Vec::new()));
        assert_eq!(shown.tag, "#12");
        assert_eq!(shown.tone, Tone::Grey);
        assert!(!shown.merged_icon);
    }

    #[test]
    fn cpr_row_tag_red_on_failed_conflict_or_changes_requested() {
        let failed_check = open_pr(vec![failed("build")]);
        assert_eq!(row(&failed_check).tone, Tone::Red);
        let mut conflict = open_pr(Vec::new());
        conflict.conflict = true;
        assert_eq!(row(&conflict).tone, Tone::Red);
        let mut changes = open_pr(Vec::new());
        changes.review = PrReview::ChangesRequested { by: "ana".into() };
        assert_eq!(row(&changes).tone, Tone::Red);
        let running = open_pr(vec![c("a", CheckStatus::Running, Some(1), None)]);
        assert_eq!(row(&running).tone, Tone::Grey);
    }

    #[test]
    fn cpr_row_tag_green_with_merge_icon_when_merged() {
        let mut p = open_pr(vec![failed("build")]);
        p.state = PrState::Merged;
        let shown = row(&p);
        assert_eq!((shown.tone, shown.merged_icon), (Tone::Green, true));
        assert_eq!(shown.tag, "#12");
        p.state = PrState::Closed;
        let shown = row(&p);
        assert_eq!((shown.tone, shown.merged_icon), (Tone::Grey, false));
    }

    #[test]
    fn cpr_row_subtitle_picks_the_first_that_applies() {
        let mut p = open_pr(vec![
            failed("build"),
            c("a", CheckStatus::Running, Some(1), None),
        ]);
        p.conflict = true;
        p.review = PrReview::ChangesRequested { by: "ana".into() };
        assert_eq!(row(&p).subtitle, "Conflict on #12");
        p.conflict = false;
        assert_eq!(row(&p).subtitle, "Checks failed on #12");
        p.checks = vec![c("a", CheckStatus::Running, Some(1), None)];
        assert_eq!(row(&p).subtitle, "Changes requested on #12");
        p.review = PrReview::None;
        assert_eq!(row(&p).subtitle, "Checks running on #12");
        p.checks = vec![c("a", CheckStatus::Passed, Some(1), Some(2))];
        assert_eq!(row(&p).subtitle, "Waiting on review");
        p.checks.clear();
        assert_eq!(row(&p).subtitle, "Waiting on review");
    }

    #[test]
    fn cpr_row_subtitle_merged_and_closed() {
        let mut p = open_pr(Vec::new());
        p.state = PrState::Merged;
        assert_eq!(row(&p).subtitle, "Merged in #12");
        p.state = PrState::Closed;
        assert_eq!(row(&p).subtitle, "Closed #12");
    }

    #[test]
    fn cpr_row_subtitle_until_checks_finish() {
        let mut p = open_pr(vec![c("a", CheckStatus::Running, Some(1), None)]);
        p.until_checks = true;
        assert_eq!(row(&p).subtitle, "Until checks finish on #12");
        p.conflict = true;
        assert_eq!(row(&p).subtitle, "Until checks finish on #12");
        assert_eq!(row(&p).tone, Tone::Red);
    }

    /// A fake `gh` in `dir`: it answers from `<key>.out`, `<key>.err` and `<key>.code` files the
    /// test writes with `answer` (key `pr_create`, `pr_view`, `api_user`, `repo_view` or `api`), and logs each
    /// call's arguments, `GH_PROMPT_DISABLED` and the size of its stdin; the last stdin is kept
    /// in `stdin`.
    #[cfg(unix)]
    pub(crate) fn fake_gh(dir: &Path) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let path = dir.join("gh");
        let script = format!(
            "#!/bin/sh\nd='{d}'\nbody=$(cat)\necho \"$* [$GH_PROMPT_DISABLED] stdin=${{#body}}\" >> \"$d/log\"\n\
             printf %s \"$body\" > \"$d/stdin\"\n\
             if [ -f \"$d/delay\" ]; then echo s >> \"$d/span\"; sleep $(cat \"$d/delay\"); echo e >> \"$d/span\"; fi\n\
             case \"$1 $2\" in \"pr create\") k=pr_create;; \"pr view\") k=pr_view;; \"api user\") k=api_user;; \"repo view\") k=repo_view;; *) k=api;; esac\n\
             [ -f \"$d/$k.err\" ] && cat \"$d/$k.err\" >&2\n[ -f \"$d/$k.out\" ] && cat \"$d/$k.out\"\n\
             [ -f \"$d/$k.code\" ] && exit $(cat \"$d/$k.code\")\nexit 0\n",
            d = dir.display()
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// What the fake `gh` prints for `key`, and its exit code.
    #[cfg(unix)]
    pub(crate) fn answer(dir: &Path, key: &str, out: &str, err: &str, code: i32) {
        std::fs::write(dir.join(format!("{key}.out")), out).unwrap();
        std::fs::write(dir.join(format!("{key}.err")), err).unwrap();
        std::fs::write(dir.join(format!("{key}.code")), code.to_string()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn r06_repo_name_reads_name_with_owner() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "repo_view", "Guilbritto/wai\n", "", 0);
        assert_eq!(repo_name(&gh, tmp.path()), Ok("Guilbritto/wai".to_string()));
        assert_eq!(
            gh_log(tmp.path()).lines().next(),
            Some("repo view --json nameWithOwner -q .nameWithOwner [1] stdin=0")
        );
        answer(tmp.path(), "repo_view", "", "no git remotes found\n", 1);
        assert!(repo_name(&gh, tmp.path()).is_err());
    }

    #[test]
    fn r06_pr_ref_reads_a_number_or_url() {
        assert_eq!(parse_ref("41"), Some((None, 41)));
        assert_eq!(parse_ref("#41"), Some((None, 41)));
        assert_eq!(
            parse_ref("https://github.com/o/r/pull/41"),
            Some((Some("o/r".to_string()), 41))
        );
        for tail in ["/", "/files", "/commits?w=1", "#issuecomment-7"] {
            assert_eq!(
                parse_ref(&format!("https://github.com/o/r/pull/41{tail}")),
                Some((Some("o/r".to_string()), 41)),
                "{tail}"
            );
        }
        assert_eq!(parse_ref("https://github.com/o/r/issues/41"), None);
        assert_eq!(parse_ref("the pull request"), None);
        assert_eq!(parse_ref(""), None);
    }

    #[cfg(unix)]
    fn gh_log(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("log")).unwrap_or_default()
    }

    #[cfg(unix)]
    #[test]
    fn cpr_create_passes_base_title_and_body_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(
            tmp.path(),
            "pr_create",
            "https://github.com/o/r/pull/42\n",
            "",
            0,
        );
        let link = create(
            &gh,
            tmp.path(),
            "main",
            Some(("Retry the updater", "It retries.\nThree times.")),
        )
        .unwrap();
        assert_eq!(
            link,
            Link {
                number: 42,
                url: "https://github.com/o/r/pull/42".into(),
                title: "Retry the updater".into()
            }
        );
        let log = gh_log(tmp.path());
        assert_eq!(
            log.lines().next(),
            Some("pr create --base main --title Retry the updater --body-file - [1] stdin=24")
        );
        assert!(!log.contains("--draft"));
        let body = std::fs::read_to_string(tmp.path().join("stdin")).unwrap();
        assert_eq!(body, "It retries.\nThree times.");
    }

    #[cfg(unix)]
    #[test]
    fn cpr_create_without_text_uses_fill() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(
            tmp.path(),
            "pr_create",
            "Creating pull request\nhttps://github.com/o/r/pull/8\n",
            "",
            0,
        );
        let link = create(&gh, tmp.path(), "develop", None).unwrap();
        assert_eq!((link.number, link.title.as_str()), (8, ""));
        assert_eq!(
            gh_log(tmp.path()).trim(),
            "pr create --base develop --fill [1] stdin=0"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cpr_create_links_an_existing_pr() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        let err = "a pull request for branch \"feat/x\" into branch \"main\" already exists:\nhttps://github.com/o/r/pull/7\n";
        answer(tmp.path(), "pr_create", "", err, 1);
        answer(
            tmp.path(),
            "pr_view",
            r#"{"number":7,"url":"https://github.com/o/r/pull/7","title":"Existing"}"#,
            "",
            0,
        );
        let link = create(&gh, tmp.path(), "main", Some(("New", "body"))).unwrap();
        assert_eq!(
            link,
            Link {
                number: 7,
                url: "https://github.com/o/r/pull/7".into(),
                title: "Existing".into()
            }
        );
        assert!(gh_log(tmp.path()).contains("pr view --json number,url,title"));
        // Any other failure reports its first line and links nothing.
        answer(
            tmp.path(),
            "pr_create",
            "",
            "\nGraphQL: no commits between main and feat/x\nmore\n",
            1,
        );
        let err = create(&gh, tmp.path(), "main", None).unwrap_err();
        assert_eq!(err, "GraphQL: no commits between main and feat/x");
    }

    #[cfg(unix)]
    #[test]
    fn cpr_read_combines_view_and_review_comments() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(
            tmp.path(),
            "pr_view",
            &view(json!({"state": "MERGED"})),
            "",
            0,
        );
        answer(
            tmp.path(),
            "api",
            r#"[{"id":77,"user":{"login":"eve"},"body":"rename","path":"src/a.rs","line":9}]"#,
            "",
            0,
        );
        let got = super::read(&gh, tmp.path(), 12).unwrap();
        assert_eq!((got.number, got.state), (12, PrState::Merged));
        assert_eq!(got.items.len(), 1);
        assert_eq!(got.items[0].file.as_deref(), Some("src/a.rs"));
        let log = gh_log(tmp.path());
        let calls: Vec<_> = log.lines().collect();
        assert_eq!(calls.len(), 2);
        assert!(calls[0].starts_with("pr view 12 --json number,url,title,state,"));
        assert!(calls[1].starts_with("api repos/{owner}/{repo}/pulls/12/comments "));
        // A failing half fails the read with its first line.
        answer(tmp.path(), "api", "", "HTTP 502: bad gateway\n", 1);
        assert_eq!(read_err(&gh, tmp.path()), "HTTP 502: bad gateway");
        answer(tmp.path(), "api_user", "ana\n", "", 0);
        assert_eq!(me(&gh, tmp.path()).unwrap(), "ana");
    }

    #[cfg(unix)]
    fn read_err(gh: &Path, dir: &Path) -> String {
        super::read(gh, dir, 12).unwrap_err()
    }

    #[cfg(unix)]
    #[test]
    fn cpr_gh_runs_without_a_prompt() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "api_user", "ana\n", "", 0);
        answer(tmp.path(), "pr_view", &view(json!({})), "", 0);
        answer(tmp.path(), "api", "[]", "", 0);
        me(&gh, tmp.path()).unwrap();
        super::read(&gh, tmp.path(), 12).unwrap();
        let log = gh_log(tmp.path());
        assert_eq!(log.lines().count(), 3);
        // GH_PROMPT_DISABLED=1 and an empty stdin on every call.
        assert!(log.lines().all(|l| l.ends_with("[1] stdin=0")), "{log}");
    }

    #[cfg(unix)]
    #[test]
    fn wt_merged_reads_one_gh_list() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(
            tmp.path(),
            "api",
            r#"[{"number":7,"headRefName":"wai/a","mergedAt":"2026-12-01T10:00:00Z"},
                {"number":9,"headRefName":"feat/b","mergedAt":"2026-12-02T00:00:01Z"}]"#,
            "",
            0,
        );
        let got = merged(&gh, tmp.path()).unwrap();
        assert_eq!(
            got,
            [
                MergedPr {
                    number: 7,
                    head: "wai/a".into(),
                    merged_at: 1_796_119_200
                },
                MergedPr {
                    number: 9,
                    head: "feat/b".into(),
                    merged_at: 1_796_169_601
                }
            ]
        );
        assert_eq!(
            gh_log(tmp.path()),
            "pr list --state merged --json number,headRefName,mergedAt --limit 200 [1] stdin=0\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn wt_merged_fails_when_gh_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let gh = fake_gh(tmp.path());
        answer(tmp.path(), "api", "", "gh: not logged in\nmore", 4);
        assert_eq!(merged(&gh, tmp.path()), Err("gh: not logged in".into()));
        let missing = tmp.path().join("no-gh");
        assert!(
            merged(&missing, tmp.path())
                .unwrap_err()
                .starts_with("Could not run gh")
        );
    }
}
