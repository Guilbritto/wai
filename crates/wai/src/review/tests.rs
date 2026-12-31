//! Review's tests: its tabs, diff, comments and footer.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{TestAppContext, VisualTestContext};
use wai_settings::Settings;

use super::diff::{self, Words};
use super::{
    EDGE, FOLD, LEAD, NO_SESSION, ReviewEvent, ReviewPane, TABS, slot, tab_id, text_width,
};
use crate::chat::ChatSession;
use crate::git::tests::{git, repo_with};
use crate::source_control::tests::{in_repo, settle};
use crate::workspace::Workspace;
use crate::workspace::tests::click;
use crate::workspace::tests::{review_sessions, wait_until};
use crate::{app, aurora};
use gpui_kit::{
    AppContext as _, Background, Bounds, Context, Entity, IntoElement, Pixels, Point, Quad, Render,
    ScaledPixels, Window, point, px, size,
};
use std::path::{Path, PathBuf};

use super::diff::Item;
use gpui_kit::ElementId;
use gpui_kit::test::ElementSnapshot;

/// Review in a window of its own.
struct Alone(Entity<ReviewPane>);

impl Render for Alone {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::column(&self.0, gpui_kit::div().into_any_element(), cx)
    }
}

fn bare_pane(cx: &mut TestAppContext) -> (Entity<ReviewPane>, &mut VisualTestContext) {
    cx.update(|cx| app::init(&Settings::default(), cx));
    let (alone, cx) =
        cx.add_window_view(|window, cx| Alone(cx.new(|cx| ReviewPane::new(None, window, cx))));
    (alone.read_with(cx, |alone, _| alone.0.clone()), cx)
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
        window.find_by_label("Close review, \u{2318}\u{2325}R");
    });
    click("review-close", cx);
    assert_eq!(*closed.borrow(), 1);
}

/// In a split the two panes' titles are on one line.
#[gpui_kit::test]
fn rev_header_lines_up_with_the_chat_panes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[tmp.path()], cx);
    cx.simulate_resize(size(px(1600.), px(700.)));
    let [chat, title, close] = ["session-title", "review-title", "review-close"]
        .map(|id| element(id, cx).bounds().center().y);
    assert!((title - chat).abs() < px(0.6), "{title:?}, chat {chat:?}");
    assert!(
        (close - title).abs() < px(0.6),
        "{close:?}, title {title:?}"
    );
}

/// What is painted now, to be read with `fill`.
pub(crate) fn painted(cx: &mut VisualTestContext) -> (Vec<Quad>, f32) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        (window.painted_quads(), window.scale_factor())
    })
}

/// The top fill at `at`.
pub(crate) fn fill((quads, scale): &(Vec<Quad>, f32), at: Point<Pixels>) -> Option<Background> {
    let at = at.scale(*scale);
    let hit = |q: &&Quad| {
        q.bounds.contains(&at)
            && q.content_mask.bounds.contains(&at)
            && !q.background.is_transparent()
    };
    quads.iter().rfind(hit).map(|q| q.background)
}

/// The quad painted on exactly `at`: its corners, from the top left clockwise, and its fill.
pub(crate) fn quad_on(at: Bounds<Pixels>, cx: &mut VisualTestContext) -> ([f32; 4], Background) {
    let (quads, scale) = painted(cx);
    let sides = |b: Bounds<ScaledPixels>| {
        [b.left(), b.top(), b.right(), b.bottom()].map(ScaledPixels::as_f32)
    };
    let at = sides(at.scale(scale));
    let on = |q: &&Quad| (sides(q.bounds).iter().zip(at)).all(|(a, b)| (a - b).abs() < 1.);
    let quad = quads.iter().rfind(on).expect("a quad there");
    let r = quad.corner_radii;
    let corners = [r.top_left, r.top_right, r.bottom_right, r.bottom_left];
    (corners.map(ScaledPixels::as_f32), quad.background)
}

/// The fill of the button `id`, beside its label.
pub(crate) fn button_fill(
    id: impl Into<ElementId>,
    cx: &mut VisualTestContext,
) -> Option<Background> {
    let at = element(id, cx).bounds();
    fill(&painted(cx), point(at.left() + px(9.), at.center().y))
}

/// How wide a button's label is.
pub(crate) fn label_width(text: &str, cx: &mut VisualTestContext) -> Pixels {
    cx.update(|window, cx| text_width(text, window, cx))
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
    see("This turn 0", cx);
}

#[gpui_kit::test]
fn rev_tabs_are_as_wide_as_the_widest_and_sit_left(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = feature_repo(tmp.path());
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    see("Against main 3", cx);
    let [turn, uncommitted, against] = TABS.map(|t| tab(tab_id(t), cx).bounds());
    for other in [uncommitted, against] {
        assert!((other.size.width - turn.size.width).abs() < px(0.5));
    }
    // Not stretched to the close button's column, and under the pane's title.
    let (close, title) = cx.update(|window, cx| {
        window.render_frame(cx);
        let title = window.find("review-title").bounds();
        (window.find("review-close").bounds(), title)
    });
    assert!(against.right() < close.left());
    assert!(
        (turn.left() - title.left()).abs() < px(4.),
        "{turn:?} {title:?}"
    );
}

/// A narrow Review drops the tabs' counts, then takes shorter names; no name is ever cut.
#[gpui_kit::test]
fn rev_tabs_shorten_before_a_name_is_cut(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = feature_repo(tmp.path());
    let (_workspace, pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    see("Against main 3", cx);
    // The tabs' left edge, the room they have and what they say, in a window `width` wide.
    let at = |width: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(width), px(700.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let left = window.find("review-title").bounds().left();
            // The fold button is at the end of the row.
            let right = window.find("review-close").bounds().right() + px(8. - EDGE - FOLD);
            let (words, _) = pane.read(cx).tab_words(right - left, window, cx);
            (left, right - left, words)
        })
    };
    // The narrowest window of each step: there a name is the closest to a cut.
    let mut steps: Vec<(Words, f32)> = Vec::new();
    for width in (26..=53).rev().map(|n| n as f32 * 30.) {
        let (_, _, words) = at(width, cx);
        match steps.last_mut() {
            Some((last, narrowest)) if *last == words => *narrowest = width,
            _ => steps.push((words, width)),
        }
    }
    use Words::{Counted, Named, Short, Shortest};
    let said: Vec<_> = steps.iter().map(|(words, _)| *words).collect();
    assert_eq!(said, [Counted, Named, Short, Shortest]);
    for (words, width) in steps {
        let (left, room, _) = at(width, cx);
        for t in TABS {
            // The chosen tab is semibold, the wider weight.
            click(tab_id(t), cx);
            let (name, whole) = (
                element(("review-tab-name", slot(t)), cx).bounds(),
                diff::tab_name(t, "main", words),
            );
            let whole = cx.update(|window, cx| text_width(&whole, window, cx));
            assert!(
                (name.size.width - whole).abs() < px(1.),
                "{t:?} at {width}: {name:?}, whole {whole:?}"
            );
            let side = tab(tab_id(t), cx).bounds();
            assert!(name.left() >= side.left() + px(5.), "{t:?} at {width}");
            assert!(
                side.right() <= left + room + px(FOLD),
                "{t:?} at {width}: {side:?}"
            );
            // A tab with no files has no button.
            let fold = cx.update(|window, _| window.try_find("review-fold"));
            let over = fold.is_some_and(|fold| fold.bounds().intersects(&side));
            assert!(!over, "{t:?} at {width}: under the button");
        }
        // The count that is not drawn is still said.
        see("Against main 3", cx);
    }
}

