//! Tests of the folded list, the compact rows, the hover card and the past sessions in "Ended".

use std::time::Duration;

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px};
use wai_agent::SessionSummary;

use super::{
    add, bounds_of, drag, label, open_row, opened_by, park, press, request, snoozed, type_name,
    with_idle, y_of,
};
use crate::app::ToggleSidebar;
use crate::chat::{ChatItem, TurnState, UsageInfo};
use crate::lifecycle::Lifecycle;
use crate::workspace::tests::{fake_settings, menu_item, open, reveal, reveal_card, wait_until};
use crate::workspace::{Place, Workspace};

fn fold(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.toggle_sidebar(&ToggleSidebar, window, cx))
    });
    cx.run_until_parked();
}

/// Folded, each session is a face in the list's order, with a dot on the one that waits; a click
/// shows it and its card names it.
#[gpui_kit::test]
fn the_folded_list_is_faces_in_order(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(4, cx);
    let waits = workspace.read_with(cx, |w, _| w.sessions[2].clone());
    waits.update(cx, |s, _| {
        s.model.on_permission(request("Run ls", false, None))
    });
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    park(&workspace, 1, snoozed(i64::MAX), TurnState::Idle, cx);
    park(&workspace, 2, Lifecycle::Active, TurnState::NeedsYou, cx);
    cx.simulate_keystrokes("secondary-n");
    let sections = {
        let mut rows = [0, 1, 2, 3].map(|ix| (y_of(open_row(ix), cx), ix));
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        rows.map(|(_, ix)| ix)
    };
    fold(&workspace, cx);
    let mut faces = [0, 1, 2, 3].map(|ix| (y_of(("face", ix), cx), ix));
    faces.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(faces.map(|(_, ix)| ix), sections);
    assert_eq!(sections, [2, 3, 1, 0]);
    let said = label(("face", 2usize), cx);
    assert_eq!(said.as_deref(), Some("Session 2, Wants approval: Run ls"));
    let dots: Vec<_> = (0..4usize)
        .filter(|ix| bounds_of(("face-dot", *ix), cx).is_some())
        .collect();
    assert_eq!(dots, [2]);
    assert!(label(("draft-face", 0usize), cx).is_some());

    reveal(("face", 3usize), cx);
    cx.executor().advance_clock(Duration::from_millis(240));
    cx.run_until_parked();
    assert_eq!(label("card-title", cx).as_deref(), Some("Session 3"));
    press(("face", 3usize), cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes[0].session(), Some(&w.sessions[3]))
    });
}

/// Compact: 36 px, a 24 px face, no second line, and the lines of nested rows follow.
#[gpui_kit::test]
fn compact_rows_are_one_line(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    opened_by(&workspace, 1, 0, cx);
    let measure = |cx: &mut VisualTestContext| {
        let row = bounds_of(("open-row", 0usize), cx).unwrap();
        let child = bounds_of(("open-row", 1usize), cx).unwrap();
        let face = bounds_of(("open-glyph", 0usize), cx).unwrap();
        let stem = bounds_of(("row-stem", 0usize), cx).unwrap();
        assert_eq!(stem.left(), face.left() + face.size.width / 2.);
        assert_eq!(child.top(), row.bottom());
        (row.size.height, face.size.width)
    };
    assert_eq!(measure(cx), (px(50.), px(32.)));
    assert_eq!(label(("open-detail", 0usize), cx).as_deref(), Some("Idle"));
    workspace.update(cx, |w, cx| {
        w.compact_rows = !w.compact_rows;
        w.save_state(cx);
        cx.notify();
    });
    assert_eq!(measure(cx), (px(36.), px(24.)));
    assert_eq!(label(("open-detail", 0usize), cx), None);
    let said = cx.update(|window, _| window.find(open_row(1)).description().map(str::to_string));
    assert_eq!(said.as_deref(), Some("Started by Session 0. Idle"));
}

/// The card says what is known, stays under the pointer, and is gone on a click, on Archive and
/// while a menu, a drag or a rename is on.
#[gpui_kit::test]
fn a_card_shows_beside_the_row(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    session.update(cx, |s, cx| {
        s.model.items.push(ChatItem::Agent {
            text: "First.\n\nThe **last** words".into(),
        });
        s.model.usage = Some(UsageInfo {
            used: 50,
            size: 200,
            cost_usd: None,
        });
        cx.notify();
    });
    let card = |cx: &mut VisualTestContext| bounds_of("session-card", cx);
    reveal(open_row(0), cx);
    cx.executor().advance_clock(Duration::from_millis(230));
    cx.run_until_parked();
    assert!(card(cx).is_none(), "not before the rest");
    cx.executor().advance_clock(Duration::from_millis(10));
    cx.run_until_parked();
    let shown = card(cx).expect("the card");
    let row = bounds_of(("open-row", 0usize), cx).unwrap();
    assert!(shown.left() > row.right(), "over the sheet");
    assert_eq!(shown.size.width, px(292.));
    assert_eq!(label("card-words", cx).as_deref(), Some("The last words"));
    assert_eq!(label("card-agent", cx).as_deref(), Some("Agent: fake"));
    assert_eq!(label("card-context", cx).as_deref(), Some("Context: 25%"));
    assert_eq!(label("card-changes", cx), None, "only what is known");
    assert_eq!(label("card-stop", cx), None, "nothing runs");
    park(&workspace, 0, Lifecycle::Active, TurnState::Working, cx);
    assert!(label("card-stop", cx).is_some());

    // On the card it stays.
    cx.simulate_mouse_move(shown.center(), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(card(cx).is_some());
    // "…" opens the row's menu in its place.
    press("card-more", cx);
    assert!(card(cx).is_none());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label("Open to the side");
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    reveal_card(1, cx);
    assert!(card(cx).is_some());
    press(open_row(1), cx);
    assert!(card(cx).is_none(), "a click closes it");
    reveal_card(1, cx);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            let session = w.sessions[1].clone();
            w.rename(crate::workspace::Renamed::Session(session), window, cx)
        })
    });
    assert!(card(cx).is_none(), "not while a name is typed");
    cx.simulate_keystrokes("escape");
    // Archive, from the card.
    park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
    reveal_card(0, cx);
    press(("open-close", 0usize), cx);
    assert!(card(cx).is_none());
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);
}

