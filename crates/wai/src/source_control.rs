//! Source Control: a session's repository status, and the actions on it.
pub(crate) mod rules;
mod view;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::{AppContext as _, Context, Entity, Pixels, Subscription, Task, WeakEntity, Window};

use crate::git;
use rules::Status;

/// Quiet time after a trigger before Git runs, so a burst of file events is one run.
const SETTLE: Duration = Duration::from_millis(300);

/// A draft is stopped after this long.
const DRAFT_TIMEOUT: Duration = Duration::from_secs(60);

/// Rows the message box grows to; 168 px with the box's padding.
const MESSAGE_ROWS: usize = 8;

/// One session's repository: its last status and the runs that keep it current. Runs coalesce
/// as Review's do: one at a time, one more queued behind it.
pub(crate) struct SourceControl {
    pub(crate) root: PathBuf,
    pub(crate) status: Option<Status>,
    /// The repository's default branch, read with the status.
    pub(crate) default_branch: String,
    /// The label of the action in flight, which the primary button shows.
    pub(crate) doing: Option<String>,
    /// The first line of what the last failed Git command said, until the next action.
    pub(crate) error: Option<String>,
    /// The workspace that holds the session: a row opens Review through it.
    pub(crate) owner: Option<WeakEntity<crate::workspace::Workspace>>,
    /// The `gh` that creates the pull request; none when it is not installed.
    pub(crate) gh: Option<PathBuf>,
    /// The agent of the session, which drafts the message.
    pub(crate) agent: String,
    /// The message box, made at the first render.
    pub(crate) message: Option<Entity<TextareaState>>,
    typing: Option<Subscription>,
    pub(crate) drafting: bool,
    /// The session's pull request, mirrored by `ChatSession::set_pr`.
    pub(crate) pr: Option<wai_settings::PullRequest>,
    /// The pull request is being created: the primary button says so.
    pub(crate) creating_pr: bool,
    /// What the last failed draft says, until the next draft.
    pub(crate) draft_error: Option<&'static str>,
    draft_task: Option<Task<()>>,
    running: bool,
    pending: bool,
    settling: Option<Task<()>>,
    load: Option<Task<()>>,
    runs: usize,
    /// Actions in flight.
    working: usize,
    /// The split button's width last frame: its menu is as wide.
    pub(crate) split_width: Pixels,
}