/// Whether a tooltip shows once the pointer has rested on `id`; it rests on `away` first.
pub(crate) fn tip_on(
    id: impl Into<ElementId>,
    away: impl Into<ElementId>,
    cx: &mut VisualTestContext,
) -> bool {
    let count = |cx: &mut VisualTestContext| painted(cx).0.len();
    hover(away, cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    let before = count(cx);
    hover(id, cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    count(cx) > before
}

#[gpui_kit::test]
fn rev_short_tabs_have_a_tooltip(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = feature_repo(tmp.path());
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    see("Against main 3", cx);
    let tip = |cx: &mut VisualTestContext| tip_on("review-tab-against", "review-title", cx);
    cx.simulate_resize(size(px(1600.), px(700.)));
    assert!(!tip(cx), "nothing is left out");
    cx.simulate_resize(size(px(900.), px(700.)));
    assert!(tip(cx), "its count is left out");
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
    std::fs::write(b.join("extra.txt"), "x").unwrap();
    let plain = tmp.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let (workspace, _pane, _sessions, cx) = reviewing(3, &[&a, &b, &plain], cx);
    see("Against main 1", cx);
    click("review-tab-against", cx);
    assert_eq!(tab("review-tab-against", cx).selected(), Some(true));
    workspace.update_in(cx, |w, window, cx| w.focus_pane(1, window, cx));
    see("Against main 2", cx);
    see("extra.txt", cx);
    assert_eq!(tab("review-tab-against", cx).selected(), Some(true), "kept");
    workspace.update_in(cx, |w, window, cx| w.focus_pane(2, window, cx));
    wait_until(cx, "This turn", |cx| {
        tab("review-tab-this-turn", cx).selected() == Some(true)
    });
}

#[gpui_kit::test]
fn rev_outside_git_selects_this_turn_and_disables_the_rest(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[tmp.path()], cx);
    wait_until(cx, "This turn", |cx| {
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
    std::fs::write(dir.join(".gitignore"), "skip.txt\n").unwrap();
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    std::fs::write(dir.join("b.txt"), "b").unwrap();
    std::fs::write(dir.join("skip.txt"), "s").unwrap();
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&dir], cx);
    see("Uncommitted 3", cx);
    click("review-fold", cx);
    let labels = |id: &'static str, cx: &mut VisualTestContext| -> Vec<_> {
        (0usize..6)
            .filter_map(|ix| {
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    window
                        .try_find((id, ix))
                        .map(|e| e.label().map(str::to_string))
                })
            })
            .collect()
    };
    // The ignored skip.txt is not listed; `.gitignore` names it in its line.
    assert_eq!(
        labels("review-name", cx),
        [".gitignore", "a.txt", "b.txt"].map(|t| Some(t.to_string()))
    );
    let signs = labels("review-sign", cx);
    assert_eq!(signs.len(), 3, "one line per file");
    assert!(signs.iter().all(|s| s.as_deref() == Some("+")), "{signs:?}");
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
        let muted = pane.read(cx).note(cx).map(|(_, ink)| ink) == Some(aurora::nevoa(cx));
        let said = window.try_find_by_label("Loading changes\u{2026}");
        // What there is to compare is not known yet: no tab says that it is off.
        let on = pane.read(cx);
        let on = TABS.iter().all(|tab| on.disabled(*tab).is_none());
        said.is_some() && muted && on
    });
    assert!(loading, "it reads Loading changes\u{2026}, muted");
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
    let (_workspace, pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    let ink =
        |cx: &mut VisualTestContext| pane.read_with(cx, |p, cx| p.note(cx).map(|(_, ink)| ink));
    see(&format!("Could not read the changes: {line}"), cx);
    let red = cx.update(|_, cx| aurora::erro(cx));
    assert_eq!(ink(cx), Some(red), "not a note like the others");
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

    // Idle: refreshes inside the settling time make one run.
    let before = pane.read_with(cx, |p, _| p.runs());
    for _ in 0..5 {
        pane.update(cx, |p, cx| p.refresh(cx));
        cx.executor().advance_clock(super::SETTLE / 10);
        cx.run_until_parked();
    }
    wait_until(cx, "the run", |cx| !pane.read_with(cx, |p, _| p.busy()));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(pane.read_with(cx, |p, _| p.runs()) - before, 1);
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

fn element(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> ElementSnapshot {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id)
    })
}

