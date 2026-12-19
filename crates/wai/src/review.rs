//! Review: the changes of a session, as a diff pane shows them.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::appearance::fonts;
use crate::aurora;
use crate::chat::{ChatItem, ChatSession};
use crate::git::{self, ReviewBase};

pub(crate) mod diff;

use diff::{Listing, Tab};

pub(crate) const NO_SESSION: &str = "Open a session to review its changes.";
const CLOSE: &str = "Close Review, \u{2318}\u{2325}R";

/// What the pane asks the workspace for.
pub(crate) enum ReviewEvent {
    Close,
    /// Open `path` (absolute) at `line` in the editor.
    #[allow(dead_code)]
    OpenFile {
        path: PathBuf,
        line: u32,
    },
    #[allow(dead_code)]
    Discard,
}

/// Words on screen that a window test can read back by `id`.
fn said(id: impl Into<ElementId>, text: impl Into<SharedString>) -> impl IntoElement + Styled {
    let text: SharedString = text.into();
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .child(text)
}

const TABS: [Tab; 3] = [Tab::ThisTurn, Tab::Uncommitted, Tab::Against];

fn slot(tab: Tab) -> usize {
    TABS.iter().position(|t| *t == tab).unwrap_or(0)
}

fn tab_id(tab: Tab) -> &'static str {
    match tab {
        Tab::ThisTurn => "review-tab-this-turn",
        Tab::Uncommitted => "review-tab-uncommitted",
        Tab::Against => "review-tab-against",
    }
}

/// Bursts of changes wait this long for the next one before Git runs.
const SETTLE: Duration = Duration::from_millis(300);

/// What one Git pass found for a session.
struct Found {
    base: Option<ReviewBase>,
    /// The tab the pass was asked for.
    asked: Tab,
    /// The tab the listing is of: the asked one, or This Turn when that is disabled.
    tab: Tab,
    counts: [Option<usize>; 3],
    listing: Result<Listing, String>,
}

/// Blocking: background executor.
fn find(cwd: &Path, items: &[ChatItem], asked: Tab) -> Found {
    let base = git::review_base(cwd);
    let root = base
        .as_ref()
        .map_or_else(|| cwd.to_path_buf(), |b| b.root.clone());
    let turn = diff::this_turn(items, &root, |p| std::fs::read_to_string(p).ok());
    let tab = match diff::disabled(asked, base.as_ref()) {
        Some(_) => Tab::ThisTurn,
        None => asked,
    };
    let mut counts = [Some(turn.files.len() + turn.more), None, None];
    let mut listing = Ok(Listing {
        files: Vec::new(),
        more: 0,
    });
    let mut turn = Some(turn);
    if let Some(base) = &base {
        let against = base.merge_base.as_deref().filter(|_| base.has_head);
        for (tab_, from) in [(Tab::Uncommitted, Some("HEAD")), (Tab::Against, against)] {
            let Some(from) = from else { continue };
            counts[slot(tab_)] = git::tab_count(&base.root, from).ok();
            if tab == tab_ {
                listing = git::diff_tab(&base.root, from);
            }
        }
    }
    if tab == Tab::ThisTurn {
        listing = Ok(turn.take().unwrap_or(Listing {
            files: Vec::new(),
            more: 0,
        }));
    }
    Found {
        base,
        asked,
        tab,
        counts,
        listing,
    }
}

pub(crate) struct ReviewPane {
    session: Option<Entity<ChatSession>>,
    tab: Tab,
    base: Option<ReviewBase>,
    counts: [Option<usize>; 3],
    listings: [Option<Result<Rc<Listing>, String>>; 3],
    /// A Git pass is running.
    running: bool,
    /// Something asked for a pass while one was running: one more follows it.
    pending: bool,
    settling: Option<Task<()>>,
    load: Option<Task<()>>,
    /// Passes started, for the tests.
    runs: usize,
}

impl EventEmitter<ReviewEvent> for ReviewPane {}

