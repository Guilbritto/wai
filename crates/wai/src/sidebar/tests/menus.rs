//! Tests of the menus: a session's, a subagent's and Snooze.

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{ElementId, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::{
    add, center_of, groups, label, link_pr, named, open_row, park, press, row_words, section_of,
    snoozed, type_name, with_idle, with_sessions,
};
#[cfg(unix)]
use super::{drawer_of, sub_row, tab_to_row, with_subagents};
use crate::chat::TurnState;
use crate::lifecycle::{Lifecycle, Preset};
use crate::workspace::Workspace;
#[cfg(unix)]
use crate::workspace::tests::start_now;
use crate::workspace::tests::{menu_item, menu_rows, wait_until};

/// A row's menu moves its session into a group, into a new group, and out; rows and group
/// headers carry no inline rename, fork or delete buttons.
#[gpui_kit::test]
fn row_menu_groups_sessions(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(2, cx);
    let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
        w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
    });
    add("New group", &workspace, cx);
    type_name("A", "enter", cx);

    menu_item(open_row(0), "Move to A", cx);
    assert_eq!(groups(&workspace, cx), [named("A", &[&ids[0]])]);
    menu_item(open_row(1), "New group with this session", cx);
    assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
    type_name("B", "enter", cx);
    assert_eq!(
        groups(&workspace, cx),
        [named("A", &[&ids[0]]), named("B", &[&ids[1]])]
    );
    menu_item(open_row(0), "Move to B", cx);
    assert_eq!(
        groups(&workspace, cx),
        [named("A", &[]), named("B", &[&ids[1], &ids[0]])]
    );
    menu_item(open_row(0), "Remove from group", cx);
    assert_eq!(
        groups(&workspace, cx),
        [named("A", &[]), named("B", &[&ids[1]])]
    );

    press("place-history", cx);
    assert!(label(("history", 0usize), cx).is_some());
    assert!(
        label(("history-fork", 0usize), cx).is_none(),
        "Fork is inline"
    );
    press("place-history", cx);
    for id in [
        ElementId::from(("open-rename", 0usize)),
        ("open-fork", 0usize).into(),
        ("group-rename", 0usize).into(),
        ("group-delete", 0usize).into(),
    ] {
        assert!(label(id.clone(), cx).is_none(), "{id:?} is inline");
    }
}

fn row_outlined(ix: usize, cx: &mut VisualTestContext) -> bool {
    label(("open-outline", ix), cx).is_some()
}

#[gpui_kit::test]
fn inbox_row_under_an_open_menu_has_an_outline(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(2, cx);
    assert!(!row_outlined(0, cx));
    open_menu(open_row(0), cx);
    assert!(row_outlined(0, cx));
    assert!(!row_outlined(1, cx), "only the row the menu belongs to");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!row_outlined(0, cx));
}

/// Its turn starting moves the row to Working; the menu open on it stays.
#[gpui_kit::test]
fn a_rows_menu_outlives_its_change_of_section(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    assert_eq!(section_of(0, cx), "sec-active");
    open_menu(open_row(0), cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    session.update(cx, |s, cx| {
        s.model.state = TurnState::Working;
        cx.notify();
    });
    workspace.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(section_of(0, cx), "sec-working");
    let items = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(gpui_kit::Role::MenuItem).len()
    });
    assert!(items > 0, "the menu closed");
    assert!(row_outlined(0, cx));
}

fn open_menu(target: impl Into<ElementId>, cx: &mut VisualTestContext) {
    let at = center_of(target, cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
}

pub(super) fn menu_names(cx: &mut VisualTestContext) -> Vec<String> {
    menu_rows(cx).into_iter().map(|(n, _)| n).collect()
}

/// Clicks the open menu's `name` item, as a person would.
fn click_entry(name: &str, cx: &mut VisualTestContext) {
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        let mut items: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
        items.retain(|i| i.label().is_some_and(|l| l.starts_with(name)));
        items
            .first()
            .unwrap_or_else(|| panic!("{name}"))
            .bounds()
            .center()
    });
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn lifecycle_at(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) -> Lifecycle {
    workspace.read_with(cx, |w, cx| w.sessions[ix].read(cx).model.lifecycle)
}

