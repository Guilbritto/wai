//! The project tabs, "+", what waits and the account.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    ElementId, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
};

use super::tabs::{drop_place, tab_names};
use crate::chat::{ChatSession, TurnState};
use crate::sidebar::tests::{center_of, label};
use crate::workspace::tests::{
    click, fake_live, menu_item, menu_rows, pane_session, start_now, wait_until,
};
use crate::workspace::{Place, Workspace};

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};

fn folders<const N: usize>(names: [&str; N]) -> (tempfile::TempDir, [PathBuf; N]) {
    let tmp = tempfile::tempdir().unwrap();
    let folders = names.map(|name| {
        let folder = tmp.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder.canonicalize().unwrap()
    });
    (tmp, folders)
}

fn go(workspace: &Entity<Workspace>, folder: &Path, cx: &mut VisualTestContext) {
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.visit(folder, window, cx)));
    cx.run_until_parked();
}

/// The tabs' names, and the one on screen.
fn tabs(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<String>, Option<usize>) {
    workspace.read_with(cx, |w, _| {
        let name = |folder: &Path| folder.file_name().unwrap().to_string_lossy().into_owned();
        let names = w.tabs.list.iter().map(|tab| name(&tab.folder));
        (names.collect(), w.tabs.active)
    })
}

/// Tabs `a`, `b` and `c`, the last on screen, without the launch's.
fn three(
    cx: &mut TestAppContext,
) -> (
    [PathBuf; 3],
    Entity<Workspace>,
    &mut VisualTestContext,
    (tempfile::TempDir, tempfile::TempDir),
) {
    let (tmp, folders) = folders(["a", "b", "c"]);
    let (workspace, cx, user) = fake_live(cx, "");
    folders.iter().for_each(|folder| go(&workspace, folder, cx));
    workspace.update(cx, |w, cx| {
        w.tabs.list.remove(0);
        w.tabs.active = Some(2);
        cx.notify();
    });
    cx.run_until_parked();
    (folders, workspace, cx, (tmp, user))
}

fn hover(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    let at = center_of(id, cx);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

fn rest(ms: u64, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn ask(session: &Entity<ChatSession>, state: TurnState, cx: &mut VisualTestContext) {
    session.update(cx, |s, cx| {
        s.model.state = state;
        cx.notify();
    });
    cx.run_until_parked();
}

fn names(tabs: &[&str]) -> Vec<String> {
    tabs.iter().map(|t| t.to_string()).collect()
}

#[test]
fn no_two_tabs_read_the_same() {
    let named = |paths: &[&str]| tab_names(&paths.iter().map(PathBuf::from).collect::<Vec<_>>());
    assert_eq!(named(&["/x/wai", "/x/site"]), names(&["wai", "site"]));
    assert_eq!(
        named(&["/x/Developer/wai", "/x/old/wai", "/x/site"]),
        names(&["wai, Developer", "wai, old", "site"])
    );
    assert_eq!(
        named(&["/a/src/wai", "/b/src/wai", "/b/tmp/wai"]),
        names(&["wai, a/src", "wai, b/src", "wai, tmp"])
    );
}

#[test]
fn a_dragged_tab_takes_the_place_it_passed_the_middle_of() {
    let tabs: Vec<_> = [0., 100., 200.]
        .map(|x| (px(x), px(x + 90.)))
        .into_iter()
        .collect();
    let to = |from, x| drop_place(from, px(x), &tabs);
    assert_eq!([to(0, 60.), to(0, 140.)], [0, 0]);
    assert_eq!([to(0, 150.), to(0, 900.)], [1, 2]);
    assert_eq!([to(2, 146.), to(2, 140.), to(2, -5.)], [2, 1, 0]);
}

/// A click shows the project, and brings the active one back from another place. The × is there
/// under the pointer only, and closes without showing; so does a middle click.
#[gpui_kit::test]
fn a_tab_shows_and_closes_its_project(cx: &mut TestAppContext) {
    let (_, workspace, cx, _tmp) = three(cx);
    click(("project-tab", 0usize), cx);
    assert_eq!(tabs(&workspace, cx), (names(&["a", "b", "c"]), Some(0)));
    let selected = |ix: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("project-tab", ix)).selected()
        })
    };
    assert_eq!([0, 1].map(|ix| selected(ix, cx)), [Some(true), Some(false)]);

    click("place-home", cx);
    click(("project-tab", 0usize), cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Project);
    cx.simulate_keystrokes("secondary-,");
    click(("project-tab", 0usize), cx);
    assert!(workspace.read_with(cx, |w, _| w.settings_view().is_none()));

    let width = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("project-tab", 1usize)).bounds()
        })
    };
    let before = width(cx);
    assert!(label(("project-close", 1usize), cx).is_none());
    hover(("project-tab", 1usize), cx);
    assert_eq!(
        label(("project-close", 1usize), cx).as_deref(),
        Some("Close b")
    );
    assert_eq!(width(cx), before, "nothing moves");
    click(("project-close", 1usize), cx);
    assert_eq!(tabs(&workspace, cx), (names(&["a", "c"]), Some(0)));

    let at = center_of(("project-tab", 1usize), cx);
    cx.simulate_mouse_down(at, MouseButton::Middle, NONE);
    cx.simulate_mouse_up(at, MouseButton::Middle, NONE);
    assert_eq!(tabs(&workspace, cx), (names(&["a"]), Some(0)));
}