/// Review on a fresh repository holding `files` (name, bytes), none tracked.
fn untracked<'a>(
    files: &[(String, Vec<u8>)],
    cx: &'a mut TestAppContext,
) -> (Entity<ReviewPane>, PathBuf, &'a mut VisualTestContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with(&tmp.path().join("repo"), &[]);
    for (name, bytes) in files {
        std::fs::write(repo.join(name), bytes).unwrap();
    }
    let (_workspace, pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    std::mem::forget(tmp);
    (pane, repo, cx)
}

fn file(name: &str, text: &str) -> (String, Vec<u8>) {
    (name.to_string(), text.as_bytes().to_vec())
}

#[gpui_kit::test]
fn cpr_show_picks_the_tab_and_puts_the_file_on_top(cx: &mut TestAppContext) {
    // Tall cards: a short list cannot scroll its last files to the top.
    let text: String = (0..80).map(|n| format!("line {n}\n")).collect();
    let files: Vec<_> = (0..8).map(|n| file(&format!("f{n}.txt"), &text)).collect();
    let (pane, _repo, cx) = untracked(&files, cx);
    see("f0.txt", cx);
    pane.update(cx, |p, cx| p.pick(super::Tab::ThisTurn, cx));
    pane.update(cx, |p, cx| p.show(super::Tab::Uncommitted, "f5.txt", cx));
    wait_until(cx, "the file on top", |cx| {
        pane.read_with(cx, |p, _| p.tab == super::Tab::Uncommitted) && on_top(&pane, cx) == "f5.txt"
    });
    see("line 0", cx);
}

/// The file at the top of the page; empty when what is there is not a file's row.
fn on_top(pane: &Entity<ReviewPane>, cx: &mut VisualTestContext) -> String {
    pane.read_with(cx, |p, _| {
        let at = p.list.logical_scroll_top().item_ix.checked_sub(LEAD);
        let item = at.and_then(|at| p.items.get(at));
        let file = item.and_then(|item| item.file(&p.groups));
        file.map_or(String::new(), |file| file.path.clone())
    })
}

#[gpui_kit::test]
fn rev_file_header_reads_path_and_counts(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = feature_repo(tmp.path());
    std::fs::write(repo.join("a.txt"), "x\ny\n").unwrap();
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    see("a.txt", cx);
    // a.txt lost its one line and gained two; new.txt is one added line.
    see("+2 \u{2212}1", cx);
    see("new.txt", cx);
    see("+1 \u{2212}0", cx);
}

/// The folders of a long path give way to the file's name, and the counts stay.
#[gpui_kit::test]
fn rev_file_name_stays_whole_in_a_narrow_review(cx: &mut TestAppContext) {
    let long = "a-folder-with-a-long-name/another-folder-with-one/file.txt";
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with(&tmp.path().join("repo"), &[]);
    std::fs::create_dir_all(repo.join(long).parent().unwrap()).unwrap();
    std::fs::write(repo.join(long), "x\n").unwrap();
    let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    see(long, cx);
    let parts = |cx: &mut VisualTestContext| {
        [
            ("review-title", 0usize),
            ("review-name", 0),
            ("review-counts", 0),
        ]
        .map(|id| element(id, cx).bounds())
    };
    cx.simulate_resize(size(px(2400.), px(700.)));
    let [whole, name, counts] = parts(cx);
    cx.simulate_resize(size(px(900.), px(700.)));
    let [cut, name_now, counts_now] = parts(cx);
    assert!(cut.size.width < whole.size.width, "{cut:?} {whole:?}");
    assert!((name_now.size.width - name.size.width).abs() < px(0.5));
    assert!((counts_now.size.width - counts.size.width).abs() < px(0.5));
    assert!(counts_now.right() <= px(900. - EDGE), "{counts_now:?}");
}

#[gpui_kit::test]
fn rev_rows_show_number_sign_and_text(cx: &mut TestAppContext) {
    let (_pane, _repo, cx) = untracked(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("alpha", cx);
    let label = |id: &'static str, ix: usize, cx: &mut VisualTestContext| {
        element((id, ix), cx).label().map(str::to_string)
    };
    assert_eq!(label("review-number", 1, cx).as_deref(), Some("1"));
    assert_eq!(label("review-sign", 1, cx).as_deref(), Some("+"));
    assert_eq!(label("review-text", 1, cx).as_deref(), Some("alpha"));
    assert_eq!(label("review-number", 2, cx).as_deref(), Some("2"));
    assert_eq!(label("review-text", 2, cx).as_deref(), Some("beta"));
}

#[gpui_kit::test]
fn rev_long_lines_wrap(cx: &mut TestAppContext) {
    let long = "word ".repeat(200);
    let (_pane, _repo, cx) = untracked(&[file("f.txt", &format!("{long}\nshort\n"))], cx);
    see("short", cx);
    let height = |ix: usize, cx: &mut VisualTestContext| {
        element(("review-row", ix), cx).bounds().size.height
    };
    assert!(height(1, cx) >= gpui_kit::px(40.), "the long line wraps");
    assert!(
        height(2, cx) <= gpui_kit::px(21.),
        "a short line stays on one row"
    );
}

#[gpui_kit::test]
fn rev_binary_file_reads_binary_file_changed(cx: &mut TestAppContext) {
    let (_pane, _repo, cx) = untracked(&[("b.bin".to_string(), vec![0, 1, 2, 0, 255])], cx);
    see("b.bin", cx);
    see("Binary file changed", cx);
}

#[gpui_kit::test]
fn rev_305_files_show_300_and_more_files_not_shown(cx: &mut TestAppContext) {
    let files: Vec<_> = (0..305)
        .map(|n| file(&format!("f{n:03}.txt"), "x\n"))
        .collect();
    let (pane, _repo, cx) = untracked(&files, cx);
    see("Uncommitted 305", cx);
    wait_until(cx, "the files", |cx| {
        pane.read_with(cx, |p, _| p.items.len()) > 300
    });
    let (headers, last, list) = pane.read_with(cx, |p, _| {
        let headers = p
            .items
            .iter()
            .filter(|i| matches!(i, Item::File { .. }))
            .count();
        (headers, p.items.len() - 1, p.list.clone())
    });
    assert_eq!(headers, 300);
    list.scroll_to(gpui_kit::ListOffset {
        item_ix: LEAD + last,
        offset_in_item: gpui_kit::px(0.),
    });
    see("5 more files not shown", cx);
}

#[gpui_kit::test]
fn rev_open_file_to_see_all_emits_open_file(cx: &mut TestAppContext) {
    let text: String = (1..=2500).map(|n| format!("line {n}\n")).collect();
    let (pane, repo, cx) = untracked(&[file("big.txt", &text)], cx);
    see("big.txt", cx);
    let opened = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, cx| {
        let opened = opened.clone();
        cx.subscribe(&pane, move |_, event: &ReviewEvent, _| {
            if let ReviewEvent::OpenFile { path, line } = event {
                opened.borrow_mut().push((path.clone(), *line));
            }
        })
        .detach()
    });
    let last = pane.read_with(cx, |p, _| p.scroll_to_last());
    see(super::diff::OPEN_FILE, cx);
    click(("review-open-all", last), cx);
    assert_eq!(*opened.borrow(), vec![(repo.join("big.txt"), 1)]);
}

/// Where the open comment box sits in the list.
fn box_ix(pane: &Entity<ReviewPane>, cx: &mut VisualTestContext) -> Option<usize> {
    pane.read_with(cx, |p, _| {
        p.items.iter().position(|i| matches!(i, Item::Box))
    })
}

fn hover(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover(id, cx);
        window.render_frame(cx);
    });
}

fn plus_seen(ix: usize, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(("review-plus", ix)).is_some()
    })
}

#[gpui_kit::test]
fn rev_hover_shows_comment_plus_on_numbered_lines(cx: &mut TestAppContext) {
    let (_pane, _repo, cx) = untracked(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("beta", cx);
    assert!(!plus_seen(1, cx) && !plus_seen(2, cx), "no plus at rest");
    hover(("review-row", 2usize), cx);
    assert!(plus_seen(2, cx), "the plus is on the hovered line");
    assert!(!plus_seen(1, cx), "and only there");
    assert_eq!(
        element(("review-plus", 2usize), cx).label(),
        Some("Comment on line 2")
    );
}

#[gpui_kit::test]
fn rev_plus_opens_the_box_under_the_line(cx: &mut TestAppContext) {
    let (pane, _repo, cx) = untracked(&[file("f.txt", "alpha\nbeta\ngamma\n")], cx);
    see("gamma", cx);
    hover(("review-row", 2usize), cx);
    click(("review-plus", 2usize), cx);
    let ix = box_ix(&pane, cx).expect("the box is open");
    assert_eq!(ix, 3, "the box follows line 2");
    let (row, boxed) = (
        element(("review-row", 2usize), cx).bounds(),
        element(("review-box", ix), cx).bounds(),
    );
    assert!(boxed.top() >= row.bottom(), "the box sits under the line");
    assert!(
        element(("review-row", 4usize), cx).bounds().top() >= boxed.bottom(),
        "and the next line is below the box"
    );
}

#[gpui_kit::test]
fn rev_drag_selects_a_range_and_opens_the_box_under_the_last(cx: &mut TestAppContext) {
    let (pane, _repo, cx) = untracked(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
    see("a4", cx);
    // From the last line up to the first: the range is still 1 to 3 and ends at line 3.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag_to(("review-number", 3usize), ("review-number", 1usize), cx);
    });
    let ix = box_ix(&pane, cx).expect("the box is open");
    assert_eq!(ix, 4, "the box follows line 3, the last of the range");
    let (row, boxed) = (
        element(("review-row", 3usize), cx).bounds(),
        element(("review-box", ix), cx).bounds(),
    );
    assert!(boxed.top() >= row.bottom());
    assert!(element(("review-row", 5usize), cx).bounds().top() >= boxed.bottom());
    let range = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
    assert_eq!(range, Some((1, 3)));
}