fn focus_session(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) {
    let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(session, false, window, cx)));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn inbox_row_menu_lists_lifecycle_items_first(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(1, cx);
    open_menu(open_row(0), cx);
    let names = menu_names(cx);
    assert_eq!(
        names[..6],
        [
            "Snooze",
            "Mark as done",
            "Archive",
            "",
            "Open to the side",
            "Rename…"
        ],
        "{names:?}"
    );
    assert!(
        names[6..]
            .iter()
            .any(|n| n == "New group with this session"),
        "{names:?}"
    );
    let shortcut = cx.update(|window, _| window.bindings_for_action(&crate::app::ToggleDone));
    assert!(!shortcut.is_empty(), "the menu's action has its shortcut");
    assert!(
        !names.iter().any(|n| n.starts_with("Wake now")),
        "{names:?}"
    );
}

#[gpui_kit::test]
fn inbox_mark_as_done_from_the_menu(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    menu_item(open_row(0), "Mark as done", cx);
    assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Done);
    assert_eq!(section_of(0, cx), "sec-done");
    assert_eq!(row_words(0, cx), "Marked as done");
}

#[gpui_kit::test]
fn inbox_done_is_disabled_while_working_or_waiting(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    focus_session(&workspace, 0, cx);
    for state in [TurnState::Working, TurnState::NeedsYou] {
        park(&workspace, 0, Lifecycle::Active, state.clone(), cx);
        open_menu(open_row(0), cx);
        click_entry("Mark as done", cx);
        assert_eq!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Active,
            "menu {state:?}"
        );
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Active,
            "{state:?}"
        );
    }
}

#[gpui_kit::test]
fn inbox_done_row_offers_mark_as_active(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    open_menu(open_row(0), cx);
    let names = menu_names(cx);
    assert!(
        names.iter().any(|n| n.starts_with("Mark as active")),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n.starts_with("Mark as done")),
        "{names:?}"
    );
    cx.simulate_keystrokes("escape");
    menu_item(open_row(0), "Mark as active", cx);
    assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    focus_session(&workspace, 0, cx);
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
}

#[gpui_kit::test]
fn inbox_snooze_is_disabled_while_waiting(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    assert!(
        menu_names(cx).iter().any(|n| n == "Custom…"),
        "the submenu opens"
    );
    cx.simulate_keystrokes("escape");
    park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    assert!(
        !menu_names(cx).iter().any(|n| n == "Custom…"),
        "it opens nothing"
    );
}

#[gpui_kit::test]
fn inbox_snoozed_row_menu_offers_wake_now(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(
        &workspace,
        0,
        snoozed(crate::lifecycle::unix_now() + 3600),
        TurnState::Idle,
        cx,
    );
    open_menu(open_row(0), cx);
    let names = menu_names(cx);
    assert_eq!(names[1], "Wake now", "{names:?}");
    cx.simulate_keystrokes("escape");
    menu_item(open_row(0), "Wake now", cx);
    assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
}

#[gpui_kit::test]
fn inbox_archive_ends_the_session(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    let id = workspace.read_with(cx, |w, cx| w.sessions[0].read(cx).id.clone());
    let listed = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.history_rows().iter().any(|r| r.id == id))
    };
    // A listing from before the session was archived does not hold it yet.
    workspace.update(cx, |w, _| w.history.retain(|(_, r)| r.id != id));
    assert!(!listed(&workspace, cx), "History lacks it before");
    menu_item(open_row(0), "Archive", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 0);
    workspace.update(cx, |w, cx| w.refresh_history(cx));
    wait_until(cx, "the history", |cx| listed(&workspace, cx));
    press("place-history", cx);
    assert!(
        label(("history", 0usize), cx).is_some(),
        "it lists in History"
    );
}

