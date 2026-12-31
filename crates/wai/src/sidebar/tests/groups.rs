//! Tests of groups and work areas.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use wai_agent::SessionEvent;
use wai_settings::{AppState, SessionGroup, Settings, WorkArea};

use super::{
    add, area, areas, colors, drag, group, groups, label, named, open_row, press, set_areas,
    type_name, with_sessions, work_area, y_of,
};
use crate::agents::RegistryEvent;
use crate::chat::TurnState;
use crate::workspace::Workspace;
use crate::workspace::tests::{
    click, fake_settings, launch, menu_item, open, open_at, question, reveal_card, start_now,
    wait_until,
};

fn on_screen(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<Option<String>> {
    w.read_with(cx, |w, cx| {
        let id = |p: &crate::workspace::Pane| p.session().map(|s| s.read(cx).id.clone());
        w.panes.iter().map(id).collect()
    })
}

#[gpui_kit::test]
fn work_areas_are_created_and_renamed(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(1, cx);
    let before = on_screen(&workspace, cx);
    add("New work area", &workspace, cx);
    let new = WorkArea {
        name: "New work area".into(),
        ..Default::default()
    };
    assert_eq!(areas(&workspace, cx), std::slice::from_ref(&new));
    assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
    assert_eq!(workspace.read_with(cx, |w, _| w.shown_area), None);
    assert_eq!(on_screen(&workspace, cx), before);
    type_name("Evolution BB", "enter", cx);
    assert_eq!(label(work_area(0), cx).as_deref(), Some("Evolution BB, 0"));

    menu_item(work_area(0), "Rename work area", cx);
    type_name("", "enter", cx);
    assert_eq!(areas(&workspace, cx)[0].name, "Evolution BB");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click(work_area(0), cx);
    });
    cx.run_until_parked();
    type_name("Later", "escape", cx);
    assert_eq!(areas(&workspace, cx)[0].name, "Evolution BB");
}

#[gpui_kit::test]
fn rows_drag_onto_a_work_area_and_back(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    let s = workspace.read_with(cx, |w, _| w.sessions.clone());
    set_areas(&workspace, vec![area("A", &[], cx)], cx);
    let ids = |cx: &mut VisualTestContext, ix: &[usize]| -> Vec<String> {
        ix.iter()
            .map(|&i| s[i].read_with(cx, |s, _| s.id.clone()))
            .collect()
    };
    drag(open_row(0), work_area(0), cx);
    assert_eq!(areas(&workspace, cx)[0].panes, ids(cx, &[0]));
    assert_eq!(label(work_area(0), cx).as_deref(), Some("A, 1"));
    let row = y_of(open_row(0), cx);
    assert!(row > y_of(work_area(0), cx));
    drag(open_row(1), open_row(0), cx);
    assert_eq!(areas(&workspace, cx)[0].panes, ids(cx, &[0, 1]));
    drag(open_row(0), "open-ungrouped", cx);
    assert_eq!(areas(&workspace, cx)[0].panes, ids(cx, &[1]));
    assert_eq!(label("sec-active", cx).as_deref(), Some("Ready 2"));
}

#[gpui_kit::test]
fn clicking_a_work_area_shows_it(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    let s = workspace.read_with(cx, |w, _| w.sessions.clone());
    let id = |cx: &mut VisualTestContext, i: usize| s[i].read_with(cx, |s, _| s.id.clone());
    let (a, b) = (area("A", &[&s[0], &s[1]], cx), area("B", &[&s[2]], cx));
    set_areas(&workspace, vec![a, b], cx);
    press(work_area(0), cx);
    assert_eq!(
        on_screen(&workspace, cx),
        [Some(id(cx, 0)), Some(id(cx, 1))]
    );
    let selected = |i: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(work_area(i)).selected()
        })
    };
    assert_eq!(selected(0, cx), Some(true));
    assert_eq!(selected(1, cx), Some(false));
    // A session's row shows it alone, even in an area; the area's row shows the area.
    press(open_row(2), cx);
    assert_eq!(on_screen(&workspace, cx), [Some(id(cx, 2))]);
    assert_eq!(workspace.read_with(cx, |w, _| w.shown_area), None);
    assert_eq!(selected(0, cx), Some(false));
    press(open_row(0), cx);
    assert_eq!(on_screen(&workspace, cx), [Some(id(cx, 0))]);
    press(work_area(0), cx);
    assert_eq!(
        on_screen(&workspace, cx),
        [Some(id(cx, 0)), Some(id(cx, 1))]
    );
    assert_eq!(selected(0, cx), Some(true));
}

