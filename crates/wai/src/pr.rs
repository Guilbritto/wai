//! A session's pull request: what `gh` reports, the lines the inspector and the row show, and the
//! rules of the watch. Everything here is a pure function of its arguments; wall-clock times come
//! in as `now` (Unix seconds).

// ponytail: Phases 3-4 build the rules before the section, the watch and the row use them; remove
// with Phases 5-8's wiring.
#![allow(dead_code)]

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
    /// Time since the first running check started.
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
            .map(|t| duration(now - t));
    } else if passed > 0 {
        line.summary = Some(format!("{passed} checks passed"));
    } else {
        line.summary = Some("No checks".into());
    }
    line
}

#[cfg(test)]
mod tests {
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
        assert_eq!(line.since.as_deref(), Some("2m 5s"));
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
}
