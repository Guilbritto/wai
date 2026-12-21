//! The pull requests of the open sessions: linking one, and keeping it watched.

use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::{Context, Entity, EntityId, Window};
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
    /// What extensions were last told of each session's pull request (`event/session_pr`).
    pub(crate) told: HashMap<EntityId, serde_json::Value>,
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
            let mut next = step.record;
            if let Some(wake) = &step.wake {
                next.held = Some(crate::pr::wake_message(wake, &next));
            }
            next.settling |= step.settle.is_some();
            if step.snooze_ended || step.wake.is_some() {
                self.wake(session, cx);
            }
            self.set_pr(session, Some(next), cx);
        }
        let session = session.clone();
        cx.spawn(async move |this, cx| {
            let Ok(window) = this.read_with(cx, |this, _| this.window) else {
                return;
            };
            window
                .update(cx, |_, window, cx| {
                    this.update(cx, |this, cx| this.after_read(&session, window, cx))
                })
                .ok();
        })
        .detach();
        self.read_next(cx);
    }

    /// What a read leaves to do once the window is at hand: a held wake and a settled pull request.
    fn after_read(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.send_held(session, window, cx);
        self.settle(session, window, cx);
    }

    /// A merged or closed pull request moves its session to Done, at once or at the turn end when
    /// it works or waits on the user. Once: Undo or a new message is not undone by the next turn.
    pub(crate) fn settle(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pr = session.read(cx).pr.clone().filter(|p| p.settling);
        let Some(pr) = pr else { return };
        if self.sessions.contains(session) && Self::can_be_done(session.read(cx)) {
            let pr = PullRequest {
                settling: false,
                ..pr
            };
            self.set_pr(session, Some(pr), cx);
            self.mark_done(session, window, cx);
        }
    }

    /// Sends the wake the record holds as soon as the session can take a prompt (idle; an
    /// unloaded one loads first). Until then it stays held: the next turn end or read tries again.
    pub(crate) fn send_held(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let idle = session.read(cx).model.state == crate::chat::TurnState::Idle;
        let held = (idle && self.sessions.contains(session))
            .then(|| session.read(cx).pr.clone())
            .flatten();
        let Some(mut pr) = held else { return };
        let Some(text) = pr.held.clone() else { return };
        if session.update(cx, |s, cx| s.prompt_text(&text, window, cx)) {
            pr.held = None;
            self.set_pr(session, Some(pr), cx);
        }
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
        let until_checks = pr.until_checks;
        let next = match pr.watching {
            true => PullRequest {
                watching: false,
                stopped: None,
                until_checks: false,
                ..pr
            },
            false => crate::pr::restart(&pr),
        };
        self.set_pr(session, Some(next), cx);
        if until_checks {
            self.wake(session, cx);
        }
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
        for s in &sessions {
            workspace.update(cx, |w, cx| w.set_pr(s, Some(watched()), cx));
        }
        // gpui's test executor runs a read to its end inside one step, so a read in flight is set
        // by hand: the ticks that land meanwhile start none.
        workspace.update(cx, |w, _| w.pr_watch.reading = true);
        advance(cx, 20);
        assert_eq!(reads(&dir), 0, "no read starts while one runs");
        workspace.update(cx, |w, _| w.pr_watch.reading = false);
        advance(cx, 10);
        assert_eq!(reads(&dir), 2, "then both, the second as the first ends");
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

    /// The fake `gh` now answers with `test` failed on head "abc".
    #[cfg(unix)]
    fn failing(dir: &std::path::Path) {
        let view = r#"{"number":12,"url":"https://github.com/o/r/pull/12","title":"Retry","state":"OPEN","headRefName":"feat/x","baseRefName":"main","headRefOid":"abc","mergeable":"MERGEABLE","reviewDecision":"","statusCheckRollup":[{"__typename":"CheckRun","name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-20T10:00:00Z","completedAt":"2026-12-20T10:01:00Z","detailsUrl":"https://x/t"}],"reviews":[],"comments":[]}"#;
        crate::pr::tests::answer(dir, "pr_view", view, "", 0);
    }

    #[cfg(unix)]
    fn at_head() -> PullRequest {
        PullRequest {
            head_sha: "abc".into(),
            ..watched()
        }
    }

    /// The prompts the session shows as the user's that are wai's wake messages.
    #[cfg(unix)]
    fn wakes(
        session: &gpui_kit::Entity<crate::chat::ChatSession>,
        cx: &gpui_kit::VisualTestContext,
    ) -> usize {
        session.read_with(cx, |s, _| {
            (s.model.items.iter())
                .filter(|i| matches!(i, crate::chat::ChatItem::User { text } if text.contains("Checks failed on #12")))
                .count()
        })
    }

    /// Waits for the fake agent, a real process, to take the prompt.
    #[cfg(unix)]
    fn wait_wakes(
        session: &gpui_kit::Entity<crate::chat::ChatSession>,
        n: usize,
        cx: &mut gpui_kit::VisualTestContext,
    ) {
        crate::workspace::tests::wait_until(cx, "the wake", |cx| wakes(session, cx) >= n);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_failed_check_wakes_the_agent_once(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        failing(&dir);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        wait_wakes(&sessions[0], 1, cx);
        advance(cx, 130);
        advance(cx, 130);
        assert_eq!(reads(&dir), 3, "read again");
        assert_eq!(wakes(&sessions[0], cx), 1, "the same failure wakes once");
        let pr = sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap());
        assert_eq!(pr.held, None);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_wake_waits_for_the_turn_to_end(cx: &mut TestAppContext) {
        use crate::chat::TurnState;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        failing(&dir);
        crate::workspace::tests::wait_until(cx, "the load", |cx| {
            sessions[0].read_with(cx, |s, _| !s.unloaded && s.can_send_comments())
        });
        sessions[0].update(cx, |s, _| s.model.state = TurnState::Working);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        let pr = sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap());
        assert!(pr.held.is_some_and(|h| h.contains("Checks failed on #12")));
        assert_eq!(wakes(&sessions[0], cx), 0, "not during the turn");
        sessions[0].update(cx, |s, cx| {
            s.handle_turn_ended(&wai_agent::StopReason::EndTurn, cx)
        });
        wait_wakes(&sessions[0], 1, cx);
        let pr = sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap());
        assert_eq!(pr.held, None, "sent at the turn end");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_wake_loads_an_unloaded_session(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        failing(&dir);
        sessions[0].update(cx, |s, _| s.unloaded = true);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        wait_wakes(&sessions[0], 1, cx);
        assert!(sessions[0].read_with(cx, |s, _| !s.unloaded), "it loaded");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_archived_session_with_a_held_wake_sends_nothing(cx: &mut TestAppContext) {
        use crate::chat::TurnState;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        failing(&dir);
        crate::workspace::tests::wait_until(cx, "the load", |cx| {
            sessions[0].read_with(cx, |s, _| !s.unloaded && s.can_send_comments())
        });
        sessions[0].update(cx, |s, _| s.model.state = TurnState::Working);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        assert!(sessions[0].read_with(cx, |s, _| s.pr.as_ref().unwrap().held.is_some()));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.end_session(&sessions[0], window, cx))
        });
        sessions[0].update(cx, |s, cx| {
            s.handle_turn_ended(&wai_agent::StopReason::EndTurn, cx)
        });
        advance(cx, 130);
        assert_eq!(
            wakes(&sessions[0], cx),
            0,
            "nothing goes to an archived session"
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_wake_returns_snoozed_or_done_to_active(cx: &mut TestAppContext) {
        use crate::lifecycle::Lifecycle;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(2, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(2, &dir, &state, cx);
        failing(&dir);
        let far = crate::lifecycle::unix_now() + 86_400;
        let sleeps = [Lifecycle::Snoozed { until: far, at: 0 }, Lifecycle::Done];
        for (s, l) in sessions.iter().zip(sleeps) {
            s.update(cx, |s, cx| s.set_lifecycle(l, cx));
            workspace.update(cx, |w, cx| w.set_pr(s, Some(at_head()), cx));
        }
        advance(cx, 10);
        advance(cx, 10);
        for s in &sessions {
            wait_wakes(s, 1, cx);
            let l = s.read_with(cx, |s, _| s.model.lifecycle);
            assert_eq!(l, Lifecycle::Active);
        }
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_missed_items_wake_at_the_first_read_after_relaunch(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, path) = (tmp.path().join("gh"), tmp.path().join("state.json"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut one = saved("fake", "id0", 0);
        one.pr = Some(at_head());
        AppState {
            open_sessions: vec![one],
            ..AppState::default()
        }
        .save(&path)
        .unwrap();
        // While wai was closed the check failed.
        let (_workspace, sessions, cx) = watching(1, &dir, &path, cx);
        failing(&dir);
        assert_eq!(wakes(&sessions[0], cx), 0);
        advance(cx, 10);
        wait_wakes(&sessions[0], 1, cx);
        assert_eq!(reads(&dir), 1, "at the first read");
    }

    /// The fake `gh` now answers with `test` still running on head "abc".
    #[cfg(unix)]
    fn running(dir: &std::path::Path) {
        let view = r#"{"number":12,"url":"https://github.com/o/r/pull/12","title":"Retry","state":"OPEN","headRefName":"feat/x","baseRefName":"main","headRefOid":"abc","mergeable":"MERGEABLE","reviewDecision":"","statusCheckRollup":[{"__typename":"CheckRun","name":"test","status":"IN_PROGRESS","conclusion":"","startedAt":"2026-12-20T10:00:00Z","completedAt":"","detailsUrl":"https://x/t"}],"reviews":[],"comments":[]}"#;
        crate::pr::tests::answer(dir, "pr_view", view, "", 0);
    }

    /// A session snoozed until checks finish on a watched pull request.
    #[cfg(unix)]
    fn snooze_on_checks(
        workspace: &gpui_kit::Entity<Workspace>,
        session: &gpui_kit::Entity<crate::chat::ChatSession>,
        cx: &mut gpui_kit::VisualTestContext,
    ) {
        let pr = PullRequest {
            checks: vec![wai_settings::Check {
                name: "test".into(),
                status: wai_settings::CheckStatus::Running,
                started: None,
                finished: None,
                link: String::new(),
            }],
            ..at_head()
        };
        workspace.update(cx, |w, cx| w.set_pr(session, Some(pr), cx));
        workspace.update(cx, |w, cx| w.snooze_until_checks(session, cx));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_until_checks_ends_when_checks_finish(cx: &mut TestAppContext) {
        use crate::lifecycle::Lifecycle;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        running(&dir);
        snooze_on_checks(&workspace, &sessions[0], cx);
        advance(cx, 10);
        let l = sessions[0].read_with(cx, |s, _| s.model.lifecycle);
        assert!(matches!(l, Lifecycle::Snoozed { .. }), "a check still runs");
        // The check finished.
        let _ = watch_gh(&dir);
        advance(cx, 130);
        let (l, pr) = sessions[0].read_with(cx, |s, _| (s.model.lifecycle, s.pr.clone().unwrap()));
        assert_eq!(l, Lifecycle::Active);
        assert!(!pr.until_checks && pr.watching);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_stopping_the_watch_ends_until_checks(cx: &mut TestAppContext) {
        use crate::lifecycle::Lifecycle;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &state, cx);
        running(&dir);
        snooze_on_checks(&workspace, &sessions[0], cx);
        workspace.update(cx, |w, cx| w.toggle_watch(&sessions[0], cx));
        let (l, pr) = sessions[0].read_with(cx, |s, _| (s.model.lifecycle, s.pr.clone().unwrap()));
        assert_eq!(l, Lifecycle::Active);
        assert!(!pr.until_checks && !pr.watching);
    }

    /// The fake `gh` now answers that the pull request is `state` ("MERGED" or "CLOSED").
    #[cfg(unix)]
    fn settled(dir: &std::path::Path, state: &str) {
        let view = format!(
            r#"{{"number":12,"url":"https://github.com/o/r/pull/12","title":"Retry","state":"{state}","headRefName":"feat/x","baseRefName":"main","headRefOid":"abc","mergeable":"UNKNOWN","reviewDecision":"","statusCheckRollup":[],"reviews":[],"comments":[]}}"#
        );
        crate::pr::tests::answer(dir, "pr_view", &view, "", 0);
    }

    #[cfg(unix)]
    fn settle_case(state: &str, subtitle: &str, cx: &mut TestAppContext) {
        use crate::lifecycle::Lifecycle;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, path) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &path, cx);
        settled(&dir, state);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        let (lifecycle, pr) =
            sessions[0].read_with(cx, |s, _| (s.model.lifecycle, s.pr.clone().unwrap()));
        assert_eq!(lifecycle, Lifecycle::Done);
        assert!(!pr.watching, "the watch stopped");
        assert_eq!(crate::pr::row(&pr).subtitle, subtitle);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_merge_marks_done_with_merged_in(cx: &mut TestAppContext) {
        settle_case("MERGED", "Merged in #12", cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_close_marks_done_with_closed(cx: &mut TestAppContext) {
        settle_case("CLOSED", "Closed #12", cx);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_merge_during_a_turn_waits_for_it(cx: &mut TestAppContext) {
        use crate::chat::TurnState;
        use crate::lifecycle::Lifecycle;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, path) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &path, cx);
        settled(&dir, "MERGED");
        crate::workspace::tests::wait_until(cx, "the load", |cx| {
            sessions[0].read_with(cx, |s, _| !s.unloaded && s.can_send_comments())
        });
        sessions[0].update(cx, |s, _| s.model.state = TurnState::Working);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        let lifecycle =
            |cx: &gpui_kit::VisualTestContext| sessions[0].read_with(cx, |s, _| s.model.lifecycle);
        assert_ne!(lifecycle(cx), Lifecycle::Done, "not during the turn");
        assert_eq!(
            sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap().state),
            wai_settings::PrState::Merged
        );
        sessions[0].update(cx, |s, cx| {
            s.handle_turn_ended(&wai_agent::StopReason::EndTurn, cx)
        });
        assert_eq!(lifecycle(cx), Lifecycle::Done, "done when the turn ends");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_merge_during_a_turn_settles_after_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        use crate::chat::TurnState;
        use crate::lifecycle::Lifecycle;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, path) = (tmp.path().join("gh"), state_of(1, tmp.path()));
        std::fs::create_dir_all(&dir).unwrap();
        let (workspace, sessions, cx) = watching(1, &dir, &path, cx);
        settled(&dir, "MERGED");
        crate::workspace::tests::wait_until(cx, "the load", |cx| {
            sessions[0].read_with(cx, |s, _| !s.unloaded && s.can_send_comments())
        });
        sessions[0].update(cx, |s, _| s.model.state = TurnState::Working);
        workspace.update(cx, |w, cx| w.set_pr(&sessions[0], Some(at_head()), cx));
        advance(cx, 10);
        assert_ne!(
            sessions[0].read_with(cx, |s, _| s.model.lifecycle),
            Lifecycle::Done
        );

        // wai quits during the turn; the next turn end after the relaunch moves it.
        let (_workspace, sessions, cx) = watching(1, &dir, &path, relaunch);
        crate::workspace::tests::wait_until(cx, "the load", |cx| {
            sessions[0].read_with(cx, |s, _| !s.unloaded && s.can_send_comments())
        });
        let lifecycle =
            |cx: &gpui_kit::VisualTestContext| sessions[0].read_with(cx, |s, _| s.model.lifecycle);
        assert_ne!(lifecycle(cx), Lifecycle::Done);
        sessions[0].update(cx, |s, cx| {
            s.model.state = TurnState::Working;
            s.handle_turn_ended(&wai_agent::StopReason::EndTurn, cx)
        });
        assert_eq!(lifecycle(cx), Lifecycle::Done, "done when the turn ends");
        let pr = sessions[0].read_with(cx, |s, _| s.pr.clone().unwrap());
        assert!(!pr.settling, "once: Undo stays undone");
    }
}
