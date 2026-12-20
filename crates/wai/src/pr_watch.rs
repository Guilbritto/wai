//! The pull requests of the open sessions: linking one, and keeping it watched.

use gpui_kit::{Context, Entity};
use wai_settings::PullRequest;

use crate::chat::ChatSession;
use crate::source_control::SourceControl;
use crate::workspace::Workspace;

impl Workspace {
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
}