impl ReviewPane {
    pub(crate) fn new(
        session: Option<Entity<ChatSession>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut pane = Self {
            session,
            tab: Tab::Uncommitted,
            base: None,
            counts: [None; 3],
            listings: [None, None, None],
            running: false,
            pending: false,
            settling: None,
            load: None,
            runs: 0,
        };
        pane.run(cx);
        pane
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn session(&self) -> Option<&Entity<ChatSession>> {
        self.session.as_ref()
    }

    pub(crate) fn set_session(
        &mut self,
        session: Option<Entity<ChatSession>>,
        cx: &mut Context<Self>,
    ) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.base = None;
        self.counts = [None; 3];
        self.listings = [None, None, None];
        self.run(cx);
        cx.notify();
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn runs(&self) -> usize {
        self.runs
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn busy(&self) -> bool {
        self.running || self.pending || self.settling.is_some()
    }

    /// Reads the session's changes again once the changes settle.
    #[cfg_attr(not(test), allow(dead_code))]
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
        let Some(session) = self.session.clone() else {
            self.load = None;
            return;
        };
        self.running = true;
        self.runs += 1;
        let (cwd, items) = session.read_with(cx, |s, _| (s.cwd.clone(), s.model.items.clone()));
        let asked = self.tab;
        let found = cx.background_spawn(async move { find(&cwd, &items, asked) });
        self.load = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.running = false;
                if this.session.as_ref() == Some(&session) {
                    this.found(found, cx);
                }
                if std::mem::take(&mut this.pending) {
                    this.run(cx);
                }
            })
            .ok();
        }));
    }

    fn found(&mut self, found: Found, cx: &mut Context<Self>) {
        let listing = found.listing.map(Rc::new);
        let same = self.base == found.base
            && self.counts == found.counts
            && self.listings[slot(found.tab)]
                .as_ref()
                .is_some_and(|old| match (old, &listing) {
                    (Ok(old), Ok(new)) => old == new,
                    (Err(old), Err(new)) => old == new,
                    _ => false,
                });
        // A tab picked while the pass ran stays picked.
        let tab = match self.tab == found.asked {
            true => found.tab,
            false => self.tab,
        };
        if same && tab == self.tab {
            return;
        }
        self.base = found.base;
        self.counts = found.counts;
        self.tab = tab;
        self.listings[slot(found.tab)] = Some(listing);
        cx.notify();
    }

    fn pick(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab || diff::disabled(tab, self.base.as_ref()).is_some() {
            return;
        }
        self.tab = tab;
        self.run(cx);
        cx.notify();
    }

    fn default_branch(&self) -> &str {
        self.base.as_ref().map_or("main", |b| b.default.as_str())
    }

    fn tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (track, raised) = (aurora::vidro(cx), aurora::noite_2(cx));
        let (on, off) = (aurora::tinta(cx), aurora::nevoa(cx));
        let default = self.default_branch().to_string();
        let side = |tab: Tab| {
            let shown = tab == self.tab;
            let tip = diff::disabled(tab, self.base.as_ref());
            let label = match self.counts[slot(tab)] {
                Some(n) if tip.is_none() => format!("{} {n}", diff::tab_label(tab, &default)),
                _ => diff::tab_label(tab, &default),
            };
            div()
                .id(tab_id(tab))
                .flex_1()
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_size(fonts::ui(cx, 12.))
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(shown)
                .map(|el| match (&tip, shown) {
                    (Some(_), _) => el.text_color(off).opacity(0.5),
                    (None, true) => el
                        .bg(raised)
                        .text_color(on)
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer(),
                    (None, false) => el.text_color(off).cursor_pointer(),
                })
                .when_some(tip, |el, tip| {
                    el.aria_description(tip.clone())
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                })
                .child(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(tab, cx)))
                .test_support()
        };
        h_flex()
            .flex_none()
            .mx_4()
            .mb_2()
            .p(px(2.))
            .gap(px(2.))
            .rounded_full()
            .bg(track)
            .children(TABS.map(side))
    }
}