#[gpui_kit::test]
fn rev_drag_released_off_the_numbers_still_opens_the_box(cx: &mut TestAppContext) {
    let (pane, _repo, cx) = untracked(&[file("f.txt", "a1\na2\na3\n")], cx);
    see("a3", cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag_to(("review-number", 2usize), "review-title", cx);
    });
    assert!(box_ix(&pane, cx).is_some(), "the box is open");
    // On its way up to the title the pointer crossed line 1.
    let range = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
    assert_eq!(range, Some((1, 2)));
}

#[gpui_kit::test]
fn rev_no_gesture_on_removed_or_unnumbered_lines(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = feature_repo(tmp.path());
    let (_workspace, pane, _sessions, cx) = reviewing(1, &[&repo], cx);
    see("changed", cx);
    let removed = (1..6)
        .find(|ix| element(("review-sign", *ix), cx).label() == Some("-"))
        .expect("a.txt lost its line");
    hover(("review-row", removed), cx);
    assert!(!plus_seen(removed, cx), "no plus on a removed line");
    cx.update(|window, cx| {
        window.drag_to(("review-number", removed), ("review-number", removed), cx);
    });
    assert!(box_ix(&pane, cx).is_none(), "a removed line takes no box");
    let added = removed + 1;
    assert_eq!(element(("review-sign", added), cx).label(), Some("+"));
    hover(("review-row", added), cx);
    assert!(plus_seen(added, cx), "the added line next to it does");

    // The rows of a file whose text moved carry no numbers.
    pane.update(cx, |p, cx| {
        let slot = super::slot(p.tab);
        if let Some(Ok(listing)) = &p.listings[slot] {
            use crate::chat::edits::DiffRow;
            let copy = |row: &DiffRow| match row {
                DiffRow::Line { number, sign, text } => DiffRow::Line {
                    number: *number,
                    sign: *sign,
                    text: text.clone(),
                },
                DiffRow::Gap => DiffRow::Gap,
            };
            let files = (listing.files.iter())
                .map(|f| super::ReviewFile {
                    path: f.path.clone(),
                    old_path: None,
                    added: f.added,
                    removed: f.removed,
                    body: match &f.body {
                        super::Body::Rows { rows, .. } => {
                            super::Body::Unnumbered(rows.iter().map(copy).collect())
                        }
                        _ => super::Body::Binary,
                    },
                })
                .collect();
            let moved = super::Listing { files, more: 0 };
            p.listings[slot] = Some(Ok(Rc::new(moved)));
        }
        p.relayout(cx);
        cx.notify();
    });
    let line = pane.read_with(cx, |p, _| {
        p.items
            .iter()
            .position(|i| matches!(i, Item::Row { .. }))
            .unwrap()
    });
    hover(("review-row", line), cx);
    assert!(!plus_seen(line, cx), "no plus without numbers");
    cx.update(|window, cx| {
        window.drag_to(("review-number", line), ("review-number", line), cx);
    });
    assert!(box_ix(&pane, cx).is_none());
}

/// Review on a repository of untracked `files`, with the session that is reviewed.
fn commenting<'a>(
    files: &[(String, Vec<u8>)],
    cx: &'a mut TestAppContext,
) -> (
    Entity<ReviewPane>,
    Entity<ChatSession>,
    PathBuf,
    &'a mut VisualTestContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with(&tmp.path().join("repo"), &[]);
    for (name, bytes) in files {
        std::fs::write(repo.join(name), bytes).unwrap();
    }
    let (_workspace, pane, sessions, cx) = reviewing(1, &[&repo], cx);
    std::mem::forget(tmp);
    (pane, sessions[0].clone(), repo, cx)
}

/// Opens the box under list row `ix`, as the user does: hover it, click its "+".
fn open_box(ix: usize, cx: &mut VisualTestContext) {
    hover(("review-row", ix), cx);
    click(("review-plus", ix), cx);
}

fn type_in(text: &str, cx: &mut VisualTestContext) {
    click("review-box-field", cx);
    cx.update(|window, cx| {
        window.input(text, cx);
        window.render_frame(cx);
    });
}

fn press(key: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.press(key, cx);
        window.render_frame(cx);
    });
}

fn comments(
    session: &Entity<ChatSession>,
    cx: &mut VisualTestContext,
) -> Vec<wai_settings::ReviewComment> {
    session.read_with(cx, |s, _| s.review_comments.clone())
}