/// A drag of 6 px or more moves the tab where the line says and shows nothing else: the place on
/// screen stays, and so does the window (its `start_window_move` panics here).
#[gpui_kit::test]
fn a_tab_is_dragged_to_another_place(cx: &mut TestAppContext) {
    let (_, workspace, cx, _tmp) = three(cx);
    click("place-home", cx);
    let (first, last) = (
        center_of(("project-tab", 0usize), cx),
        center_of(("project-tab", 2usize), cx),
    );
    let left = Some(MouseButton::Left);
    cx.simulate_mouse_move(first, None, NONE);
    cx.simulate_mouse_down(first, MouseButton::Left, NONE);
    cx.simulate_mouse_move(first + point(px(5.), px(0.)), left, NONE);
    assert!(label("project-drop", cx).is_none());
    cx.simulate_mouse_move(last + point(px(3.), px(200.)), left, NONE);
    let (line, tab) = cx.update(|window, cx| {
        window.render_frame(cx);
        let bounds = |id: ElementId| window.find(id).bounds();
        (
            bounds("project-drop".into()),
            bounds(("project-tab", 2usize).into()),
        )
    });
    assert!(line.center().x > tab.center().x, "{line:?} {tab:?}");
    cx.simulate_mouse_move(last + point(px(3.), px(0.)), left, NONE);
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Home);
    cx.simulate_mouse_up(last + point(px(3.), px(0.)), MouseButton::Left, NONE);
    cx.run_until_parked();
    assert_eq!(tabs(&workspace, cx), (names(&["b", "c", "a"]), Some(1)));
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Home);
    assert!(label("project-drop", cx).is_none());

    // Let go where it was: it stays, and the next click is one.
    cx.simulate_mouse_down(first, MouseButton::Left, NONE);
    cx.simulate_mouse_move(first + point(px(8.), px(0.)), left, NONE);
    cx.simulate_mouse_up(first, MouseButton::Left, NONE);
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Home);
    click(("project-tab", 0usize), cx);
    assert_eq!(tabs(&workspace, cx), (names(&["b", "c", "a"]), Some(0)));
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Project);
}

/// The strip is one stop of Tab: the arrows go along it, Enter shows, Delete closes and Shift+F10
/// opens the menu.
#[gpui_kit::test]
fn the_tabs_work_from_the_keyboard(cx: &mut TestAppContext) {
    let (_, workspace, cx, _tmp) = three(cx);
    let focused = |cx: &mut VisualTestContext| {
        (0..3usize).find(|ix| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                (window.try_find(("project-tab", *ix)))
                    .is_some_and(|tab| tab.focused() == Some(true))
            })
        })
    };
    for _ in 0..60 {
        if focused(cx).is_some() {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    assert_eq!(focused(cx), Some(2), "the active one is the stop");
    cx.simulate_keystrokes("right");
    assert_eq!(focused(cx), Some(0));
    cx.simulate_keystrokes("right");
    assert_eq!(focused(cx), Some(1));
    assert!(label(("project-close", 1usize), cx).is_some());
    cx.simulate_keystrokes("shift-f10");
    let menu = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_all_by_label("Close the others").len()
    });
    assert_eq!(menu, 1);
    cx.simulate_keystrokes("escape");
    assert_eq!(focused(cx), Some(1));
    cx.simulate_keystrokes("delete");
    assert_eq!(tabs(&workspace, cx), (names(&["a", "c"]), Some(1)));
}