/// "Ended" holds the done sessions, then the newest five of the past, and "Show all" opens
/// History.
#[gpui_kit::test]
fn ended_shows_the_newest_of_history(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, cx| {
        let row = |ix: usize| SessionSummary {
            id: format!("h{ix}"),
            cwd: w.project.clone(),
            title: Some(format!("Past {ix}")),
            updated_at: Some(format!("2026-11-1{ix}T09:30:00Z")),
        };
        w.history = (0..7).map(|ix| (w.project.clone(), row(ix))).collect();
        let theirs = SessionSummary {
            id: "other".into(),
            cwd: "/elsewhere".into(),
            title: Some("Theirs".into()),
            updated_at: Some("2026-11-20T09:30:00Z".into()),
        };
        w.history.push(("/elsewhere".into(), theirs));
        cx.notify();
    });
    let past = |cx: &mut VisualTestContext| -> Vec<String> {
        let mut rows: Vec<_> = (0..8usize)
            .filter_map(|ix| {
                let name = label(("ended", ix), cx)?;
                Some((y_of(("ended", ix), cx), name))
            })
            .collect();
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        rows.into_iter().map(|(_, name)| name).collect()
    };
    assert_eq!(label("sec-done", cx).as_deref(), Some("Ended 7"));
    assert_eq!(past(cx), ["Past 6", "Past 5", "Past 4", "Past 3", "Past 2"]);
    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("past 0");
    assert_eq!(past(cx), ["Past 0"], "the search finds the older ones");
    cx.simulate_keystrokes("escape");
    press("ended-all", cx);
    workspace.read_with(cx, |w, _| assert_eq!(w.place, Place::History));
    // The keys go to History's own search.
    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("past 1");
    let rows = workspace.read_with(cx, |w, cx| w.filter(cx));
    assert_eq!(rows, "past 1");
}

/// A past session resumes on a click and leaves "Ended".
#[gpui_kit::test]
fn a_past_session_resumes(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, crate::workspace::tests::history_settings(1));
    crate::workspace::tests::load_history(&workspace, 1, cx);
    press(("ended", 0usize), cx);
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() == 1)
    });
    assert_eq!(label(("ended", 0usize), cx), None);
}

/// "Collapse all" folds every group and area; a dragged row still joins a group.
#[gpui_kit::test]
fn collapse_all_folds_groups_and_areas(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    for (what, name) in [("New group", "A"), ("New work area", "B")] {
        add(what, &workspace, cx);
        type_name(name, "enter", cx);
    }
    drag(open_row(0), ("group", 0usize), cx);
    menu_item(open_row(1), "Add to B", cx);
    workspace.update(cx, |w, cx| w.collapse_all(cx));
    workspace.read_with(cx, |w, _| {
        assert!(w.groups[0].collapsed && w.work_areas[0].collapsed)
    });
    assert_eq!(label(open_row(0), cx), None);
    cx.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::none());
}

/// The part of a row's words in the code face: a file by its name, a command whole.
#[test]
fn files_and_commands_are_code() {
    use crate::sidebar::Detail::*;
    use crate::sidebar::rows::drawn_words;
    let code = |detail| {
        let (text, code) = drawn_words(&detail);
        let code = code.map(|at| text[at].to_string());
        (text, code)
    };
    let said = |text: &str, code: Option<&str>| (text.to_string(), code.map(str::to_string));
    assert_eq!(
        code(Doing("Reading src/shop/cart.ts…".into())),
        said("Reading cart.ts", Some("cart.ts"))
    );
    assert_eq!(
        code(Doing("Running npm test…".into())),
        said("Running npm test", Some("npm test"))
    );
    assert_eq!(code(Doing("Thinking…".into())), said("Thinking…", None));
    let edit = |file: &str| Edit {
        who: None,
        file: file.into(),
    };
    assert_eq!(
        code(edit("cart.ts")),
        said("Wants to edit cart.ts", Some("cart.ts"))
    );
    assert_eq!(code(edit("2 files")), said("Wants to edit 2 files", None));
}