#[gpui_kit::test]
fn rev_box_shows_field_hint_and_buttons(cx: &mut TestAppContext) {
    let (pane, _session, _repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("beta", cx);
    open_box(1, cx);
    assert!(box_ix(&pane, cx).is_some());
    element("review-box-field", cx);
    assert_eq!(
        element("review-box-hint", cx).label(),
        Some("\u{2318}\u{21a9} adds it")
    );
    assert_eq!(element("review-box-cancel", cx).label(), Some("Cancel"));
    assert_eq!(element("review-box-add", cx).label(), Some("Add comment"));
}

#[gpui_kit::test]
fn rev_blank_box_cannot_add(cx: &mut TestAppContext) {
    let (pane, session, _repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("beta", cx);
    open_box(1, cx);
    assert_eq!(element("review-box-add", cx).disabled(), Some(true));
    press("cmd-enter", cx);
    type_in("   ", cx);
    assert_eq!(element("review-box-add", cx).disabled(), Some(true));
    press("cmd-enter", cx);
    assert!(comments(&session, cx).is_empty(), "blank text adds nothing");
    assert!(box_ix(&pane, cx).is_some(), "and the box stays");
    type_in("hi", cx);
    assert_ne!(element("review-box-add", cx).disabled(), Some(true));
}

#[gpui_kit::test]
fn rev_add_shows_the_card_under_the_last_line(cx: &mut TestAppContext) {
    let (pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
    see("a4", cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag_to(("review-number", 1usize), ("review-number", 2usize), cx);
    });
    type_in("rename this", cx);
    click("review-box-add", cx);
    let saved = comments(&session, cx);
    assert_eq!(saved.len(), 1);
    assert_eq!(
        (saved[0].path.as_str(), saved[0].start, saved[0].end),
        ("f.txt", 1, 2)
    );
    assert_eq!(saved[0].text, "rename this");
    assert!(box_ix(&pane, cx).is_none(), "the box closed");
    see("rename this", cx);
    let (row, card) = (
        element(("review-row", 2usize), cx).bounds(),
        element(("review-card", 3usize), cx).bounds(),
    );
    assert!(card.top() >= row.bottom(), "the card sits under line 2");
    assert!(element(("review-row", 4usize), cx).bounds().top() >= card.bottom());

    // ⌘↩ adds it the same way. Line 4 is list row 5, under the card.
    open_box(5, cx);
    type_in("and this", cx);
    press("cmd-enter", cx);
    let saved = comments(&session, cx);
    assert_eq!(saved.len(), 2);
    assert_eq!((saved[1].start, saved[1].end), (4, 4));
    assert_eq!(saved[1].text, "and this");
    assert!(
        box_ix(&pane, cx).is_none(),
        "\u{2318}\u{21a9} closed the box"
    );
    see("and this", cx);
}

#[gpui_kit::test]
fn rev_cancel_and_escape_close_without_saving(cx: &mut TestAppContext) {
    let (pane, session, _repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("beta", cx);
    open_box(1, cx);
    type_in("draft", cx);
    click("review-box-cancel", cx);
    assert!(box_ix(&pane, cx).is_none(), "Cancel closes the box");
    assert!(comments(&session, cx).is_empty());
    open_box(1, cx);
    type_in("draft", cx);
    press("escape", cx);
    assert!(box_ix(&pane, cx).is_none(), "Escape closes the box");
    assert!(comments(&session, cx).is_empty());
}

#[gpui_kit::test]
fn rev_box_with_text_blocks_another(cx: &mut TestAppContext) {
    let (pane, _session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
    see("a4", cx);
    open_box(1, cx);
    type_in("keep me", cx);
    // Line 2 is list row 3, under the box.
    hover(("review-row", 3usize), cx);
    click(("review-plus", 3usize), cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag_to(("review-number", 3usize), ("review-number", 4usize), cx);
    });
    let open = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
    assert_eq!(open, Some((1, 1)), "the box with text stays where it is");
    assert_eq!(box_ix(&pane, cx), Some(2));
}

#[gpui_kit::test]
fn rev_empty_box_gives_way_to_a_new_one(cx: &mut TestAppContext) {
    let (pane, _session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
    see("a4", cx);
    open_box(1, cx);
    // Line 2 is list row 3 now, under line 1's box.
    open_box(3, cx);
    let open = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
    assert_eq!(open, Some((2, 2)));
    assert_eq!(box_ix(&pane, cx), Some(3), "one box, under line 2");
}

#[gpui_kit::test]
fn rev_open_box_holds_the_refresh(cx: &mut TestAppContext) {
    let (pane, _session, repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("beta", cx);
    open_box(1, cx);
    std::fs::write(repo.join("f.txt"), "alpha\nbeta\ngamma\n").unwrap();
    pane.update(cx, |p, cx| p.refresh(cx));
    wait_until(cx, "the pass ends", |cx| {
        !pane.read_with(cx, |p, _| p.busy())
    });
    assert!(
        !seen("gamma", cx),
        "the new line waits while the box is open"
    );
    assert!(box_ix(&pane, cx).is_some());
    click("review-box-cancel", cx);
    see("gamma", cx);
}

#[gpui_kit::test]
fn rev_picking_a_tab_drops_the_held_refresh(cx: &mut TestAppContext) {
    let (pane, _session, repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
    see("Uncommitted 1", cx);
    open_box(1, cx);
    type_in("keep me", cx);
    std::fs::write(repo.join("g.txt"), "g").unwrap();
    pane.update(cx, |p, cx| p.refresh(cx));
    wait_until(cx, "the held pass", |cx| {
        pane.read_with(cx, |p, _| p.held.is_some())
    });
    std::fs::write(repo.join("h.txt"), "h").unwrap();
    click("review-tab-against", cx);
    see("Uncommitted 3", cx);
    assert!(box_ix(&pane, cx).is_some(), "the box with text stays");
    click("review-box-cancel", cx);
    assert!(seen("Uncommitted 3", cx), "the older pass is not applied");
}

fn note(path: &str, start: u32, end: u32, text: &str) -> wai_settings::ReviewComment {
    wai_settings::ReviewComment {
        path: path.to_string(),
        start,
        end,
        text: text.to_string(),
    }
}

fn seed(
    session: &Entity<ChatSession>,
    comments: Vec<wai_settings::ReviewComment>,
    cx: &mut VisualTestContext,
) {
    session.update(cx, |s, cx| s.set_comments(comments, cx));
}

#[gpui_kit::test]
fn rev_card_shows_you_lines_and_buttons(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\n")], cx);
    see("a3", cx);
    seed(&session, vec![note("f.txt", 1, 2, "rename it")], cx);
    see("rename it", cx);
    assert_eq!(
        element(("review-card-you", 0usize), cx).label(),
        Some("You")
    );
    assert_eq!(
        element(("review-card-lines", 0usize), cx).label(),
        Some(super::diff::range_words(1, 2).as_str())
    );
    assert_eq!(
        element(("review-edit", 0usize), cx).label(),
        Some("Edit comment")
    );
    assert_eq!(
        element(("review-delete", 0usize), cx).label(),
        Some("Delete comment")
    );
    let (row, card) = (
        element(("review-row", 2usize), cx).bounds(),
        element(("review-card", 3usize), cx).bounds(),
    );
    assert!(card.top() >= row.bottom(), "the card follows its last line");
}

/// A comment, saved or being written, sits in the file card's fill, with the same air over
/// and under it.
#[gpui_kit::test]
fn rev_comments_sit_inside_the_file_card(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
    see("a4", cx);
    let notes = ["one", "two"].map(|text| note("f.txt", 1, 1, text));
    seed(&session, notes.into(), cx);
    see("two", cx);
    // The file's name, line 1, its two cards, line 2, then its box.
    open_box(4, cx);
    let mut at = |id: &'static str, ix: usize| element((id, ix), cx).bounds();
    let [first, second, open] =
        [("review-card", 2), ("review-card", 3), ("review-box", 5)].map(|(id, ix)| at(id, ix));
    let [one, two, three, four] = [1, 4, 6, 7].map(|ix| at("review-row", ix));
    let air = first.top() - one.bottom();
    assert!(air > px(6.), "a comment does not touch the code: {air:?}");
    for (what, gap) in [
        ("between the cards", second.top() - first.bottom()),
        ("under the cards", two.top() - second.bottom()),
        ("over the box", open.top() - two.bottom()),
        ("under the box", three.top() - open.bottom()),
    ] {
        assert!((gap - air).abs() < px(0.5), "{what}: {gap:?}, not {air:?}");
    }
    // Left of the comments only the file card is painted, with no gap in it. The lines are
    // tinted, so they are skipped.
    let ground = cx.update(|_, cx| Background::from(crate::terminal_view::ground(cx)));
    let frame = painted(cx);
    for (from, to) in [(one.bottom(), two.top()), (two.bottom(), three.top())] {
        let mut y = from + px(0.5);
        while y < to {
            let seen = fill(&frame, point(four.left() + px(4.), y));
            assert_eq!(seen, Some(ground), "a gap in the file card at {y:?}");
            y += px(1.);
        }
    }
}

/// Comments start at the code; a narrow pane gives them the room of the line numbers.
#[gpui_kit::test]
fn rev_comments_use_the_gutter_of_a_narrow_review(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    // The file's name, line 1, its card, line 2, then its box.
    open_box(3, cx);
    for (width, inset) in [(1600., 62.), (900., 12.)] {
        cx.simulate_resize(size(px(width), px(700.)));
        let row = element(("review-row", 1usize), cx).bounds();
        for id in [("review-card", 2usize), ("review-box", 4)] {
            let at = element(id, cx).bounds();
            let (left, right) = (at.left() - row.left(), row.right() - at.right());
            assert!(
                (left - px(inset)).abs() < px(0.5),
                "{id:?} at {width}: {left:?}"
            );
            assert!(
                (right - px(12.)).abs() < px(0.5),
                "{id:?} at {width}: {right:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn rev_edit_opens_the_box_with_the_text(cx: &mut TestAppContext) {
    let (pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "first draft")], cx);
    see("first draft", cx);
    click(("review-edit", 0usize), cx);
    let value = pane.read_with(cx, |p, cx| {
        p.open_box
            .as_ref()
            .map(|b| b.input.read(cx).value().to_string())
    });
    assert_eq!(value.as_deref(), Some("first draft"));
    assert_eq!(
        element("review-box-hint", cx).label(),
        Some("\u{2318}\u{21a9} saves it")
    );
    assert_eq!(element("review-box-add", cx).label(), Some("Save"));
    assert_eq!(element("review-box-cancel", cx).label(), Some("Cancel"));
    click("review-box-cancel", cx);
    assert_eq!(
        comments(&session, cx)[0].text,
        "first draft",
        "Cancel keeps it"
    );
    see("first draft", cx);

    // ⌘↩ saves it.
    click(("review-edit", 0usize), cx);
    click("review-box-field", cx);
    press("cmd-a", cx);
    cx.update(|window, cx| window.input("saved by keys", cx));
    press("cmd-enter", cx);
    assert_eq!(comments(&session, cx)[0].text, "saved by keys");
    assert!(pane.read_with(cx, |p, _| p.open_box.is_none()));
    see("saved by keys", cx);
}

#[gpui_kit::test]
fn rev_saved_edit_shows_the_new_text(cx: &mut TestAppContext) {
    let (pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "first draft")], cx);
    see("first draft", cx);
    click(("review-edit", 0usize), cx);
    click("review-box-field", cx);
    press("cmd-a", cx);
    cx.update(|window, cx| window.input("second draft", cx));
    click("review-box-add", cx);
    assert_eq!(comments(&session, cx).len(), 1);
    assert_eq!(comments(&session, cx)[0].text, "second draft");
    assert!(pane.read_with(cx, |p, _| p.open_box.is_none()));
    see("second draft", cx);
    assert!(!seen("first draft", cx));
}

#[gpui_kit::test]
fn rev_delete_removes_the_comment(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(
        &session,
        vec![note("f.txt", 1, 1, "one"), note("f.txt", 2, 2, "two")],
        cx,
    );
    see("two", cx);
    click(("review-delete", 0usize), cx);
    let left = comments(&session, cx);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].text, "two");
    assert!(!seen("one", cx), "the card is gone at once");
    see("two", cx);
}

#[gpui_kit::test]
fn rev_comments_show_in_every_tab_with_their_line(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = feature_repo(tmp.path());
    let (_workspace, _pane, sessions, cx) = reviewing(1, &[&repo], cx);
    see("new.txt", cx);
    seed(
        &sessions[0],
        vec![
            note("new.txt", 1, 1, "on the new file"),
            note("feat.txt", 1, 1, "on the branch file"),
        ],
        cx,
    );
    see("on the new file", cx);
    see(super::diff::NOT_IN_DIFF, cx);
    see("feat.txt", cx);
    see("on the branch file", cx);
    click("review-tab-against", cx);
    see("on the branch file", cx);
    assert!(
        !seen(super::diff::NOT_IN_DIFF, cx),
        "feat.txt is in this diff, under its line"
    );
    see("on the new file", cx);
}

fn user_messages(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> usize {
    session.read_with(cx, |s, _| {
        s.model
            .items
            .iter()
            .filter(|i| matches!(i, crate::chat::ChatItem::User { .. }))
            .count()
    })
}

#[gpui_kit::test]
fn rev_footer_counts_and_names_the_agent(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(
        &session,
        vec![note("f.txt", 1, 1, "one"), note("f.txt", 2, 2, "two")],
        cx,
    );
    see(&super::diff::footer(2), cx);
    let agent = session.read_with(cx, |s, _| wai_settings::agent_label(&s.agent));
    assert_eq!(
        element("review-send", cx).label(),
        Some(super::diff::send_label(2, &agent).as_str())
    );
    assert_eq!(element("review-discard", cx).label(), Some("Discard"));
    click(("review-delete", 0usize), cx);
    see(&super::diff::footer(1), cx);
    assert_eq!(
        element("review-send", cx).label(),
        Some(super::diff::send_label(1, &agent).as_str())
    );
}

/// One filled button at a time: the open box's, else Send.
#[gpui_kit::test]
fn rev_send_is_plain_while_a_box_is_open(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    see("one", cx);
    let filled = button_fill("review-send", cx);
    assert_ne!(button_fill("review-discard", cx), filled);
    // The file's name, line 1, its card, then line 2.
    open_box(3, cx);
    type_in("two", cx);
    assert_eq!(button_fill("review-box-add", cx), filled);
    assert_eq!(
        button_fill("review-send", cx),
        button_fill("review-discard", cx),
        "Send is a default button"
    );
    assert_ne!(element("review-send", cx).disabled(), Some(true));
    click("review-box-cancel", cx);
    assert_eq!(button_fill("review-send", cx), filled);
}

/// While a card beside Review waits for the user, the filled button is the card's: the open
/// box's and Send are plain.
#[gpui_kit::test]
fn rev_buttons_are_plain_while_a_card_waits(cx: &mut TestAppContext) {
    use crate::chat::TurnState;
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    see("one", cx);
    let turn = |state: TurnState, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| {
            s.model.state = state;
            cx.notify();
        })
    };
    open_box(3, cx);
    type_in("two", cx);
    let plain = button_fill("review-box-cancel", cx);
    assert_ne!(button_fill("review-box-add", cx), plain);
    turn(TurnState::NeedsYou, cx);
    assert_eq!(button_fill("review-box-add", cx), plain);
    assert_ne!(element("review-box-add", cx).disabled(), Some(true));
    // Send is off then, as in an error, but not a filled button that is off.
    click("review-box-cancel", cx);
    let waiting = button_fill("review-send", cx);
    turn(TurnState::Error("boom".into()), cx);
    assert_ne!(button_fill("review-send", cx), waiting);
    turn(TurnState::Idle, cx);
    assert_ne!(button_fill("review-send", cx), waiting);
}

/// Where the agent's name does not fit beside Discard, Send drops it and is never cut.
#[gpui_kit::test]
fn rev_send_drops_the_agent_in_a_narrow_review(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    let agent = session.read_with(cx, |s, _| wai_settings::agent_label(&s.agent));
    let (whole, short) = (diff::send_label(1, &agent), diff::send_short(1));
    for (width, label) in [(1600., &whole), (900., &short), (760., &short)] {
        cx.simulate_resize(size(px(width), px(700.)));
        let send = element("review-send", cx);
        assert_eq!(send.label(), Some(whole.as_str()), "at {width}");
        let text = cx.update(|window, cx| text_width(label, window, cx));
        let pad = send.bounds().size.width - text;
        assert!(
            px(18.) < pad && pad < px(40.),
            "{label} at {width}: {pad:?}"
        );
    }
    // Both on one line where they fit.
    cx.simulate_resize(size(px(900.), px(700.)));
    let [discard, send] = ["review-discard", "review-send"].map(|id| element(id, cx).bounds());
    assert_eq!(discard.top(), send.top());
    let edge = px(900. - crate::tools::TOOL_BAR - EDGE);
    assert!((send.right() - edge).abs() < px(1.), "{send:?}");
}

/// The comment box's and a card's controls stay inside a narrow pane.
#[gpui_kit::test]
fn rev_comment_controls_fit_a_narrow_review(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 2, "one")], cx);
    // The file's name, its two lines, the card, then the box.
    open_box(2, cx);
    for width in [1600., 900., 760.] {
        cx.simulate_resize(gpui_kit::size(px(width), px(700.)));
        let edge = element("review-footer", cx).bounds().left()..px(width - 8.);
        for id in ["review-box-hint", "review-box-cancel", "review-box-add"] {
            let at = element(id, cx).bounds();
            assert!(
                edge.start <= at.left() && at.right() <= edge.end,
                "{id} at {width}: {at:?}"
            );
        }
        let hint = element("review-box-hint", cx).bounds();
        assert!(hint.size.height < px(24.), "one line at {width}: {hint:?}");
        // Beside the hint or under it, the buttons end where the field does.
        let field = element("review-box-field", cx).bounds();
        let add = element("review-box-add", cx).bounds();
        let off = add.right() - field.right();
        assert!(off.abs() < px(0.6), "{off:?} off the edge at {width}");
        let under = add.top() >= hint.bottom();
        assert_eq!(under, width < 1600., "{width}: {add:?}, {hint:?}");
        let delete = element(("review-delete", 0usize), cx).bounds();
        assert!(delete.right() <= edge.end, "delete at {width}: {delete:?}");
    }
}

