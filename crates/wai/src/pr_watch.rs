//! The pull requests of the open sessions: linking one, and keeping it watched.

use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::{Context, Entity, EntityId};
use wai_settings::{PrState, PullRequest};

use crate::chat::ChatSession;
use crate::source_control::SourceControl;
use crate::workspace::Workspace;

/// How often the loop looks for a read that is due.
const TICK: Duration = Duration::from_secs(10);
/// Ticks between two reads of one pull request: 2 minutes.
const EVERY: u64 = 12;

/// When each watched pull request is read next, counted in ticks of gpui's clock.
#[derive(Default)]
pub(crate) struct Watch {
    tick: u64,
    due: HashMap<EntityId, u64>,
    /// A `gh` read is running: reads go one at a time across all watches.
    reading: bool,
    /// The login `gh` is signed in as, asked once.
    me: Option<String>,
}

type Fetched = Result<(String, crate::pr::Read), String>;

impl Workspace {
    /// Every tick reads the next watched pull request that is due: the first within a tick of its
    /// link or of the launch, then every 2 minutes.
    pub(crate) fn watch_loop(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let alive = this.update(cx, |this, cx| {
                    this.pr_watch.tick += 1;
                    this.read_next(cx)
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn read_next(&mut self, cx: &mut Context<Self>) {
        let Some(gh) = self.gh.clone() else { return };
        if self.pr_watch.reading {
            return;
        }
        let tick = self.pr_watch.tick;
        let watched = |s: &&Entity<ChatSession>| {
            (s.read(cx).pr.as_ref()).is_some_and(|p| p.watching && p.state == PrState::Open)
        };
        let due = (self.sessions.iter().filter(watched))
            .find(|s| {
                self.pr_watch
                    .due
                    .get(&s.entity_id())
                    .is_none_or(|d| *d <= tick)
            })
            .cloned();
        let Some(session) = due else { return };
        let (number, root) = {
            let s = session.read(cx);
            let root = match &s.source_control {
                Some(sc) => sc.read(cx).root.clone(),
                None => s.cwd.clone(),
            };
            (s.pr.as_ref().map_or(0, |p| p.number), root)
        };
        self.pr_watch.reading = true;
        let me = self.pr_watch.me.clone();
        let fetch = cx.background_executor().spawn(async move {
            let me = match me {
                Some(me) => me,
                None => crate::pr::me(&gh, &root)?,
            };
            crate::pr::read(&gh, &root, number).map(|read| (me, read))
        });
        cx.spawn(async move |this, cx| {
            let fetched = fetch.await;
            this.update(cx, |this, cx| this.read_done(&session, fetched, cx))
                .ok();
        })
        .detach();
    }

    fn read_done(
        &mut self,
        session: &Entity<ChatSession>,
        fetched: Fetched,
        cx: &mut Context<Self>,
    ) {
        self.pr_watch.reading = false;
        let id = session.entity_id();
        self.pr_watch.due.insert(id, self.pr_watch.tick + EVERY);
        // Archived, or stopped by the user, while the read ran.
        let record = session.read(cx).pr.clone();
        if let (true, Some(record)) = (self.sessions.contains(session), record)
            && record.watching
        {
            let step = match fetched {
                Ok((me, read)) => {
                    self.pr_watch.me = Some(me.clone());
                    crate::pr::step(&record, &read, &me)
                }
                Err(e) => crate::pr::step_failed(&record, &e),
            };
            self.set_pr(session, Some(step.record), cx);
        }
        self.read_next(cx);
    }

    /// Links `pr` to the session whose Source Control is `sc`: the inspector shows it, the watch
    /// reads it, and the state file keeps it.
    pub(crate) fn link_pr(
        &mut self,
        sc: &Entity<SourceControl>,
        pr: PullRequest,
        cx: &mut Context<Self>,
    ) {
        let session = (self.sessions.iter())
            .find(|s| s.read(cx).source_control.as_ref() == Some(sc))
            .cloned();
        if let Some(session) = session {
            self.set_pr(&session, Some(pr), cx);
        }
    }

    /// Stop Watching stops the watch at once; Start Watching starts it again from a new baseline.
    pub(crate) fn toggle_watch(&mut self, session: &Entity<ChatSession>, cx: &mut Context<Self>) {
        let Some(pr) = session.read(cx).pr.clone() else {
            return;
        };
        let next = match pr.watching {
            true => PullRequest {
                watching: false,
                stopped: None,
                ..pr
            },
            false => crate::pr::restart(&pr),
        };
        self.set_pr(session, Some(next), cx);
    }

    /// Sets the session's pull request and saves the state.
    pub(crate) fn set_pr(
        &mut self,
        session: &Entity<ChatSession>,
        pr: Option<PullRequest>,
        cx: &mut Context<Self>,
    ) {
        session.update(cx, |s, cx| s.set_pr(pr, cx));
        self.save_state(cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use wai_settings::{AppState, PullRequest};

    #[cfg(unix)]
    use crate::workspace::Workspace;
    use crate::workspace::tests::{fake_settings, launch, open_at, pane_session, saved};

    #[gpui_kit::test]
    fn cpr_pr_link_survives_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0), saved("fake", "def", 1)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        let first = pane_session(&workspace, 0, cx);
        let pr = PullRequest {
            number: 42,
            url: "https://github.com/o/r/pull/42".into(),
            title: "Retry the updater".into(),
            head: "feat/x".into(),
            base: "main".into(),
            watching: true,
            baselined: true,
            seen_items: vec!["comment-9".into()],
            ..PullRequest::default()
        };
        workspace.update(cx, |w, cx| w.set_pr(&first, Some(pr.clone()), cx));
        let saved = AppState::load(&path).open_sessions;
        assert_eq!(saved[0].pr, Some(pr.clone()), "saved as it is linked");
        assert_eq!(saved[1].pr, None);

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        let first = pane_session(&workspace, 0, cx);
        let second = pane_session(&workspace, 1, cx);
        assert_eq!(first.read_with(cx, |s, _| s.pr.clone()), Some(pr));
        assert_eq!(second.read_with(cx, |s, _| s.pr.clone()), None);
    }

    /// The fake `gh` answering reads: an open PR with no checks, no comments, signed in as ana.
    #[cfg(unix)]
    pub(crate) fn watch_gh(dir: &std::path::Path) -> std::path::PathBuf {
        let gh = crate::pr::tests::fake_gh(dir);
        let view = r#"{"number":12,"url":"https://github.com/o/r/pull/12","title":"Retry","state":"OPEN","headRefName":"feat/x","baseRefName":"main","headRefOid":"abc","mergeable":"MERGEABLE","reviewDecision":"","statusCheckRollup":[],"reviews":[],"comments":[]}"#;
        crate::pr::tests::answer(dir, "pr_view", view, "", 0);
        crate::pr::tests::answer(dir, "api", "[]", "", 0);
        crate::pr::tests::answer(dir, "api_user", "ana\n", "", 0);
        gh
    }

    #[cfg(unix)]
    pub(crate) fn watched() -> PullRequest {
        PullRequest {
            number: 12,
            url: "https://github.com/o/r/pull/12".into(),
            title: "Retry".into(),
            head: "feat/x".into(),
            base: "main".into(),
            watching: true,
            baselined: true,
            ..PullRequest::default()
        }
    }

    /// The number of `gh pr view` reads so far.
    #[cfg(unix)]
    fn reads(dir: &std::path::Path) -> usize {
        let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
        log.lines().filter(|l| l.starts_with("pr view")).count()
    }

    /// Moves the fake clock by `secs`, then lets the real `gh` processes finish.
    #[cfg(unix)]
    pub(crate) fn advance(cx: &mut gpui_kit::VisualTestContext, secs: u64) {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(secs));
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            cx.run_until_parked();
        }
    }

    /// `n` sessions open, each with a watched pull request, and the fake `gh` in `dir`.
    #[cfg(unix)]
    fn watching<'a>(
        n: usize,
        dir: &std::path::Path,
        state: &std::path::Path,
        cx: &'a mut TestAppContext,
    ) -> (
        gpui_kit::Entity<Workspace>,
        Vec<gpui_kit::Entity<crate::chat::ChatSession>>,
        &'a mut gpui_kit::VisualTestContext,
    ) {
        cx.executor().allow_parking();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.to_path_buf()));
        let gh = watch_gh(dir);
        workspace.update(cx, |w, _| w.gh = Some(gh));
        launch(&workspace, cx);
        let sessions: Vec<_> = (0..n).map(|ix| pane_session(&workspace, ix, cx)).collect();
        (workspace, sessions, cx)
    }

    #[cfg(unix)]
    fn state_of(n: usize, dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("state.json");
        let open_sessions = (0..n)
            .map(|ix| saved("fake", &format!("id{ix}"), ix))
            .collect();
        AppState {
            open_sessions,
            ..AppState::default()
        }
        .save(&path)
        .unwrap();
        path
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_first_read_within_10s_then_every_2_minutes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(watched()), cx));
        advance(cx, 9);
        assert_eq!(reads(&dir), 0, "nothing before 10 s");
        advance(cx, 1);
        assert_eq!(reads(&dir), 1, "the first read at 10 s");
        advance(cx, 110);
        assert_eq!(reads(&dir), 1, "not before 2 minutes after it");
        advance(cx, 10);
        assert_eq!(reads(&dir), 2, "then every 2 minutes");
        let pr = sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap());
        assert_eq!(pr.head_sha, "abc", "the read's answer is on the record");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_reads_run_one_at_a_time(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(2, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(2, &dir, &state, cx);
        std::fs::write(dir.join("delay"), "0.5").unwrap();
        for s in &sessions {
            workspace.update(cx, |w, cx| w.set_pr(s, Some(watched()), cx));
        }
        advance(cx, 10);
        for _ in 0..40 {
            if reads(&dir) == 2 {
                break;
            }
            advance(cx, 0);
        }
        assert_eq!(reads(&dir), 2, "both are read");
        let span = std::fs::read_to_string(dir.join("span")).unwrap();
        assert!(
            !span.contains("ss"),
            "a read started inside another: {span}"
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_watch_resumes_after_relaunch(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, path) = (tmp.path().join("gh"), tmp.path().join("state.json"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut one = saved("fake", "id0", 0);
        one.pr = Some(watched());
        AppState {
            open_sessions: vec![one],
            ..AppState::default()
        }
        .save(&path)
        .unwrap();
        let (_workspace, sessions, cx) = watching(1, &dir, &path, cx);
        let pr = sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap());
        assert!(pr.watching && pr.baselined, "restored with its baseline");
        assert_eq!(reads(&dir), 0);
        advance(cx, 10);
        assert_eq!(reads(&dir), 1, "read 10 s after the launch");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_archive_stops_the_watch(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(watched()), cx));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.end_session(&sessions[0], window, cx))
        });
        advance(cx, 130);
        assert_eq!(reads(&dir), 0, "an archived session is not read");
    }
}