impl SourceControl {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            status: None,
            default_branch: String::new(),
            doing: None,
            error: None,
            owner: None,
            gh: None,
            agent: String::new(),
            message: None,
            typing: None,
            drafting: false,
            pr: None,
            creating_pr: false,
            draft_error: None,
            draft_task: None,
            running: false,
            pending: false,
            settling: None,
            load: None,
            runs: 0,
            working: 0,
            split_width: gpui_kit::px(0.),
        }
    }

    /// Git runs started so far.
    #[cfg(test)]
    pub(crate) fn runs(&self) -> usize {
        self.runs
    }

    #[cfg(test)]
    pub(crate) fn busy(&self) -> bool {
        self.running
            || self.pending
            || self.settling.is_some()
            || self.working > 0
            || self.creating_pr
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
        let found = cx.background_spawn(async move {
            let status = git::status(&root)?;
            let base = git::default_branch(&root, status.branch.as_deref());
            Ok::<_, String>((status, base))
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.running = false;
                match found {
                    Ok((status, base)) => {
                        this.status = Some(status);
                        this.default_branch = base;
                    }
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

    /// The message box: made here at the first render, which has the window.
    pub(crate) fn message(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(input) = &self.message {
            return input.clone();
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, MESSAGE_ROWS)
                .placeholder("Message")
        });
        self.typing = Some(cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter {
                    secondary: true, ..
                } => this.commit(window, cx),
                _ => {}
            },
        ));
        self.message = Some(input.clone());
        input
    }

    /// Whether files are staged: a draft has something to read.
    pub(crate) fn has_staged(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|s| s.files.iter().any(|f| f.staged.is_some()))
    }

    /// Asks the session's agent, with no transcript, for a message from the staged diff; the reply
    /// replaces the box's text.
    pub(crate) fn draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(owner), Some(input)) = (
            self.owner.as_ref().and_then(|o| o.upgrade()),
            self.message.clone(),
        ) else {
            return;
        };
        if self.drafting || !self.has_staged() {
            return;
        }
        self.drafting = true;
        self.draft_error = None;
        self.error = None;
        let root = self.root.clone();
        let agent = self.agent.clone();
        let status = self.status.as_ref();
        let branch = status.map_or(String::new(), |s| {
            s.branch.clone().unwrap_or_else(|| s.head.clone())
        });
        self.draft_task = Some(cx.spawn_in(window, async move |this, cx| {
            let diff = {
                let root = root.clone();
                cx.background_executor()
                    .spawn(async move { git::staged_diff(&root) })
                    .await
            };
            let reply = match diff {
                Ok((names, patch)) => {
                    let prompt = rules::draft_prompt(&branch, &names, &patch);
                    owner
                        .update(cx, |w, cx| {
                            w.ask_hidden(&agent, root, prompt, DRAFT_TIMEOUT, cx)
                        })
                        .await
                }
                Err(e) => Err(e),
            };
            this.update_in(cx, |this, window, cx| {
                this.drafting = false;
                match reply {
                    Ok(text) => {
                        input.update(cx, |i, cx| i.set_value(text.trim().to_string(), window, cx))
                    }
                    Err(e) if e == crate::proc::timed_out(DRAFT_TIMEOUT) => {
                        this.draft_error = Some("Drafting timed out after 60s")
                    }
                    Err(_) => this.draft_error = Some("Failed to draft the commit message"),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Paths of the files `pick` keeps, past a group's 300 rows too.
    pub(crate) fn paths(&self, pick: impl Fn(&rules::File) -> bool) -> Vec<String> {
        let files = self.status.iter().flat_map(|s| s.files.iter());
        files.filter(|f| pick(f)).map(|f| f.path.clone()).collect()
    }

    pub(crate) fn stage(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.act("Staging\u{2026}", move |root| git::stage(root, &paths), cx);
    }

    pub(crate) fn unstage(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.act(
            "Unstaging\u{2026}",
            move |root| git::unstage(root, &paths),
            cx,
        );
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
        self.act(
            "Discarding\u{2026}",
            move |root| git::discard(root, &tracked, &gone),
            cx,
        );
    }

    /// Starts an action named `label`: the primary button shows it until it ends.
    fn begin(&mut self, label: &str, cx: &mut Context<Self>) {
        self.error = None;
        self.draft_error = None;
        self.working += 1;
        self.doing = Some(label.to_string());
        cx.notify();
    }

    /// Ends an action: a failure shows its first line; the status is read again.
    fn finish(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.working -= 1;
        if self.working == 0 {
            self.doing = None;
        }
        self.error = result.err().map(|e| first_line(&e));
        cx.notify();
        self.refresh(cx);
    }

    /// Runs `work` in the repository off the UI thread, then reads the status again. A failure
    /// shows its first line.
    pub(crate) fn act(
        &mut self,
        label: &str,
        work: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        self.begin(label, cx);
        let done = cx.background_spawn(async move { work(&root) });
        cx.spawn(async move |this, cx| {
            let result = done.await;
            this.update(cx, |this, cx| this.finish(result, cx)).ok();
        })
        .detach();
    }

    /// What the primary button and the menu decide from.
    pub(crate) fn facts(&self, cx: &gpui_kit::App) -> Option<rules::Facts> {
        let message = self
            .message
            .as_ref()
            .map(|m| m.read(cx).value().to_string());
        Some(rules::Facts {
            status: self.status.clone()?,
            message: message.unwrap_or_default(),
            running: self.doing.clone(),
            creating_pr: self.creating_pr,
            gh_installed: self.gh.is_some(),
            default_branch: self.default_branch.clone(),
            pr: self.pr.clone(),
        })
    }

    /// Does what the primary button says, when it is enabled.
    pub(crate) fn perform(
        &mut self,
        action: rules::Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            rules::Action::Commit => self.commit(window, cx),
            rules::Action::StageAll => {
                let paths = self.paths(|_| true);
                self.stage(paths, cx);
            }
            rules::Action::Push => self.push(cx),
            rules::Action::Publish => self.publish(cx),
            rules::Action::Pull => self.pull(cx),
            rules::Action::CreatePr => self.create_pr(self.ahead() > 0, cx),
            _ => {}
        }
    }

    /// Does what the menu's `item` says, when it is enabled.
    pub(crate) fn pick(
        &mut self,
        item: rules::MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let enabled = self.facts(cx).is_some_and(|facts| {
            let items = rules::menu(&facts).into_iter().flat_map(|g| g.items);
            items.into_iter().any(|i| i.action == item && i.enabled)
        });
        if !enabled {
            return;
        }
        match item {
            rules::MenuAction::Commit => self.commit(window, cx),
            rules::MenuAction::CommitPush => self.commit_then(true, false, window, cx),
            rules::MenuAction::CommitPushPr => self.commit_then(true, true, window, cx),
            rules::MenuAction::Push => self.push_or_publish(cx),
            rules::MenuAction::Pull => self.pull(cx),
            rules::MenuAction::Fetch => self.act(
                "Fetching\u{2026}",
                |root| git::fetch(root, git::NETWORK_TIMEOUT),
                cx,
            ),
            rules::MenuAction::Undo => self.undo(window, cx),
        }
    }

    fn has_upstream(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.upstream.is_some())
    }

    fn push_or_publish(&mut self, cx: &mut Context<Self>) {
        if self.has_upstream() {
            self.push(cx)
        } else {
            self.publish(cx)
        }
    }

    fn push(&mut self, cx: &mut Context<Self>) {
        self.act(
            "Pushing\u{2026}",
            |root| git::push(root, git::NETWORK_TIMEOUT),
            cx,
        );
    }

    fn pull(&mut self, cx: &mut Context<Self>) {
        self.act(
            "Pulling\u{2026}",
            |root| git::pull(root, git::NETWORK_TIMEOUT),
            cx,
        );
    }

    /// Undoes `HEAD`, keeping its changes staged, and puts its message in the box.
    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.message(window, cx);
        let root = self.root.clone();
        self.begin("Undoing\u{2026}", cx);
        let done = cx.background_spawn(async move { git::undo_last(&root) });
        cx.spawn_in(window, async move |this, cx| {
            let result = done.await;
            this.update_in(cx, |this, window, cx| {
                let result = result.map(|message| {
                    let text = message.trim().to_string();
                    input.update(cx, |i, cx| i.set_value(text, window, cx));
                });
                this.finish(result, cx);
            })
            .ok();
        })
        .detach();
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        self.act(
            "Publishing\u{2026}",
            |root| git::publish(root, git::NETWORK_TIMEOUT),
            cx,
        );
    }

    /// Commits the staged files with the box's message, running the repository's hooks. The box
    /// empties on success and keeps its text on a failure.
    pub(crate) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self.facts(cx).map(|f| rules::primary(&f));
        if !ready.is_some_and(|p| p.enabled && p.action == rules::Action::Commit) {
            return;
        }
        self.commit_then(false, false, window, cx);
    }

    /// Commits; then pushes or publishes when `push`, then creates the pull request when `pr`. A
    /// failed step stops the rest.
    fn commit_then(&mut self, push: bool, pr: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.message.clone() else {
            return;
        };
        let message = input.read(cx).value().trim().to_string();
        let publish = !self.has_upstream();
        let root = self.root.clone();
        self.begin("Committing\u{2026}", cx);
        // The box empties once the commit is made, whatever the push does after it.
        let made = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = made.clone();
        let done = cx.background_spawn(async move {
            git::commit(&root, &message)?;
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            match (push, publish) {
                (false, _) => Ok(()),
                (true, false) => git::push(&root, git::NETWORK_TIMEOUT),
                (true, true) => git::publish(&root, git::NETWORK_TIMEOUT),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = done.await;
            this.update_in(cx, |this, window, cx| {
                if made.load(std::sync::atomic::Ordering::SeqCst) {
                    input.update(cx, |i, cx| i.set_value("", window, cx));
                }
                let ok = result.is_ok();
                this.finish(result, cx);
                if ok && pr {
                    this.create_pr(false, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn ahead(&self) -> usize {
        self.status.as_ref().map_or(0, |s| s.ahead)
    }

    /// Creates the pull request into the default branch and links it to the session: pushes first
    /// when `push`, takes the title and body from the agent (`gh`'s own when it cannot), and
    /// links the branch's pull request instead when it already has one.
    pub(crate) fn create_pr(&mut self, push: bool, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.as_ref().and_then(|o| o.upgrade()) else {
            return;
        };
        let Some(gh) = self.gh.clone() else {
            self.error = Some("Install gh to create a pull request".into());
            return cx.notify();
        };
        let Some(status) = &self.status else {
            return;
        };
        let (head, publish) = (status.branch.clone(), status.upstream.is_none());
        let (root, base, agent) = (
            self.root.clone(),
            self.default_branch.clone(),
            self.agent.clone(),
        );
        self.creating_pr = true;
        self.error = None;
        self.draft_error = None;
        cx.notify();
        let sc = cx.entity();
        cx.spawn(async move |this, cx| {
            let link = async {
                if push {
                    let root = root.clone();
                    let pushed = cx.background_executor().spawn(async move {
                        match publish {
                            true => git::publish(&root, git::NETWORK_TIMEOUT),
                            false => git::push(&root, git::NETWORK_TIMEOUT),
                        }
                    });
                    pushed.await?;
                }
                let log = {
                    let (root, base) = (root.clone(), base.clone());
                    let log = cx
                        .background_executor()
                        .spawn(async move { git::commits_since(&root, &base) });
                    log.await
                };
                let reply = match log {
                    Ok(log) => {
                        let prompt = rules::pr_prompt(&base, &log);
                        let ask = owner.update(cx, |w, cx| {
                            w.ask_hidden(&agent, root.clone(), prompt, DRAFT_TIMEOUT, cx)
                        });
                        ask.await
                    }
                    Err(e) => Err(e),
                };
                let text = reply.ok().and_then(|r| rules::pr_text(&r));
                let made = cx.background_executor().spawn(async move {
                    let text = text.as_ref().map(|(t, b)| (t.as_str(), b.as_str()));
                    crate::pr::create(&gh, &root, &base, text)
                });
                made.await
            }
            .await;
            let linked = this
                .update(cx, |this, cx| {
                    this.creating_pr = false;
                    let mut linked = None;
                    match link {
                        Ok(link) => {
                            let pr = wai_settings::PullRequest {
                                number: link.number,
                                url: link.url,
                                title: link.title,
                                head: head.unwrap_or_default(),
                                base: this.default_branch.clone(),
                                watching: true,
                                ..Default::default()
                            };
                            linked = this.owner.as_ref().map(|o| (o.clone(), pr));
                        }
                        Err(e) => this.error = Some(first_line(&e)),
                    }
                    cx.notify();
                    this.refresh(cx);
                    linked
                })
                .ok()
                .flatten();
            // The workspace updates this Source Control while linking, so it runs after the update.
            if let Some((owner, pr)) = linked
                && let Some(owner) = owner.upgrade()
            {
                owner.update(cx, |w, cx| w.link_pr(&sc, pr, cx));
            }
        })
        .detach();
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

    use super::{SourceControl, rules};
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
        in_repo_gh(flag, None, repo, cx)
    }

    /// `in_repo_with` whose workspace has `gh` (a fake one) installed.
    pub(crate) fn in_repo_gh<'a>(
        flag: &str,
        gh: Option<std::path::PathBuf>,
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
        workspace.update(cx, |w, _| w.gh = gh);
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

    /// A pushed branch `feat/x` one commit past `main`, a fake `gh` that opens PR 42, and the
    /// agent's reply in a file: `(repo, bare origin, gh dir, gh)`.
    #[cfg(unix)]
    pub(crate) fn pr_repo(
        tmp: &std::path::Path,
    ) -> (
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
    ) {
        use crate::git::tests::{commit_file, with_origin};
        let (repo, bare, _) = with_origin(&tmp.join("git"));
        git(&repo, &["checkout", "-b", "feat/x"]);
        commit_file(&repo, "one.txt", 5);
        git(&repo, &["push", "--set-upstream", "origin", "feat/x"]);
        let dir = tmp.join("gh");
        std::fs::create_dir_all(&dir).unwrap();
        let gh = crate::pr::tests::fake_gh(&dir);
        let url = "https://github.com/o/r/pull/42\n";
        crate::pr::tests::answer(&dir, "pr_create", url, "", 0);
        (repo, bare, dir, gh)
    }

    #[cfg(unix)]
    fn reply_file(tmp: &std::path::Path, text: &str) -> String {
        let file = tmp.join("reply.txt");
        std::fs::write(&file, text).unwrap();
        format!("--reply-file {}", wai_agent::quote(&file))
    }

    #[cfg(unix)]
    fn linked(
        session: &Entity<ChatSession>,
        cx: &mut VisualTestContext,
    ) -> wai_settings::PullRequest {
        wait_until(cx, "the linked pull request", |cx| {
            session.read_with(cx, |s, _| s.pr.is_some())
        });
        session.read_with(cx, |s, _| s.pr.clone().unwrap())
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_create_pr_pushes_first_then_creates_a_ready_pr(cx: &mut TestAppContext) {
        use crate::git::tests::commit_file;
        let tmp = tempfile::tempdir().unwrap();
        let (repo, bare, dir, gh) = pr_repo(tmp.path());
        let flags = reply_file(tmp.path(), "Retry the updater\n\nIt retries three times.");
        let (_w, session, sc, cx) = in_repo_gh(&flags, Some(gh), &repo, cx);
        commit_file(&repo, "two.txt", 6);
        sc.update(cx, |sc, cx| sc.refresh(cx));
        settle(100, &sc, cx);
        sc.update(cx, |sc, cx| {
            assert_eq!(sc.ahead(), 1);
            sc.create_pr(sc.ahead() > 0, cx)
        });
        let pr = linked(&session, cx);
        assert_eq!(
            git(&bare, &["rev-parse", "feat/x"]),
            git(&repo, &["rev-parse", "HEAD"]),
            "pushed first"
        );
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        let line = log.lines().find(|l| l.starts_with("pr create")).unwrap();
        assert!(
            line.starts_with("pr create --base main --title Retry the updater --body-file -"),
            "{line}"
        );
        assert!(!line.contains("--draft"), "a ready pull request: {line}");
        assert_eq!(
            (pr.number, pr.head.as_str(), pr.base.as_str()),
            (42, "feat/x", "main")
        );
        assert!(pr.watching);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_create_pr_drafts_title_and_body_out_of_the_transcript(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _bare, dir, gh) = pr_repo(tmp.path());
        let prompts = tmp.path().join("prompts");
        let flags = format!(
            "{} --prompt-file {}",
            reply_file(tmp.path(), "Retry the updater\n\nIt retries three times."),
            wai_agent::quote(&prompts)
        );
        let (workspace, session, sc, cx) = in_repo_gh(&flags, Some(gh), &repo, cx);
        let before = session.read_with(cx, |s, _| s.model.items.len());
        sc.update(cx, |sc, cx| sc.create_pr(false, cx));
        linked(&session, cx);
        let prompt = std::fs::read_to_string(&prompts).unwrap();
        assert!(
            prompt.contains("one.txt"),
            "the draft reads the commits: {prompt}"
        );
        let body = std::fs::read_to_string(dir.join("stdin")).unwrap();
        assert_eq!(body, "It retries three times.");
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert!(log.contains("--title Retry the updater"), "{log}");
        assert_eq!(session.read_with(cx, |s, _| s.model.items.len()), before);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 1, "no session for the draft")
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_failed_pr_draft_falls_back_to_fill(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _bare, dir, gh) = pr_repo(tmp.path());
        let flags = "--reply 'a b c d' --chunk-delay-ms 600000";
        let (workspace, session, sc, cx) = in_repo_gh(flags, Some(gh), &repo, cx);
        sc.update(cx, |sc, cx| sc.create_pr(false, cx));
        wait_until(cx, "the ask to start", |cx| {
            workspace.read_with(cx, |w, _| !w.hidden_asks.is_empty())
        });
        cx.executor().advance_clock(Duration::from_secs(61));
        let pr = linked(&session, cx);
        assert_eq!(pr.number, 42);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        let line = log.lines().find(|l| l.starts_with("pr create")).unwrap();
        assert!(line.starts_with("pr create --base main --fill"), "{line}");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_pr_draft_from_a_failing_agent_falls_back_to_fill(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _bare, dir, gh) = pr_repo(tmp.path());
        let (_workspace, session, sc, cx) = in_repo_gh("", Some(gh), &repo, cx);
        sc.update(cx, |sc, _| sc.agent = "nobody".into()); // no such agent: the ask fails
        sc.update(cx, |sc, cx| sc.create_pr(false, cx));
        assert_eq!(linked(&session, cx).number, 42);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        let line = log.lines().find(|l| l.starts_with("pr create")).unwrap();
        assert!(line.starts_with("pr create --base main --fill"), "{line}");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_existing_pr_is_linked(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (repo, _bare, dir, gh) = pr_repo(tmp.path());
        let err = "a pull request for branch \"feat/x\" into branch \"main\" already exists:\nhttps://github.com/o/r/pull/7\n";
        crate::pr::tests::answer(&dir, "pr_create", "", err, 1);
        let view = r#"{"number":7,"url":"https://github.com/o/r/pull/7","title":"Existing"}"#;
        crate::pr::tests::answer(&dir, "pr_view", view, "", 0);
        let (_w, session, sc, cx) = in_repo_gh("--reply 'T'", Some(gh), &repo, cx);
        sc.update(cx, |sc, cx| sc.create_pr(false, cx));
        let pr = linked(&session, cx);
        assert_eq!((pr.number, pr.title.as_str()), (7, "Existing"));
        assert_eq!(pr.url, "https://github.com/o/r/pull/7");
        assert!(sc.read_with(cx, |sc, _| sc.error.is_none()));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn cpr_commit_push_and_create_pr_chain(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (repo, bare, dir, gh) = pr_repo(tmp.path());
        git(&repo, &["checkout", "-b", "feat/y"]);
        std::fs::write(repo.join("new.txt"), "new").unwrap();
        git(&repo, &["add", "new.txt"]);
        let flags = reply_file(tmp.path(), "Add new.txt\n\nBody.");
        let (_w, session, sc, cx) = in_repo_gh(&flags, Some(gh), &repo, cx);
        cx.update(|window, cx| {
            let input = sc.update(cx, |sc, cx| sc.message(window, cx));
            input.update(cx, |i, cx| i.set_value("feat: add new.txt", window, cx));
            sc.update(cx, |sc, cx| {
                sc.pick(rules::MenuAction::CommitPushPr, window, cx)
            });
        });
        let pr = linked(&session, cx);
        assert_eq!(
            git(&repo, &["log", "-1", "--format=%s"]),
            "feat: add new.txt"
        );
        assert_eq!(
            git(&bare, &["rev-parse", "feat/y"]),
            git(&repo, &["rev-parse", "HEAD"]),
            "published"
        );
        assert_eq!((pr.number, pr.head.as_str()), (42, "feat/y"));
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert!(log.contains("--title Add new.txt"), "{log}");
    }

    #[gpui_kit::test]
    fn cpr_undo_is_disabled_for_pushed_root_or_merge_heads(cx: &mut TestAppContext) {
        use crate::git::tests::{commit_file, with_origin};
        let undo = |sc: &Entity<SourceControl>, cx: &mut VisualTestContext| {
            let facts = sc.read_with(cx, |sc, cx| sc.facts(cx).unwrap());
            let items = rules::menu(&facts).into_iter().flat_map(|g| g.items);
            let item = items
                .into_iter()
                .find(|i| i.action == rules::MenuAction::Undo);
            let item = item.unwrap();
            (item.enabled, item.note)
        };
        let tmp = tempfile::tempdir().unwrap();
        // A root commit has no parent; it is pushed too.
        let (repo, _, _) = with_origin(&tmp.path().join("a"));
        let (_w, _s, sc, cx) = in_repo(&repo, cx);
        assert_eq!(undo(&sc, cx), (false, Some("Nothing to undo")));
        // A local commit on top of it can be undone.
        commit_file(&repo, "one.txt", 5);
        sc.update(cx, |sc, cx| sc.refresh(cx));
        settle(100, &sc, cx);
        assert_eq!(undo(&sc, cx), (true, None));
        // Pushed, it cannot.
        git(&repo, &["push"]);
        sc.update(cx, |sc, cx| sc.refresh(cx));
        settle(100, &sc, cx);
        assert_eq!(undo(&sc, cx), (false, Some("Nothing to undo")));
        // A merge cannot, even unpushed.
        git(&repo, &["checkout", "-b", "side"]);
        commit_file(&repo, "side.txt", 6);
        git(&repo, &["checkout", "main"]);
        commit_file(&repo, "main.txt", 7);
        git(&repo, &["merge", "--no-ff", "-m", "merge", "side"]);
        sc.update(cx, |sc, cx| sc.refresh(cx));
        settle(100, &sc, cx);
        assert_eq!(undo(&sc, cx), (false, Some("Nothing to undo")));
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
        settle(600, &sc, cx);
        let before = sc.read_with(cx, |sc, _| sc.runs());
        // A run starts; the test executor holds it until the next park, so the refreshes land
        // while it is in flight.
        sc.update(cx, |sc, cx| {
            sc.run(cx);
            for _ in 0..10 {
                sc.refresh(cx);
            }
        });
        settle(600, &sc, cx);
        assert_eq!(
            sc.read_with(cx, |sc, _| sc.runs()),
            before + 2,
            "the run in flight, then one more"
        );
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
        sc.update(cx, |sc, cx| sc.act("Working", |_| Ok(()), cx));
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