/// In a pane too narrow for one line the buttons go under the words, which stay readable.
#[gpui_kit::test]
fn rev_footer_wraps_in_a_narrow_review(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
    see("a2", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    let at = |width: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(gpui_kit::size(px(width), px(700.)));
        let words = element("review-footer", cx).bounds();
        let discard = element("review-discard", cx).bounds();
        (words, discard, element("review-send", cx).bounds())
    };
    let (words, discard, send) = at(1600., cx);
    let line = words.size.height;
    assert!(discard.left() >= words.right() && send.left() >= discard.right());
    for width in [900., 760.] {
        let (words, discard, send) = at(width, cx);
        assert!(
            words.size.height <= line * 2.,
            "{width}: {words:?}, a line is {line:?}"
        );
        assert!(words.size.width >= px(119.), "{width}: {words:?}");
        for button in [discard, send] {
            let beside = button.left() >= words.right();
            assert!(
                beside || button.top() >= words.bottom(),
                "{width}: {button:?} {words:?}"
            );
        }
        // Under the words or beside them, they end at the pane's edge.
        let edge = element("review-close", cx).bounds().right() + px(8. - EDGE);
        let off = send.right() - edge;
        assert!(off.abs() < px(0.6), "{off:?} off the edge at {width}");
    }
}