#[gpui_kit::test]
fn a_hidden_work_area_says_who_needs_you(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let s0 = start_now(&workspace, cx);
    let s1 = start_now(&workspace, cx);
    let (a, b) = (area("A", &[&s0], cx), area("B", &[&s1], cx));
    set_areas(&workspace, vec![a, b], cx);
    press(work_area(0), cx);
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    press(work_area(1), cx);
    wait_until(cx, "needs you", |cx| {
        s0.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    assert_eq!(
        label(("work-area-needs", 0usize), cx).as_deref(),
        Some("1 needs you")
    );
    assert_eq!(label(("work-area-needs", 1usize), cx), None);
    press(work_area(0), cx);
    assert_eq!(label(("work-area-needs", 0usize), cx), None);
}

#[gpui_kit::test]
fn a_work_area_folds_and_deletes(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    let s = workspace.read_with(cx, |w, _| w.sessions.clone());
    let (a, b) = (area("A", &[&s[0]], cx), area("B", &[&s[1]], cx));
    set_areas(&workspace, vec![a, b.clone()], cx);
    press(("work-area-toggle", 0usize), cx);
    assert!(areas(&workspace, cx)[0].collapsed);
    assert_eq!(label(open_row(0), cx), None);
    press(("work-area-toggle", 0usize), cx);
    assert!(label(open_row(0), cx).is_some());
    press(work_area(1), cx);
    menu_item(work_area(0), "Delete work area", cx);
    assert_eq!(areas(&workspace, cx), [b]);
    assert_eq!(workspace.read_with(cx, |w, _| w.shown_area), Some(0));
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 3);
    assert!(label(open_row(0), cx).is_some());
    assert_eq!(
        on_screen(&workspace, cx),
        [Some(s[1].read_with(cx, |s, _| s.id.clone()))]
    );
}

/// The user's name for a session shows on its Open row, its pane's header and its Agents
/// card; Esc keeps the old one, an empty one gives the agent's title back, and a title the
/// agent sends does not replace it.
#[gpui_kit::test]
fn rename_session(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(1, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    let name = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.model.name.clone());
    assert_eq!(label(open_row(0), cx).as_deref(), Some("Session 0"));

    menu_item(open_row(0), "Rename…", cx);
    type_name("Mine", "enter", cx);
    assert_eq!(name(cx).as_deref(), Some("Mine"));
    assert_eq!(label(open_row(0), cx).as_deref(), Some("Mine"));
    let header = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("session-title").label().map(str::to_string)
    });
    assert_eq!(header.as_deref(), Some("Mine"));
    press("place-room", cx);
    let card = label(("agent-card", 0usize), cx).unwrap();
    assert!(card.starts_with("Mine"), "{card:?}");
    press("place-room", cx);

    // The agent's title is kept, under the user's name.
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());
    let (agent, id) = session.read_with(cx, |s, _| (s.agent.clone(), s.id.clone()));
    registry.update(cx, |_, cx| {
        cx.emit(RegistryEvent::Session {
            agent,
            session: id,
            event: SessionEvent::Title("From the agent".into()),
        })
    });
    cx.run_until_parked();
    let title = session.read_with(cx, |s, _| s.model.title.clone());
    assert_eq!(title.as_deref(), Some("From the agent"));
    assert_eq!(label(open_row(0), cx).as_deref(), Some("Mine"));

    // A double click renames too; Esc leaves the name as it was.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click(open_row(0), cx);
    });
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
    type_name("Other", "escape", cx);
    assert!(workspace.read_with(cx, |w, _| w.renaming.is_none()));
    assert_eq!(name(cx).as_deref(), Some("Mine"));

    menu_item(open_row(0), "Rename…", cx);
    type_name("", "enter", cx);
    assert_eq!(name(cx), None);
    assert_eq!(label(open_row(0), cx).as_deref(), Some("From the agent"));
}

