//! Source Control: a session's repository status, and the actions on it.
// ponytail: Phase 1-4 build the parts before the section uses them; remove with the section's wiring.
#![allow(dead_code)]
pub(crate) mod rules;
mod view;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Task, WeakEntity};

use crate::git;
use rules::Status;

/// Quiet time after a trigger before Git runs, so a burst of file events is one run.
const SETTLE: Duration = Duration::from_millis(300);

/// One session's repository: its last status and the runs that keep it current. Runs coalesce
/// as Review's do: one at a time, one more queued behind it.
pub(crate) struct SourceControl {
    pub(crate) root: PathBuf,
    pub(crate) status: Option<Status>,
    /// The first line of what the last failed Git command said, until the next action.
    pub(crate) error: Option<String>,
    /// The workspace that holds the session: a row opens Review through it.
    pub(crate) owner: Option<WeakEntity<crate::workspace::Workspace>>,
    running: bool,
    pending: bool,
    settling: Option<Task<()>>,
    load: Option<Task<()>>,
    runs: usize,
    /// Actions in flight.
    working: usize,
}

impl SourceControl {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            status: None,
            error: None,
            owner: None,
            running: false,
            pending: false,
            settling: None,
            load: None,
            runs: 0,
            working: 0,
        }
    }

    /// Git runs started so far.
    #[cfg(test)]
    pub(crate) fn runs(&self) -> usize {
        self.runs
    }

    pub(crate) fn busy(&self) -> bool {
        self.running || self.pending || self.settling.is_some() || self.working > 0
    }

    /// Reads the repository again once the changes settle.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.running {
            self.pending = true;
        } else if self.settling.is_none() {
            self.settling = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                this.update(cx, |this, cx| this.run(cx)).ok();
            }));
        }
    }

    /// Runs Git now, or right after the run in progress.
    fn run(&mut self, cx: &mut Context<Self>) {
        self.settling = None;
        if self.running {
            self.pending = true;
            return;
        }
        self.running = true;
        self.runs += 1;
        let root = self.root.clone();
        let found = cx.background_spawn(async move { git::status(&root) });
        self.load = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.running = false;
                match found {
                    Ok(status) => this.status = Some(status),
                    Err(e) => this.error = Some(first_line(&e)),
                }
                cx.notify();
                if std::mem::take(&mut this.pending) {
                    this.run(cx);
                }
            })
            .ok();
        }));
    }

    /// Paths of the files `pick` keeps, past a group's 300 rows too.
    pub(crate) fn paths(&self, pick: impl Fn(&rules::File) -> bool) -> Vec<String> {
        let files = self.status.iter().flat_map(|s| s.files.iter());
        files.filter(|f| pick(f)).map(|f| f.path.clone()).collect()
    }

    pub(crate) fn stage(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.act(move |root| git::stage(root, &paths), cx);
    }

    pub(crate) fn unstage(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.act(move |root| git::unstage(root, &paths), cx);
    }

    /// Asks before discarding the unstaged changes of `paths`: the Discard row and Discard all
    /// buttons call it. Confirm reverts the tracked files and deletes the untracked ones.
    pub(crate) fn ask_discard(
        &mut self,
        paths: Vec<String>,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.as_ref().and_then(|o| o.upgrade()) else {
            return;
        };
        let files: Vec<rules::File> = (self.status.iter().flat_map(|s| s.files.iter()))
            .filter(|f| paths.contains(&f.path) && f.unstaged.is_some())
            .cloned()
            .collect();
        if files.is_empty() {
            return;
        }
        let dialog = rules::discard_dialog(&files);
        let this = cx.weak_entity();
        owner.update(cx, |workspace, cx| {
            workspace.confirm(
                dialog.title,
                dialog.body,
                dialog.confirm,
                move |_, _, cx| {
                    let files = files.clone();
                    this.update(cx, |sc, cx| sc.discard(&files, cx)).ok();
                },
                window,
                cx,
            )
        });
    }

    fn discard(&mut self, files: &[rules::File], cx: &mut Context<Self>) {
        let untracked = |f: &&rules::File| f.unstaged == Some('U');
        let gone: Vec<String> = (files.iter().filter(untracked))
            .map(|f| f.path.clone())
            .collect();
        let tracked: Vec<String> = (files.iter().filter(|f| !untracked(f)))
            .map(|f| f.path.clone())
            .collect();
        self.act(move |root| git::discard(root, &tracked, &gone), cx);
    }

    /// Runs `work` in the repository off the UI thread, then reads the status again. A failure
    /// shows its first line.
    pub(crate) fn act(
        &mut self,
        work: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        self.error = None;
        self.working += 1;
        let done = cx.background_spawn(async move { work(&root) });
        cx.spawn(async move |this, cx| {
            let result = done.await;
            this.update(cx, |this, cx| {
                this.working -= 1;
                this.error = result.err().map(|e| first_line(&e));
                cx.notify();
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

/// The first line of a command's message.
pub(crate) fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().trim().to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use gpui_kit::gpui::{Entity, TestAppContext, VisualTestContext};

    use super::SourceControl;
    use crate::chat::{ChatEvent, ChatSession};
    use crate::git::tests::{git, repo_with};
    use crate::workspace::Workspace;
    use crate::workspace::tests::{fake_live, start_now, wait_until};

    /// A session whose folder is the repository `repo`, with its Source Control loaded.
    pub(crate) fn in_repo<'a>(
        repo: &std::path::Path,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ChatSession>,
        Entity<SourceControl>,
        &'a mut VisualTestContext,
    ) {
        in_repo_with("", repo, cx)
    }

    /// `in_repo` with the fake agent run with `flag`.
    pub(crate) fn in_repo_with<'a>(
        flag: &str,
        repo: &std::path::Path,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ChatSession>,
        Entity<SourceControl>,
        &'a mut VisualTestContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx, dir) = fake_live(cx, flag);
        std::mem::forget(dir); // the settings file outlives the test, as the window does
        workspace.update(cx, |w, _| w.agents_right = true); // the inspector is open
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
        let repo = repo.to_path_buf();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(repo, window, cx)));
        let session = start_now(&workspace, cx);
        wait_until(cx, "Source Control", |cx| {
            session
                .read_with(cx, |s, _| s.source_control.clone())
                .is_some_and(|sc| sc.read_with(cx, |sc, _| sc.status.is_some() && !sc.busy()))
        });
        let sc = session.read_with(cx, |s, _| s.source_control.clone().unwrap());
        (workspace, session, sc, cx)
    }

    /// Lets the fake clock run `ms`, then waits for the runs to end.
    pub(crate) fn settle(ms: u64, sc: &Entity<SourceControl>, cx: &mut VisualTestContext) {
        for _ in 0..ms / 20 {
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
        wait_until(cx, "idle", |cx| !sc.read_with(cx, |sc, _| sc.busy()));
    }

    fn names(sc: &Entity<SourceControl>, cx: &mut VisualTestContext) -> Vec<String> {
        sc.read_with(cx, |sc, _| {
            let status = sc.status.as_ref().unwrap();
            status.files.iter().map(|f| f.path.clone()).collect()
        })
    }

    #[gpui_kit::test]
    fn cpr_session_in_a_repository_gets_source_control(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        let (w, _session, sc, cx) = in_repo(&repo, cx);
        sc.read_with(cx, |sc, _| {
            assert_eq!(sc.root, repo);
            assert_eq!(sc.status.as_ref().unwrap().branch.as_deref(), Some("main"));
        });
        // Outside a repository there is none.
        let plain = tempfile::tempdir().unwrap();
        let dir = plain.path().to_path_buf();
        cx.update(|window, cx| w.update(cx, |w, cx| w.set_project(dir, window, cx)));
        let other = start_now(&w, cx);
        std::thread::sleep(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(other.read_with(cx, |s, _| s.source_control.is_none()));
    }

    #[gpui_kit::test]
    fn cpr_refreshes_coalesce_into_one_run(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        let (_w, _session, sc, cx) = in_repo(&repo, cx);
        let before = sc.read_with(cx, |sc, _| sc.runs());
        for _ in 0..10 {
            sc.update(cx, |sc, cx| sc.refresh(cx));
        }
        settle(600, &sc, cx);
        assert_eq!(sc.read_with(cx, |sc, _| sc.runs()), before + 1);
    }

    #[gpui_kit::test]
    fn cpr_refresh_triggers_show_the_new_state_within_2s(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        let (workspace, session, sc, cx) = in_repo(&repo, cx);
        let shows = |file: &str, sc: &Entity<SourceControl>, cx: &mut VisualTestContext| {
            let mut elapsed = 0;
            while !names(sc, cx).iter().any(|n| n == file) {
                assert!(elapsed < 2000, "{file} is not shown after 2 s");
                std::thread::sleep(Duration::from_millis(20));
                cx.executor().advance_clock(Duration::from_millis(20));
                cx.run_until_parked();
                elapsed += 20;
            }
        };
        // The inspector opening.
        std::fs::write(repo.join("open.txt"), "x").unwrap();
        for _ in 0..2 {
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| {
                    w.toggle_agents(&crate::app::ToggleAgents, window, cx)
                })
            });
        }
        shows("open.txt", &sc, cx);
        // Turn end.
        std::fs::write(repo.join("turn.txt"), "x").unwrap();
        session.update(cx, |_, cx| {
            cx.emit(ChatEvent::TurnEnded(wai_agent::StopReason::EndTurn))
        });
        shows("turn.txt", &sc, cx);
        // An action's end.
        std::fs::write(repo.join("act.txt"), "x").unwrap();
        sc.update(cx, |sc, cx| sc.act(|_| Ok(()), cx));
        shows("act.txt", &sc, cx);
        // A file written, as the watcher reports it.
        std::fs::write(repo.join("disk.txt"), "x").unwrap();
        let path = repo.join("disk.txt");
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.disk_changed(&[wai_project::FsChange::Changed(vec![path])], window, cx)
            })
        });
        shows("disk.txt", &sc, cx);
        // `git add` from outside moves only `.git/index`.
        git(&repo, &["add", "disk.txt"]);
        let index = repo.join(".git/index");
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.disk_changed(&[wai_project::FsChange::Changed(vec![index])], window, cx)
            })
        });
        let mut elapsed = 0;
        while !sc.read_with(cx, |sc, _| {
            let f = sc.status.as_ref().unwrap().files.iter();
            f.filter(|f| f.path == "disk.txt")
                .any(|f| f.staged.is_some())
        }) {
            assert!(elapsed < 2000, "the staged file is not shown after 2 s");
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
            elapsed += 20;
        }
    }
}