#[gpui_kit::test]
fn rev_no_comments_no_footer(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\n")], cx);
    see("a1", cx);
    assert!(cx.update(|window, cx| {
        window.render_frame(cx);
        ["review-footer", "review-send", "review-discard"]
            .iter()
            .all(|id| window.try_find(*id).is_none())
    }));
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    see("one", cx);
    element("review-footer", cx);
}

#[gpui_kit::test]
fn rev_send_is_disabled_while_the_session_cannot_take_it(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\n")], cx);
    see("a1", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    see("one", cx);
    assert_ne!(element("review-send", cx).disabled(), Some(true));
    let before = user_messages(&session, cx);
    let id = session.read_with(cx, |s, _| s.id.clone());
    type Block = fn(&mut ChatSession, &mut gpui_kit::Context<ChatSession>);
    let cases: [(&str, Block); 4] = [
        ("starting", |s, _| s.id.clear()),
        ("an approval or a question", |s, _| {
            s.model.state = crate::chat::TurnState::NeedsYou
        }),
        ("in error", |s, _| {
            s.model.state = crate::chat::TurnState::Error("boom".into())
        }),
        ("in the terminal", |s, cx| {
            s.open_terminal(Some("/bin/cat".into()), true, cx)
        }),
    ];
    for (why, block) in cases {
        session.update(cx, |s, cx| {
            block(s, cx);
            cx.notify();
        });
        assert_eq!(element("review-send", cx).disabled(), Some(true), "{why}");
        click("review-send", cx);
        assert_eq!(comments(&session, cx).len(), 1, "nothing was sent: {why}");
        assert_eq!(user_messages(&session, cx), before, "{why}");
        session.update(cx, |s, cx| {
            s.id = id.clone();
            s.model.state = crate::chat::TurnState::Idle;
            cx.notify();
        });
    }
}

#[gpui_kit::test]
fn rev_double_send_sends_one_message(cx: &mut TestAppContext) {
    let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\n")], cx);
    see("a1", cx);
    seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
    see("one", cx);
    let before = user_messages(&session, cx);
    let at = element("review-send", cx).bounds().center();
    cx.simulate_click(at, Default::default());
    cx.simulate_click(at, Default::default());
    assert_eq!(user_messages(&session, cx), before + 1, "one message went");
    assert!(comments(&session, cx).is_empty(), "and the comments left");
}

#[gpui_kit::test]
fn rev_long_first_file_of_many_stays_folded(cx: &mut TestAppContext) {
    let lines = |n: usize| (0..n).map(|i| format!("line {i}\n")).collect::<String>();
    // A first file of many past LONG stays folded so the other files remain in sight.
    let (pane, _repo, cx) = untracked(&[file("c.txt", &lines(21)), file("d.txt", "b\n")], cx);
    see("d.txt", cx);
    assert!(!pane.read_with(cx, |p, _| p.is_open("c.txt")));
    assert!(!pane.read_with(cx, |p, _| p.is_open("d.txt")));
}

#[gpui_kit::test]
fn rev_short_first_file_of_many_opens(cx: &mut TestAppContext) {
    let lines = |n: usize| (0..n).map(|i| format!("line {i}\n")).collect::<String>();
    let (pane, _repo, cx) = untracked(&[file("c.txt", &lines(20)), file("d.txt", "b\n")], cx);
    see("line 0", cx);
    assert!(pane.read_with(cx, |p, _| p.is_open("c.txt")));
}

#[gpui_kit::test]
fn rev_lone_long_file_opens(cx: &mut TestAppContext) {
    let lines = |n: usize| (0..n).map(|i| format!("line {i}\n")).collect::<String>();
    let (pane, _repo, cx) = untracked(&[file("c.txt", &lines(21))], cx);
    see("line 0", cx);
    assert!(pane.read_with(cx, |p, _| p.is_open("c.txt")));
}

#[gpui_kit::test]
fn rev_fold_all_persists_across_session_switch(cx: &mut TestAppContext) {
    let lines = |n: usize| (0..n).map(|i| format!("line {i}\n")).collect::<String>();
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (
        repo_with(&tmp.path().join("a"), &[]),
        repo_with(&tmp.path().join("b"), &[]),
    );
    std::fs::write(a.join("a1.txt"), "short\n").unwrap();
    std::fs::write(a.join("a2.txt"), "second\n").unwrap();
    std::fs::write(b.join("b1.txt"), lines(25)).unwrap();
    std::fs::write(b.join("b2.txt"), "other\n").unwrap();
    let (workspace, pane, _sessions, cx) = reviewing(2, &[&a, &b], cx);
    see("short", cx);
    assert!(pane.read_with(cx, |p, _| p.is_open("a1.txt")));
    assert!(!pane.read_with(cx, |p, _| p.is_open("a2.txt")));

    // Expand all carries over to a session whose first file is long.
    click("review-fold", cx);
    see("second", cx);
    workspace.update_in(cx, |w, window, cx| w.focus_pane(1, window, cx));
    see("other", cx);
    assert!(pane.read_with(cx, |p, _| p.is_open("b1.txt")));
    assert!(pane.read_with(cx, |p, _| p.is_open("b2.txt")));

    // Collapse all carries back to the session whose first file would otherwise open itself.
    click("review-fold", cx);
    wait_until(cx, "b1 folded", |cx| {
        !pane.read_with(cx, |p, _| p.is_open("b1.txt"))
    });
    workspace.update_in(cx, |w, window, cx| w.focus_pane(0, window, cx));
    see("a1.txt", cx);
    assert!(!pane.read_with(cx, |p, _| p.is_open("a1.txt")));
    assert!(!pane.read_with(cx, |p, _| p.is_open("a2.txt")));
}

/// A repository with `new.rs` staged, and `lib.rs` and `notes.md` changed.
fn sorted_repo(dir: &Path) -> PathBuf {
    let repo = repo_with(dir, &[]);
    std::fs::write(repo.join("lib.rs"), "one\ntwo\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "lib"]);
    std::fs::write(repo.join("new.rs"), "a\nb\nc\n").unwrap();
    git(&repo, &["add", "new.rs"]);
    std::fs::write(repo.join("lib.rs"), "one\nthree\n").unwrap();
    std::fs::write(repo.join("notes.md"), "x\n").unwrap();
    repo
}

/// The path of the file whose row has the keyboard.
fn on_row(pane: &Entity<ReviewPane>, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let files = pane.read(cx).files.clone();
        let mut on = files.iter().filter(|(_, focus)| focus.is_focused(window));
        on.next().map(|(path, _)| path.clone())
    })
}