/// New group, rename, collapse and delete; deleting a group keeps its sessions open.
#[gpui_kit::test]
fn groups_are_created_renamed_collapsed_and_deleted(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(2, cx);
    let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
        w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
    });

    add("New group", &workspace, cx);
    assert_eq!(groups(&workspace, cx), [named("New group", &[])]);
    assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
    type_name("Review", "enter", cx);
    assert_eq!(groups(&workspace, cx), [named("Review", &[])]);
    assert_eq!(label(group(0), cx).as_deref(), Some("Review, 0"));

    // Renamed from its menu and by a double click; an empty name keeps the old one.
    menu_item(group(0), "Rename group", cx);
    type_name("Later", "enter", cx);
    assert_eq!(groups(&workspace, cx), [named("Later", &[])]);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click(group(0), cx);
    });
    cx.run_until_parked();
    type_name("", "enter", cx);
    menu_item(group(0), "Rename group", cx);
    type_name("Gone", "escape", cx);
    assert_eq!(groups(&workspace, cx), [named("Later", &[])]);

    // A row keeps its index in a group; collapsed, the group hides it.
    drag(open_row(1), group(0), cx);
    assert_eq!(groups(&workspace, cx), [named("Later", &[&ids[1]])]);
    assert_eq!(label(group(0), cx).as_deref(), Some("Later, 1"));
    assert!(label(open_row(1), cx).is_some());
    press(("group-toggle", 0usize), cx);
    assert!(groups(&workspace, cx)[0].collapsed);
    assert!(label(open_row(1), cx).is_none());
    assert!(label(open_row(0), cx).is_some(), "ungrouped rows stay");
    press(("group-toggle", 0usize), cx);
    assert!(label(open_row(1), cx).is_some());

    menu_item(group(0), "Delete group", cx);
    assert_eq!(groups(&workspace, cx), []);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 2);
    assert!(label(open_row(1), cx).is_some());
}

/// A row dropped on a group's header joins that group only; dropped on the ungrouped rows,
/// it leaves. Ending a session takes it out of its group, which stays.
#[gpui_kit::test]
fn rows_drag_into_and_out_of_groups(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(2, cx);
    let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
        w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
    });
    for name in ["A", "B"] {
        add("New group", &workspace, cx);
        type_name(name, "enter", cx);
    }

    drag(open_row(0), group(0), cx);
    assert_eq!(
        groups(&workspace, cx),
        [named("A", &[&ids[0]]), named("B", &[])]
    );
    drag(open_row(0), group(1), cx);
    assert_eq!(
        groups(&workspace, cx),
        [named("A", &[]), named("B", &[&ids[0]])]
    );
    drag(open_row(1), group(1), cx);
    drag(open_row(0), "open-ungrouped", cx);
    assert_eq!(
        groups(&workspace, cx),
        [named("A", &[]), named("B", &[&ids[1]])]
    );

    reveal_card(1usize, cx);
    press(("open-close", 1usize), cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);
    assert_eq!(groups(&workspace, cx), [named("A", &[]), named("B", &[])]);
}