/// The number of a tab is of the sessions that wait in it, not on the one on screen; the button
/// goes to each in turn and leaves with the last.
#[gpui_kit::test]
fn what_waits_is_counted_and_visited(cx: &mut TestAppContext) {
    let ([a, _, c], workspace, cx, _tmp) = three(cx);
    assert!(label("topbar-waiting", cx).is_none());
    go(&workspace, &a, cx);
    let first = start_now(&workspace, cx);
    go(&workspace, &c, cx);
    let last = start_now(&workspace, cx);
    ask(&first, TurnState::NeedsYou, cx);
    assert_eq!(
        label("topbar-waiting", cx).as_deref(),
        Some("1 waiting for you")
    );
    ask(&last, TurnState::Error("it broke".into()), cx);
    let tab = |ix: usize, cx: &mut VisualTestContext| label(("project-tab", ix), cx).unwrap();
    assert_eq!(tab(0, cx), "a, 1 waiting for you");
    assert_eq!(tab(2, cx), "c", "it is on screen");

    let shown = |cx: &mut VisualTestContext| pane_session(&workspace, 0, cx).entity_id();
    let mut seen = Vec::new();
    for _ in 0..2 {
        click("topbar-waiting", cx);
        seen.push(shown(cx));
    }
    seen.sort();
    let mut both = vec![first.entity_id(), last.entity_id()];
    both.sort();
    assert_eq!(seen, both);
    // Behind another place, the one in focus is not seen: the longest wait comes first again.
    let longest = workspace.read_with(cx, |w, cx| w.waiting(cx)[0].entity_id());
    if shown(cx) != longest {
        click("topbar-waiting", cx);
    }
    click("place-home", cx);
    click("topbar-waiting", cx);
    assert_eq!(shown(cx), longest);

    ask(&first, TurnState::Idle, cx);
    ask(&last, TurnState::Idle, cx);
    assert!(label("topbar-waiting", cx).is_none());
}

/// Resting on a tab opens a card with its sessions; a click on one shows it.
#[gpui_kit::test]
fn a_tabs_card_has_its_sessions(cx: &mut TestAppContext) {
    let ([a, _, c], workspace, cx, _tmp) = three(cx);
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    ask(&session, TurnState::NeedsYou, cx);
    go(&workspace, &c, cx);
    hover(("project-tab", 0usize), cx);
    rest(150, cx);
    assert!(label("project-card", cx).is_none());
    rest(100, cx);
    assert!(label("project-card", cx).is_some());
    let row = label(("project-session", 0usize), cx).unwrap();
    assert!(row.ends_with(", Waiting"), "{row}");
    hover(("project-session", 0usize), cx);
    rest(1_000, cx);
    click(("project-session", 0usize), cx);
    assert_eq!(tabs(&workspace, cx).1, Some(0));
    assert_eq!(pane_session(&workspace, 0, cx), session);
    assert!(label("project-card", cx).is_none());
}