/// The agent commits the file while a comment on it is being written: the box keeps its text and
/// the caret, and the comment is added.
#[gpui_kit::test]
fn rev_a_comment_being_written_outlives_its_file(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = sorted_repo(&tmp.path().join("repo"));
    let (workspace, session, sc, cx) = in_repo(&repo, cx);
    let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
    // The heading, the file, its first line.
    see("b", cx);
    open_box(2, cx);
    type_in("keep me", cx);
    git(&repo, &["commit", "-m", "new"]);
    sc.update(cx, |sc, cx| sc.refresh(cx));
    settle(600, &sc, cx);
    assert!(!seen("new.rs, 3 added, 0 removed", cx), "it is committed");
    assert!(seen(diff::NOT_IN_DIFF, cx));
    assert!(box_ix(&pane, cx).is_some(), "the box stays");
    press("secondary-enter", cx);
    assert_eq!(comments(&session, cx), [note("new.rs", 1, 1, "keep me")]);
}

/// Enter opens a file and folds it, the arrows go from one to the next past the headings, and the
/// keyboard stays on a file that its own button moves to another group.
#[gpui_kit::test]
fn rev_the_keyboard_opens_and_stages_files(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = sorted_repo(&tmp.path().join("repo"));
    let (workspace, _session, sc, cx) = in_repo(&repo, cx);
    let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
    let is_open =
        |path: &str, cx: &mut VisualTestContext| pane.read_with(cx, |p, _| p.is_open(path));
    click("review-tab-uncommitted", cx);
    let reached = (0..60).any(|_| {
        press("tab", cx);
        on_row(&pane, cx).as_deref() == Some("new.rs")
    });
    assert!(reached, "Tab reaches the first file");
    assert!(is_open("new.rs", cx));
    press("enter", cx);
    assert!(!is_open("new.rs", cx));
    press("down", cx);
    assert_eq!(on_row(&pane, cx).as_deref(), Some("lib.rs"));
    press("enter", cx);
    assert!(is_open("lib.rs", cx));
    press("up", cx);
    assert_eq!(on_row(&pane, cx).as_deref(), Some("new.rs"));
    press("down", cx);

    // Discard, then Stage.
    press("tab", cx);
    press("tab", cx);
    let stage = element("sc-row-Changes-lib.rs-stage", cx);
    assert_eq!(stage.focused(), Some(true));
    press("enter", cx);
    settle(600, &sc, cx);
    assert!(is_open("lib.rs", cx), "the button does not fold its file");
    element("sc-row-Staged-lib.rs", cx);
    assert_eq!(on_row(&pane, cx).as_deref(), Some("lib.rs"));
}

/// The commit area stays on top of the scrolled page while the message has the caret, and
/// Cmd+Return commits from there. Without the caret it scrolls away with the page.
#[gpui_kit::test]
fn rev_the_commit_area_stays_while_the_message_is_typed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = sorted_repo(&tmp.path().join("repo"));
    std::fs::write(repo.join("lib.rs"), "line\n".repeat(400)).unwrap();
    let (workspace, _session, sc, cx) = in_repo(&repo, cx);
    let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
    click("review-fold", cx);
    let button = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.try_find("sc-primary").map(|b| b.bounds())
        })
    };
    let top = button(cx).expect("the commit area");
    pane.read_with(cx, |p, _| p.scroll_to_last());
    assert_eq!(button(cx), None, "it scrolls with the page");
    pane.read_with(cx, |p, _| p.list.scroll_to(gpui_kit::ListOffset::default()));
    click("sc-message", cx);
    cx.simulate_input("add new");
    pane.read_with(cx, |p, _| p.scroll_to_last());
    assert_eq!(button(cx), Some(top), "where it was");
    press("secondary-enter", cx);
    settle(600, &sc, cx);
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]).trim(), "add new");
}

/// One filled button on the page: Commit, until a comment is being written or waits to be sent.
/// A folded file says how many comments it has.
#[gpui_kit::test]
fn rev_commit_is_plain_while_there_are_comments(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = sorted_repo(&tmp.path().join("repo"));
    let (_workspace, session, _sc, cx) = in_repo(&repo, cx);
    see("b", cx);
    click("sc-message", cx);
    cx.simulate_input("add new");
    let filled = button_fill("sc-primary", cx);
    open_box(2, cx);
    let plain = button_fill("sc-primary", cx);
    assert_ne!(plain, filled, "a comment is being written");
    click("review-box-cancel", cx);
    assert_eq!(button_fill("sc-primary", cx), filled);
    seed(&session, vec![note("new.rs", 1, 1, "one")], cx);
    see("one", cx);
    assert_eq!(button_fill("sc-primary", cx), plain, "a comment waits");
    assert_eq!(button_fill("review-send", cx), filled);
    assert!(!seen("1 comment", cx), "it is in sight");
    click("sc-row-Staged-new.rs", cx);
    assert!(seen("1 comment", cx) && !seen("one", cx));
}

/// Source control may be all that is told of a change (the folder is not the project's): the
/// lines are read again with it.
#[gpui_kit::test]
fn rev_a_new_status_reads_the_lines_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = sorted_repo(&tmp.path().join("repo"));
    let (workspace, _session, sc, cx) = in_repo(&repo, cx);
    // Nothing watches the repository from here on.
    workspace.update(cx, |w, _| w.watch = None);
    click("sc-row-Changes-lib.rs", cx);
    see("three", cx);
    std::fs::write(repo.join("lib.rs"), "one\nthree\nfresh\n").unwrap();
    sc.update(cx, |sc, cx| sc.refresh(cx));
    settle(600, &sc, cx);
    see("fresh", cx);
}