/// An open row dropped on another takes its place (after it from above, before it from
/// below) and joins its group; the Agents cards follow the order.
#[gpui_kit::test]
fn rows_reorder_by_dragging(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
        w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
    });
    let order = |cx: &mut VisualTestContext| -> Vec<String> {
        (0..3).map(|ix| label(open_row(ix), cx).unwrap()).collect()
    };

    drag(open_row(0), open_row(2), cx);
    assert_eq!(order(cx), ["Session 1", "Session 2", "Session 0"]);
    press("place-room", cx);
    let card = label(("agent-card", 0usize), cx).unwrap();
    assert!(card.starts_with("Session 1"), "{card:?}");
    press("place-room", cx);

    drag(open_row(2), open_row(0), cx);
    assert_eq!(order(cx), ["Session 0", "Session 1", "Session 2"]);

    add("New group", &workspace, cx);
    type_name("A", "enter", cx);
    menu_item(open_row(2), "Move to A", cx);
    drag(open_row(0), open_row(2), cx);
    assert_eq!(order(cx), ["Session 1", "Session 2", "Session 0"]);
    assert_eq!(groups(&workspace, cx), [named("A", &[&ids[2], &ids[0]])]);
}

/// A session's name and the groups are kept in `state.json` and come back on a relaunch.
#[gpui_kit::test]
fn names_and_groups_survive_a_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }
    start_now(&workspace, cx);

    menu_item(open_row(0), "Rename…", cx);
    type_name("Mine", "enter", cx);
    add("New group", &workspace, cx);
    type_name("Review", "enter", cx);
    drag(open_row(0), group(0), cx);
    press(("group-toggle", 0usize), cx);

    let review = SessionGroup {
        collapsed: true,
        ..named("Review", &["fake-1"])
    };
    let state = AppState::load(&path);
    assert_eq!(state.open_sessions[0].name.as_deref(), Some("Mine"));
    assert_eq!(state.groups, std::slice::from_ref(&review));

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    assert_eq!(groups(&workspace, cx), std::slice::from_ref(&review));
    let name = workspace.read_with(cx, |w, cx| w.sessions[0].read(cx).model.name.clone());
    assert_eq!(name.as_deref(), Some("Mine"));
    assert_eq!(label(group(0), cx).as_deref(), Some("Review, 1"));
    let state = AppState::load(&path);
    assert_eq!(state.open_sessions[0].name.as_deref(), Some("Mine"));
    assert_eq!(state.groups, std::slice::from_ref(&review));
}

/// A collapsed group counts its sessions that wait for the user; expanded, its rows say it.
#[gpui_kit::test]
fn collapsed_group_says_who_needs_you(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_now(&workspace, cx);
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "needs you", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    let detail = label(("open-detail", 0usize), cx).unwrap();
    assert_eq!(detail, "Wants to edit notes.md");
    menu_item(open_row(0), "New group with this session", cx);
    type_name("Mine", "enter", cx);
    assert_eq!(label(("group-needs", 0usize), cx), None);
    press(("group-toggle", 0usize), cx);
    assert_eq!(
        label(("group-needs", 0usize), cx).as_deref(),
        Some("1 needs you")
    );
    press(("group-toggle", 0usize), cx);
    assert_eq!(label(("group-needs", 0usize), cx), None);
}

#[gpui_kit::test]
fn new_groups_take_the_next_colour(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    for name in ["A", "B", "C"] {
        add("New group", &workspace, cx);
        type_name(name, "enter", cx);
    }
    assert_eq!(colors(&workspace, cx), [0, 1, 2]);
}

/// Groups saved before swatches all load as colour 0: the first launch spreads them over the
/// cycle.
#[gpui_kit::test]
fn groups_saved_without_colours_take_the_cycle(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        groups: vec![named("A", &[]), named("B", &[]), named("C", &[])],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, Settings::default(), Some(path));
    launch(&workspace, cx);
    assert_eq!(colors(&workspace, cx), [0, 1, 2]);
}