#[gpui_kit::test]
fn inbox_snooze_submenu_lists_the_presets(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(1, cx);
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    let names: Vec<String> = cx.update(|window, cx| {
        window.render_frame(cx);
        let items: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
        let left = |name: &str| {
            let found = items.iter().find(|i| i.label() == Some(name));
            found.unwrap().bounds().origin.x
        };
        let x = left("For 1 hour");
        (items.iter())
            .filter(|i| i.bounds().origin.x == x)
            .map(|i| i.label().unwrap_or_default().to_string())
            .collect()
    });
    assert_eq!(
        names,
        [
            "For 1 hour",
            "Until this evening 18:00",
            "Until tomorrow 9:00",
            "Until Monday 9:00",
            "Until checks finish",
            "Custom…"
        ]
    );
}

#[gpui_kit::test]
fn inbox_picking_for_one_hour_snoozes_sixty_minutes(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    let before = crate::lifecycle::unix_now();
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    click_entry("For 1 hour", cx);
    let after = crate::lifecycle::unix_now();
    let Lifecycle::Snoozed { until, .. } = lifecycle_at(&workspace, 0, cx) else {
        panic!("not snoozed");
    };
    assert!((before + 3600..=after + 3600).contains(&until), "{until}");
}

/// The tooltip of the Snooze submenu's "Until checks finish", with the submenu closed again.
fn until_checks_tip(cx: &mut VisualTestContext) -> Option<String> {
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    let tip = cx.update(|window, cx| {
        window.render_frame(cx);
        let items = window.find_all_by_role(gpui_kit::Role::MenuItem);
        (items.iter())
            .filter(|i| i.label() == Some("Until checks finish"))
            .find_map(|i| i.description().map(|d| d.to_string()))
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    tip
}

fn running_check() -> Vec<wai_settings::Check> {
    vec![wai_settings::Check {
        name: "ci".into(),
        status: wai_settings::CheckStatus::Running,
        started: None,
        finished: None,
        link: String::new(),
    }]
}

#[gpui_kit::test]
fn cpr_snooze_menu_has_until_checks_finish(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    link_pr(&workspace, 0, 42, |p| p.checks = running_check(), cx);
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    let names = menu_names(cx);
    let at = |name: &str| names.iter().position(|n| n.starts_with(name)).unwrap();
    assert!(at("Until Monday") < at("Until checks finish"), "{names:?}");
    assert!(at("Until checks finish") < at("Custom…"), "{names:?}");
}

#[gpui_kit::test]
fn cpr_until_checks_needs_a_pr(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    assert_eq!(
        until_checks_tip(cx).as_deref(),
        Some("Needs a pull request")
    );
    pick_snooze("Until checks finish", cx);
    assert_eq!(
        lifecycle_at(&workspace, 0, cx),
        Lifecycle::Active,
        "disabled"
    );
}

#[gpui_kit::test]
fn cpr_until_checks_needs_a_running_check(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    link_pr(&workspace, 0, 42, |_| {}, cx);
    assert_eq!(until_checks_tip(cx).as_deref(), Some("No checks running"));
    pick_snooze("Until checks finish", cx);
    assert_eq!(
        lifecycle_at(&workspace, 0, cx),
        Lifecycle::Active,
        "disabled"
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    link_pr(&workspace, 0, 42, |p| p.checks = running_check(), cx);
    assert_eq!(until_checks_tip(cx), None, "a running check enables it");
}

#[gpui_kit::test]
fn cpr_until_checks_snoozes_with_its_subtitle(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    link_pr(&workspace, 0, 42, |p| p.checks = running_check(), cx);
    pick_snooze("Until checks finish", cx);
    assert!(matches!(
        lifecycle_at(&workspace, 0, cx),
        Lifecycle::Snoozed { .. }
    ));
    assert_eq!(row_words(0, cx), "Until checks finish on #42");
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    assert!(session.read_with(cx, |s, _| s.pr.as_ref().unwrap().until_checks));
    assert!(label("sec-snoozed", cx).is_some(), "listed in Snoozed");
}

/// Opens the row menu's Snooze submenu and picks `name`.
fn pick_snooze(name: &str, cx: &mut VisualTestContext) {
    open_menu(open_row(0), cx);
    click_entry("Snooze", cx);
    click_entry(name, cx);
}

#[gpui_kit::test]
fn inbox_each_snooze_preset_sets_its_own_moment(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    let now = super::pin_clock(10, 0);
    for (name, preset) in [
        ("For 1 hour", Preset::Hour),
        ("Until this evening", Preset::Evening),
        ("Until tomorrow", Preset::Tomorrow),
        ("Until Monday", Preset::Monday),
    ] {
        park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
        pick_snooze(name, cx);
        let Lifecycle::Snoozed { until, .. } = lifecycle_at(&workspace, 0, cx) else {
            panic!("{name}: not snoozed");
        };
        let want = crate::lifecycle::preset_until(preset, now).unwrap();
        assert_eq!(until, want.timestamp(), "{name}");
    }
}

#[gpui_kit::test]
fn inbox_evening_item_is_disabled_from_six_pm(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    super::pin_clock(18, 0);
    pick_snooze("Until this evening", cx);
    assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
    // The menu is still there and the other presets still work.
    click_entry("Until tomorrow", cx);
    assert!(matches!(
        lifecycle_at(&workspace, 0, cx),
        Lifecycle::Snoozed { .. }
    ));
    park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
    super::pin_clock(17, 59);
    pick_snooze("Until this evening", cx);
    assert!(matches!(
        lifecycle_at(&workspace, 0, cx),
        Lifecycle::Snoozed { .. }
    ));
}

#[test]
fn inbox_evening_is_disabled_from_six_pm() {
    use chrono::TimeZone as _;
    let at = |h, m| {
        chrono::Local
            .with_ymd_and_hms(2026, 12, 16, h, m, 0)
            .unwrap()
    };
    let evening = |now| crate::sidebar::menus::snooze_presets(now)[1];
    assert_eq!(
        evening(at(18, 0)),
        (Preset::Evening, "Until this evening", Some("18:00"), false)
    );
    assert!(evening(at(17, 59)).3);
    assert!(
        crate::sidebar::menus::snooze_presets(at(18, 0))[2..]
            .iter()
            .all(|p| p.3)
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_context_menu_has_open_and_session(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    let _other = start_now(&workspace, cx);
    open_menu(sub_row(0), cx);
    assert_eq!(
        menu_names(cx),
        ["Open", "Session"],
        "no Mark Unread, Copy ID or Fork"
    );
    click_entry("Session", cx);
    let names = menu_names(cx);
    for name in ["Snooze", "Archive", "Rename…"] {
        assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
    }
    click_entry("Open", cx);
    assert_eq!(drawer_of(&session, cx).as_deref(), Some("a"));
}

/// SR-26: Shift+F10 on a focused row opens the menu a right-click does.
#[cfg(unix)]
#[gpui_kit::test]
fn r15_shift_f10_opens_the_row_menu(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    let _other = start_now(&workspace, cx);
    tab_to_row(&workspace, 0, cx);
    assert!(menu_names(cx).is_empty(), "closed until asked");
    cx.update(|window, cx| window.press("shift-f10", cx));
    cx.run_until_parked();
    assert_eq!(menu_names(cx), ["Open", "Session"]);
    click_entry("Open", cx);
    assert_eq!(drawer_of(&session, cx).as_deref(), Some("a"));
    assert!(menu_names(cx).is_empty(), "the menu closed");
}