impl Render for ReviewPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = Button::new("review-close")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip(CLOSE)
            .accessibility_label(CLOSE)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Close)));
        let header = h_flex()
            .flex_none()
            .justify_between()
            .px_4()
            .py_3()
            .child(
                said("review-title", "Review")
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx)),
            )
            .child(close);
        let default = self.default_branch().to_string();
        let (note, files) = match &self.listings[slot(self.tab)] {
            None => (Some("Loading changes\u{2026}".to_string()), Vec::new()),
            Some(Err(e)) => (Some(format!("Could not read the changes: {e}")), Vec::new()),
            Some(Ok(l)) if l.files.is_empty() && l.more == 0 => {
                (Some(diff::empty(self.tab, &default)), Vec::new())
            }
            Some(Ok(l)) => (None, l.files.iter().map(diff::title).collect()),
        };
        v_flex()
            .size_full()
            .child(header)
            .when(self.session.is_none(), |el| {
                el.child(
                    said("review-note", NO_SESSION)
                        .px_4()
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(aurora::nevoa(cx)),
                )
            })
            .when(self.session.is_some(), |el| {
                el.child(self.tabs(cx))
                    .when_some(note, |el, note| {
                        el.child(
                            said("review-note", note)
                                .px_4()
                                .text_size(fonts::ui(cx, 13.))
                                .text_color(aurora::nevoa(cx)),
                        )
                    })
                    .children(
                        files
                            .into_iter()
                            .enumerate()
                            .map(|(i, title)| {
                                said(("review-file", i), title)
                                    .px_4()
                                    .text_size(fonts::ui(cx, 12.))
                                    .text_color(aurora::tinta(cx))
                            })
                            .collect::<Vec<_>>(),
                    )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use wai_settings::Settings;

    use super::{NO_SESSION, ReviewEvent, ReviewPane};
    use crate::app;
    use crate::chat::ChatSession;
    use crate::git::tests::{git, repo_with};
    use crate::workspace::Workspace;
    use crate::workspace::tests::click;
    use crate::workspace::tests::{review_sessions, wait_until};
    use gpui_kit::Entity;
    use std::path::{Path, PathBuf};

    fn bare_pane(cx: &mut TestAppContext) -> (Entity<ReviewPane>, &mut VisualTestContext) {
        cx.update(|cx| app::init(&Settings::default(), cx));
        cx.add_window_view(|window, cx| ReviewPane::new(None, window, cx))
    }

    #[gpui_kit::test]
    fn rev_no_session_reads_open_a_session(cx: &mut TestAppContext) {
        let (_pane, cx) = bare_pane(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label("Review");
            window.find_by_label(NO_SESSION);
        });
    }

    #[gpui_kit::test]
    fn rev_close_button_emits_close(cx: &mut TestAppContext) {
        let (pane, cx) = bare_pane(cx);
        let closed = Rc::new(RefCell::new(0));
        cx.update(|_, cx| {
            let closed = closed.clone();
            cx.subscribe(&pane, move |_, event: &ReviewEvent, _| {
                if matches!(event, ReviewEvent::Close) {
                    *closed.borrow_mut() += 1;
                }
            })
            .detach()
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label("Close Review, \u{2318}\u{2325}R");
        });
        click("review-close", cx);
        assert_eq!(*closed.borrow(), 1);
    }

    /// `n` sessions in `dirs` (the rest keep their folder) with Review open on the first.
    fn reviewing<'a>(
        n: usize,
        dirs: &[&Path],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ReviewPane>,
        Vec<Entity<ChatSession>>,
        &'a mut VisualTestContext,
    ) {
        let (workspace, cx) = review_sessions(n, cx);
        let sessions = workspace.read_with(cx, |w: &Workspace, _| w.sessions.clone());
        for (session, dir) in sessions.iter().zip(dirs) {
            session.update(cx, |s, _| s.cwd = dir.to_path_buf());
        }
        // Review shows the session last focused.
        workspace.update_in(cx, |w, window, cx| w.focus_pane(0, window, cx));
        crate::workspace::tests::toggle_review_pane(&workspace, cx);
        let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
        (workspace, pane, sessions, cx)
    }

    fn seen(label: &str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label(label).is_some()
        })
    }

    fn see(label: &str, cx: &mut VisualTestContext) {
        wait_until(cx, label, |cx| seen(label, cx));
    }

    fn tab(id: &'static str, cx: &mut VisualTestContext) -> gpui_kit::test::ElementSnapshot {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id)
        })
    }

    /// A repository on `feat` (one commit past `main`) with `a.txt` edited and `new.txt` untracked.
    fn feature_repo(tmp: &Path) -> PathBuf {
        let repo = repo_with(&tmp.join("repo"), &["feat"]);
        std::fs::write(repo.join("a.txt"), "changed").unwrap();
        std::fs::write(repo.join("new.txt"), "n").unwrap();
        repo
    }

    #[gpui_kit::test]
    fn rev_tabs_show_their_file_counts(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("Against main 3", cx);
        see("Uncommitted 2", cx);
        see("This Turn 0", cx);
    }

    #[gpui_kit::test]
    fn rev_review_opens_on_uncommitted(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("Uncommitted 2", cx);
        assert_eq!(tab("review-tab-uncommitted", cx).selected(), Some(true));
        assert_eq!(tab("review-tab-this-turn", cx).selected(), Some(false));
        assert_eq!(tab("review-tab-against", cx).selected(), Some(false));
    }

    #[gpui_kit::test]
    fn rev_picking_a_tab_shows_its_diff(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("new.txt", cx);
        assert!(
            !seen("feat.txt", cx),
            "Uncommitted does not list the branch's commit"
        );
        click("review-tab-against", cx);
        see("feat.txt", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_switching_session_keeps_the_tab_or_falls_back(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            repo_with(&tmp.path().join("a"), &["feat"]),
            repo_with(&tmp.path().join("b"), &["other"]),
        );
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let (workspace, _pane, _sessions, cx) = reviewing(3, &[&a, &b, &plain], cx);
        see("Against main 1", cx);
        click("review-tab-against", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true));
        workspace.update_in(cx, |w, window, cx| w.focus_pane(1, window, cx));
        see("Against main 1", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true), "kept");
        workspace.update_in(cx, |w, window, cx| w.focus_pane(2, window, cx));
        wait_until(cx, "This Turn", |cx| {
            tab("review-tab-this-turn", cx).selected() == Some(true)
        });
    }

    #[gpui_kit::test]
    fn rev_outside_git_selects_this_turn_and_disables_the_rest(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[tmp.path()], cx);
        wait_until(cx, "This Turn", |cx| {
            tab("review-tab-this-turn", cx).selected() == Some(true)
        });
        for id in ["review-tab-uncommitted", "review-tab-against"] {
            assert_eq!(
                tab(id, cx).description(),
                Some("Not a Git repository"),
                "{id}"
            );
        }
        click("review-tab-uncommitted", cx);
        assert_eq!(tab("review-tab-this-turn", cx).selected(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_no_commits_lists_all_files_and_disables_against(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("fresh");
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&dir], cx);
        see("Uncommitted 2", cx);
        see("a.txt", cx);
        see("b.txt", cx);
        assert_eq!(
            tab("review-tab-against", cx).description(),
            Some("No commits yet")
        );
    }

    #[gpui_kit::test]
    fn rev_unrelated_history_disables_against(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        git(&repo, &["checkout", "--orphan", "other"]);
        git(&repo, &["commit", "-m", "unrelated"]);
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        wait_until(cx, "the tip", |cx| {
            tab("review-tab-against", cx).description().is_some()
        });
        assert_eq!(
            tab("review-tab-against", cx).description(),
            Some("No common commit with main")
        );
    }

    #[gpui_kit::test]
    fn rev_first_load_reads_loading_changes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let other = repo_with(&tmp.path().join("other"), &[]);
        let (workspace, pane, sessions, cx) = reviewing(2, &[&other, &repo], cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        // Nothing runs between the switch and the frame: the tab has no result yet.
        let loading = cx.update(|window, cx| {
            pane.update(cx, |p, cx| p.set_session(Some(sessions[1].clone()), cx));
            window.render_frame(cx);
            window
                .try_find_by_label("Loading changes\u{2026}")
                .is_some()
        });
        assert!(loading, "it reads Loading changes\u{2026}");
        let _ = workspace;
        see("new.txt", cx);
        assert!(!seen("Loading changes\u{2026}", cx));
    }

    #[gpui_kit::test]
    fn rev_empty_tabs_read_their_words(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("No uncommitted changes.", cx);
        click("review-tab-against", cx);
        see("No changes against main.", cx);
        click("review-tab-this-turn", cx);
        see("No turn has changed files yet.", cx);
    }

    #[gpui_kit::test]
    fn rev_git_failure_reads_its_first_error_line(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        std::fs::write(repo.join(".git/index"), "not an index").unwrap();
        let out = std::process::Command::new("git")
            .args(["diff", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let line = String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap()
            .trim()
            .to_string();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see(&format!("Could not read the changes: {line}"), cx);
    }

    #[gpui_kit::test]
    fn rev_refreshes_coalesce_into_one_run(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, pane, sessions, cx) = reviewing(2, &[&repo, &repo], cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        let before = pane.read_with(cx, |p, _| p.runs());
        cx.update(|_, cx| {
            pane.update(cx, |p, cx| {
                p.set_session(Some(sessions[1].clone()), cx);
                for _ in 0..5 {
                    p.refresh(cx);
                }
            });
        });
        wait_until(cx, "the runs", |cx| !pane.read_with(cx, |p, _| p.busy()));
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(pane.read_with(cx, |p, _| p.runs()) - before, 2);
    }

    #[gpui_kit::test]
    fn rev_stale_result_is_dropped(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            repo_with(&tmp.path().join("a"), &[]),
            repo_with(&tmp.path().join("b"), &[]),
        );
        std::fs::write(a.join("a-only.txt"), "a").unwrap();
        std::fs::write(b.join("b-only.txt"), "b").unwrap();
        let c = repo_with(&tmp.path().join("c"), &[]);
        let (_workspace, pane, sessions, cx) = reviewing(3, &[&c, &a, &b], cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        cx.update(|_, cx| {
            pane.update(cx, |p, cx| {
                // A's run is in flight when the pane moves on to B.
                p.set_session(Some(sessions[1].clone()), cx);
                p.set_session(Some(sessions[2].clone()), cx);
            });
        });
        see("b-only.txt", cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        assert!(!seen("a-only.txt", cx), "A's result was dropped");
    }
}
