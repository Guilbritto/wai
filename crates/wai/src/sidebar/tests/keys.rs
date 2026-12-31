//! Tests of the list from the keyboard, and of what a scroll leaves alone.

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    ElementId, Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};

use super::{
    bounds_of, center_of, group, label, named, open_row, opened_by, park, set_areas, type_name,
    with_idle, work_area,
};
use crate::chat::TurnState;
use crate::lifecycle::Lifecycle;
use crate::sidebar::{LINE_PLANS, ROW_DRAWS};
use crate::workspace::Workspace;
use crate::workspace::tests::click;

fn focused(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> bool {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).and_then(|found| found.focused()) == Some(true)
    })
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    for key in keys.split(' ') {
        cx.update(|window, cx| window.render_frame(cx));
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
    }
}

/// Session ids of `ixs`.
fn ids(w: &Entity<Workspace>, ixs: &[usize], cx: &mut VisualTestContext) -> Vec<String> {
    w.read_with(cx, |w, cx| {
        (ixs.iter())
            .map(|ix| w.sessions[*ix].read(cx).id.clone())
            .collect()
    })
}

/// The arrows go from the search through headings and rows and back, and stay at the ends.
#[gpui_kit::test]
fn arrows_go_from_row_to_row(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let group_of = ids(&workspace, &[1], cx);
    workspace.update(cx, |w, cx| {
        let of: Vec<_> = group_of.iter().map(String::as_str).collect();
        w.groups = vec![named("Mine", &of)];
        cx.notify();
    });
    keys("secondary-shift-k down", cx);
    assert!(focused("sec-active", cx), "the first heading");
    keys("down", cx);
    assert!(focused(open_row(0), cx));
    keys("down", cx);
    assert!(focused("sec-areas", cx));
    keys("down", cx);
    assert!(focused(group(0), cx));
    keys("down", cx);
    assert!(focused(open_row(1), cx));
    keys("down down down down", cx);
    assert!(
        !focused("sessions-new", cx) && !focused(open_row(0), cx),
        "it neither leaves the list nor goes around"
    );
    keys("up up up up up up up up up up", cx);
    let search = cx.update(|window, cx| {
        let filter = workspace.read(cx).sessions_filter.clone();
        gpui_kit::Focusable::focus_handle(&filter, cx).contains_focused(window, cx)
    });
    assert!(search, "up from the first is the search");
}

/// Left and right fold a group, Shift+F10 opens the menu the right click does, and what it does
/// works from there.
#[gpui_kit::test]
fn a_group_and_a_work_area_work_from_the_keyboard(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let in_group = ids(&workspace, &[1], cx);
    workspace.update(cx, |w, cx| {
        w.groups = vec![named("Mine", &[&in_group[0]])];
        cx.notify();
    });
    let areas = vec![super::area("Two", &[], cx)];
    set_areas(&workspace, areas, cx);
    let reach = |id: ElementId, cx: &mut VisualTestContext| {
        keys("secondary-shift-k", cx);
        for _ in 0..12 {
            keys("down", cx);
            if focused(id.clone(), cx) {
                return;
            }
        }
        panic!("the arrows never reached {id:?}");
    };
    let folded = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.groups[0].collapsed);
    reach(group(0), cx);
    keys("left", cx);
    assert!(folded(cx) && focused(group(0), cx));
    keys("right", cx);
    assert!(!folded(cx));
    cx.update(|window, cx| window.press("enter", cx));
    cx.run_until_parked();
    assert!(folded(cx), "Enter folds it");

    keys("shift-f10", cx);
    let has = |name: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label(name).is_some()
        })
    };
    assert!(has("Rename group", cx));
    keys("escape", cx);
    assert!(!has("Rename group", cx) && focused(group(0), cx));
    keys("shift-f10 down enter", cx);
    type_name("Ours", "enter", cx);
    assert_eq!(
        workspace.read_with(cx, |w, _| w.groups[0].name.clone()),
        "Ours"
    );
    reach(group(0), cx);
    keys("shift-f10 up enter", cx);
    assert!(workspace.read_with(cx, |w, _| w.groups.is_empty()));

    reach(work_area(0), cx);
    keys("shift-f10", cx);
    assert!(has("Rename work area", cx));
    keys("up enter", cx);
    assert!(workspace.read_with(cx, |w, _| w.work_areas.is_empty()));
}