#[gpui_kit::test]
fn a_tabs_menu(cx: &mut TestAppContext) {
    let ([a, b, _], workspace, cx, _tmp) = three(cx);
    menu_item(("project-tab", 1usize), "Copy path", cx);
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied, Some(b.display().to_string()));
    menu_item(("project-tab", 0usize), super::tabs::REVEAL, cx);
    assert_eq!(
        workspace.read_with(cx, |w, _| w.revealed.clone()),
        std::slice::from_ref(&a)
    );
    menu_item(("project-tab", 1usize), "New session here", cx);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.tabs.active, Some(1));
        assert_eq!(w.panes[0].draft().unwrap().read(cx).folder, b);
    });
    menu_item(("project-tab", 0usize), "Close project", cx);
    assert_eq!(tabs(&workspace, cx), (names(&["b", "c"]), Some(0)));
    menu_item(("project-tab", 0usize), "Reopen the last closed one", cx);
    assert_eq!(tabs(&workspace, cx), (names(&["a", "b", "c"]), Some(0)));
    menu_item(("project-tab", 1usize), "Close the others", cx);
    assert_eq!(tabs(&workspace, cx), (names(&["b"]), Some(0)));
    menu_item(("project-tab", 0usize), "Open", cx);
}

/// "Close the others" is one thing done: one toast, whose Undo brings every tab back in its place
/// and shows the one that was on screen.
#[gpui_kit::test]
fn the_others_close_and_come_back_together(cx: &mut TestAppContext) {
    let (_, workspace, cx, _tmp) = three(cx);
    start_now(&workspace, cx);
    menu_item(("project-tab", 1usize), "Close the others", cx);
    assert_eq!(tabs(&workspace, cx), (names(&["b"]), Some(0)));
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
    rest(500, cx);
    assert_eq!(
        label("toast-words", cx).as_deref(),
        Some("Closed 2 projects. Their session stays open.")
    );
    click("undo", cx);
    assert_eq!(tabs(&workspace, cx), (names(&["a", "b", "c"]), Some(2)));

    // Without Undo, the last closed comes back first, in its place too.
    menu_item(("project-tab", 1usize), "Close the others", cx);
    cx.simulate_keystrokes("secondary-shift-t");
    assert_eq!(tabs(&workspace, cx), (names(&["a", "b"]), Some(0)));
    cx.simulate_keystrokes("secondary-shift-t");
    assert_eq!(tabs(&workspace, cx), (names(&["a", "b", "c"]), Some(2)));
}

/// Shift+F10 opens the bar's own menu from any of its buttons, and Esc gives the keys back. With
/// Search hidden the account's disc is still there to bring it back.
#[gpui_kit::test]
fn the_bars_menu_opens_from_the_keyboard(cx: &mut TestAppContext) {
    let (_, _, cx, _tmp) = three(cx);
    let focus = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
    // From the active tab: "+", the search, the account.
    let reach = |stops: usize, cx: &mut VisualTestContext| {
        let tab = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(("project-tab", 2usize)).focused() == Some(true)
            })
        };
        for _ in 0..80 {
            if tab(cx) {
                break;
            }
            cx.simulate_keystrokes("tab");
        }
        assert!(tab(cx), "Tab does not reach the tabs");
        for _ in 0..stops {
            cx.simulate_keystrokes("tab");
        }
        focus(cx)
    };
    let search = reach(2, cx);
    cx.simulate_keystrokes("shift-f10");
    assert_eq!(menu_rows(cx), [("Search".to_string(), false)]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(menu_rows(cx).is_empty());
    assert_eq!(focus(cx), search);
    for (stops, shown) in [(3, false), (2, true)] {
        let account = reach(stops, cx);
        cx.simulate_keystrokes("shift-f10");
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(label("topbar-palette", cx).is_some(), shown);
        assert_eq!(focus(cx), account);
    }
}

/// The disc names who is signed in, whatever the sync is doing.
#[gpui_kit::test]
fn the_disc_names_the_account(cx: &mut TestAppContext) {
    let (workspace, cx, _user) = fake_live(cx, "");
    assert_eq!(
        label("topbar-account", cx).as_deref(),
        Some("Account, not signed in")
    );
    let stored = wai_account::store::Stored {
        session: "s".into(),
        github_token: "t".into(),
        key: [7; 32],
        login: "octocat".into(),
        avatar_url: String::new(),
    };
    workspace.update(cx, |w, cx| {
        w.account.update(cx, |a, cx| a.signed_in_as(stored, cx))
    });
    assert_eq!(
        label("topbar-account", cx).as_deref(),
        Some("Account, octocat")
    );
}