/// "Rename…" picked in the menu the keyboard opened keeps the caret in the name.
#[gpui_kit::test]
fn a_session_is_renamed_from_its_keyboard_menu(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    keys("secondary-shift-k down down", cx);
    assert!(focused(open_row(0), cx));
    keys("shift-f10", cx);
    crate::workspace::tests::click("Rename…", cx);
    assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
    type_name("By hand", "enter", cx);
    assert_eq!(label(open_row(0), cx).as_deref(), Some("By hand"));
}

/// The row the arrows reach comes into view; scrolling plans no row again and draws only those
/// near the view.
#[gpui_kit::test]
fn a_long_list_follows_the_focus_and_scrolls_for_free(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(24, cx);
    cx.simulate_resize(size(px(1200.), px(500.)));
    cx.run_until_parked();
    let list = bounds_of("open-list", cx).unwrap();
    let before = LINE_PLANS.with(|n| n.get());
    let top = bounds_of(open_row(0), cx).unwrap().top();
    let at = center_of("open-list", cx);
    ROW_DRAWS.with(|n| n.set(0));
    for _ in 0..5 {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(-40.))),
            ..Default::default()
        });
        cx.run_until_parked();
    }
    let drawn = ROW_DRAWS.with(|n| n.get()) / 5;
    assert!((1..20).contains(&drawn), "{drawn} rows a step, of 24");
    assert!(bounds_of(open_row(0), cx).is_none_or(|row| row.top() < top - px(100.)));
    assert_eq!(LINE_PLANS.with(|n| n.get()), before, "no row planned again");

    keys("secondary-shift-k", cx);
    for _ in 0..26 {
        keys("down", cx);
        cx.update(|window, cx| window.render_frame(cx));
    }
    let on = (0..24)
        .find(|ix| focused(open_row(*ix), cx))
        .expect("a row has the focus");
    let row = bounds_of(("open-row", on), cx).unwrap();
    assert!(
        row.top() >= list.top() && row.bottom() <= list.bottom() + px(1.),
        "{row:?} in {list:?}"
    );
}

/// The list, its groups, the top bar and the tab count the same sessions: asks and failures, each
/// once, wherever its row is.
#[gpui_kit::test]
fn every_count_of_those_waiting_agrees(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(5, cx);
    // 0 waits, with 1 idle under it; 2 works, with 3 failed under it; 4 failed, in a group.
    let failed = || TurnState::Error("gone".into());
    let states = [
        TurnState::NeedsYou,
        TurnState::Idle,
        TurnState::Working,
        failed(),
        failed(),
    ];
    for (ix, state) in states.into_iter().enumerate() {
        park(&workspace, ix, Lifecycle::Active, state, cx);
    }
    opened_by(&workspace, 1, 0, cx);
    opened_by(&workspace, 3, 2, cx);
    let grouped = ids(&workspace, &[4], cx);
    workspace.update(cx, |w, cx| {
        w.groups = vec![named("Mine", &[&grouped[0]])];
        w.groups[0].collapsed = true;
        cx.notify();
    });
    assert_eq!(label("sec-needs", cx).as_deref(), Some("Waiting for you 2"));
    assert_eq!(label("sec-working", cx).as_deref(), Some("Working 1"));
    assert_eq!(
        label(("group-needs", 0usize), cx).as_deref(),
        Some("1 needs you")
    );
    assert_eq!(
        label("topbar-waiting", cx).as_deref(),
        Some("3 waiting for you")
    );
    workspace.read_with(cx, |w, cx| {
        let tab = w.tab_of(&w.sessions[0], cx);
        assert_eq!(w.waiting_in(&tab, cx), 3);
    });
}

/// "Compact" in the project's menu shortens the rows while the menu is still open.
#[gpui_kit::test]
fn compact_rows_draw_at_once(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(2, cx);
    let height =
        |cx: &mut VisualTestContext| bounds_of(("open-row", 0usize), cx).unwrap().size.height;
    assert_eq!(height(cx), px(50.));
    click("sidebar-more", cx);
    click("look-compact", cx);
    assert_eq!(height(cx), px(36.));
}