/// "+" finds a folder wai knows and opens it; Esc closes it.
#[gpui_kit::test]
fn plus_opens_a_project(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (_, workspace, cx, _tmp) = three(cx);
    hover(("project-tab", 0usize), cx);
    click(("project-close", 0usize), cx);
    assert_eq!(tabs(&workspace, cx).0, names(&["b", "c"]));
    click("project-add", cx);
    assert!(label("project-adding", cx).is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(label("project-adding", cx).is_none());

    click("project-add", cx);
    cx.simulate_input("/a");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(label("project-adding", cx).is_none());
    assert_eq!(tabs(&workspace, cx), (names(&["a", "b", "c"]), Some(0)));

    // Under the folders, the last row is the clone's.
    click("project-add", cx);
    cx.simulate_keystrokes("up enter");
    cx.run_until_parked();
    assert!(label("clone-url", cx).is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    // What finds no folder leaves the other two ways.
    click("project-add", cx);
    cx.simulate_input("no such folder");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(label("clone-url", cx).is_some());
}

/// With twenty tabs in a narrow window the active one is in view, whole, and the actions stay.
#[gpui_kit::test]
fn many_tabs_scroll_in_a_narrow_window(cx: &mut TestAppContext) {
    let (workspace, cx, _user) = fake_live(cx, "");
    let tmp = tempfile::tempdir().unwrap();
    for n in 0..20 {
        let folder = tmp.path().join(format!("project-{n}"));
        std::fs::create_dir(&folder).unwrap();
        go(&workspace, &folder, cx);
    }
    for width in [760., 1512.] {
        cx.simulate_resize(size(px(width), px(640.)));
        for key in ["secondary-1", "ctrl-shift-tab"] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            let active = workspace.read_with(cx, |w, _| w.tabs.active.unwrap());
            let (strip, tab, free) = cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let bounds = |id: ElementId| window.find(id).bounds();
                (
                    bounds("projects".into()),
                    bounds(("project-tab", active).into()),
                    bounds("topbar-free".into()),
                )
            });
            assert!(
                tab.left() >= strip.left() && tab.right() <= strip.right(),
                "{width} {key}: {tab:?} {strip:?}"
            );
            assert!(free.size.width >= px(28.));
            let actions = cx.debug_bounds("topbar-actions").unwrap();
            assert!(actions.right() <= px(width) && actions.left() >= free.right());
        }
    }
}

/// A long name gives way at the smallest widths: what waits, the search and the account stay whole.
#[gpui_kit::test]
fn a_long_name_leaves_room_for_the_actions(cx: &mut TestAppContext) {
    let (_tmp, [long]) = folders([&*"x".repeat(60).leak()]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &long, cx);
    let session = start_now(&workspace, cx);
    ask(&session, TurnState::NeedsYou, cx);
    for width in [620., 700., 1512.] {
        cx.simulate_resize(size(px(width), px(640.)));
        cx.run_until_parked();
        let (strip, waits) = cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let bounds = |id: &'static str| window.find(id).bounds();
            (bounds("projects"), bounds("topbar-waiting"))
        });
        let actions = cx.debug_bounds("topbar-actions").unwrap();
        assert!(strip.right() <= actions.left(), "{width}: {strip:?}");
        assert!(waits.left() >= actions.left() && actions.right() <= px(width));
    }
}

/// A clone is shown when it is there; one that fails says why.
#[gpui_kit::test]
fn a_clone_opens_in_a_tab(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx, _user) = fake_live(cx, "");
    let (tmp, [into]) = folders(["into"]);
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let clone = |url: String, cx: &mut VisualTestContext| {
        let into = into.clone();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.clone_project(url, into, window, cx))
        });
    };
    clone(repo.display().to_string(), cx);
    wait_until(cx, "the clone's tab", |cx| {
        workspace.read_with(cx, |w, _| {
            w.tabs
                .shown()
                .is_some_and(|tab| tab.folder == into.join("repo"))
        })
    });
    clone(repo.display().to_string(), cx);
    wait_until(cx, "why it failed", |cx| {
        label("toast-words", cx).is_some_and(|said| said.contains("Could not clone"))
    });
}
