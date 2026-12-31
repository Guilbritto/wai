//! Tests of the right bar and its tools.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext, px, size};
use wai_settings::AppState;

use super::{TOOL_BAR, Tool, initials};
use crate::sidebar::tests::{center_of, drag, label};
use crate::workspace::Pane;
use crate::workspace::tests::{
    click, fake_settings, launch, menu_item, open, open_at, question, start_now, wait_until,
};

/// wai's own icons, from the top.
const ICONS: [&str; 5] = [
    "topbar-agents",
    "tab-files",
    "topbar-review",
    "topbar-terminal",
    "topbar-browser",
];

fn icons() -> &'static [&'static str] {
    match crate::browser::BUILT {
        true => &ICONS,
        false => &ICONS[..4],
    }
}

/// The icons drawn, from the top.
fn drawn_icons(cx: &mut VisualTestContext) -> Vec<&'static str> {
    let mut at: Vec<_> = cx.update(|window, cx| {
        window.render_frame(cx);
        let found = |id: &&'static str| Some((window.try_find(*id)?.bounds(), *id));
        icons().iter().filter_map(found).collect()
    });
    at.sort_by(|(a, _), (b, _)| a.top().partial_cmp(&b.top()).unwrap());
    at.into_iter().map(|(_, id)| id).collect()
}

#[gpui_kit::test]
fn initials_by_characters(_cx: &mut TestAppContext) {
    let words = ["My cards", "Routines", "Rotinas", "日本語", "", "a b c"];
    let got = words.map(initials);
    assert_eq!(got, ["MC", "RO", "RO", "日本", "?", "AB"]);
}

/// Right of the sheet, 54 px wide, an icon per tool from the top: 38 px, 4 px apart, 6 px under
/// the top bar. It is the project's: no other place and no page has it.
#[gpui_kit::test]
fn the_bar_holds_the_projects_tools(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    assert_eq!(drawn_icons(cx), icons());
    let bar = cx.debug_bounds("tools").expect("the bar");
    assert_eq!((bar.size.width, bar.right()), (px(TOOL_BAR), px(1512.)));
    for (ix, id) in icons().iter().enumerate() {
        let icon = cx.update(|window, _| window.find(*id).bounds());
        assert_eq!(icon.size, size(px(38.), px(38.)), "{id}");
        assert_eq!(icon.center().x, bar.center().x, "{id}");
        assert_eq!(icon.top(), bar.top() + px(6. + 42. * ix as f32), "{id}");
    }
    for place in ["place-home", "place-room", "place-history"] {
        click(place, cx);
        assert_eq!(drawn_icons(cx), [""; 0], "{place}");
        click(place, cx);
    }
    cx.simulate_keystrokes("secondary-,");
    assert_eq!(drawn_icons(cx), [""; 0]);
}

/// Each icon says what a click does, with its keys.
#[gpui_kit::test]
fn icons_say_what_a_click_does(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fake_settings(""));
    let words = [
        "Show summary (⌘⌥B)",
        "Show files (⌘⇧E)",
        "Show review (⌘⌥R)",
        "Show terminal (⌃`)",
        "Show browser (⌘⇧B)",
    ];
    for (id, words) in icons().iter().zip(words) {
        assert_eq!(label(*id, cx).as_deref(), Some(words));
    }
}

/// Hiding Files in the bar's menu removes its icon, and a relaunch keeps it hidden; More brings
/// it back.
#[gpui_kit::test]
fn icons_hide_and_survive_a_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    cx.executor().allow_parking();
    let (_workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    assert!(drawn_icons(cx).contains(&"tab-files"));
    menu_item("tools", "Files", cx);
    assert!(!drawn_icons(cx).contains(&"tab-files"));
    assert!(AppState::load(&path).hidden.contains("wai.files"));

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }
    assert!(!drawn_icons(cx).contains(&"tab-files"));
    click("rail-more", cx);
    let files = cx.update(|window, cx| {
        window.render_frame(cx);
        use gpui_kit::test::TestQueryExt as _;
        window.find_all_by_label("Files")[0].bounds().center()
    });
    cx.simulate_click(files, Default::default());
    cx.run_until_parked();
    assert_eq!(drawn_icons(cx), icons());
}

/// Dragging an icon onto another puts it there, and a relaunch keeps the order.
#[gpui_kit::test]
fn icons_reorder_by_drag_and_survive_a_relaunch(
    cx: &mut TestAppContext,
    relaunch: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let moved = |cx: &mut VisualTestContext| {
        assert_eq!(
            drawn_icons(cx)[..3],
            ["topbar-review", "topbar-agents", "tab-files"]
        );
        assert!(center_of("topbar-review", cx).y < center_of("topbar-agents", cx).y);
    };
    cx.executor().allow_parking();
    let (_workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    drag("topbar-review", "topbar-agents", cx);
    moved(cx);

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }
    moved(cx);
}

/// Dragging down puts the icon in the target's place.
#[gpui_kit::test]
fn icons_reorder_downward(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fake_settings(""));
    drag("topbar-agents", "topbar-review", cx);
    assert_eq!(
        drawn_icons(cx)[..3],
        ["tab-files", "topbar-review", "topbar-agents"]
    );
}

/// Opening a panel over the sheet never changes the chat's width, sits 8 px inside the sheet's
/// right, top and bottom edges, widens to 720 (capped to width less 76), and closes on Esc.
#[gpui_kit::test]
fn panel_floats_without_changing_chat_width(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let pane_before = cx.debug_bounds("pane-0").expect("pane-0");
    click("topbar-agents", cx);
    // Let the 200 ms slide finish.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let pane_after = cx.debug_bounds("pane-0").expect("pane-0");
    assert_eq!(pane_after, pane_before);

    let panel = cx.debug_bounds("tool-panel").expect("panel");
    assert_eq!(panel.size.width, px(400.));
    assert_eq!(panel.right(), pane_before.right() - px(8.));
    assert_eq!(panel.top(), pane_before.top() + px(8.));
    assert_eq!(panel.bottom(), pane_before.bottom() - px(8.));

    click("tool-widen", cx);
    assert_eq!(cx.debug_bounds("tool-panel").unwrap().size.width, px(720.));
    // At 760 px wide, the widened panel leaves 76 px clear.
    cx.simulate_resize(size(px(760.), px(640.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        cx.debug_bounds("tool-panel").unwrap().size.width,
        px(760. - 76.)
    );

    // Focus the panel and press Esc: closes the panel.
    let handle = workspace.read_with(cx, |w, _| w.tools.focus[0].clone());
    cx.update(|window, cx| window.focus(&handle, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("tool-panel").is_none());
}

/// What is open over the sheet follows its session; in a split, unchosen tools open beside.
#[gpui_kit::test]
fn panel_follows_its_session_and_splits_open_beside(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let first = crate::workspace::tests::start_now(&workspace, cx);
    let second = crate::workspace::tests::start_now(&workspace, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(first.clone(), false, window, cx)));
    click("topbar-agents", cx);
    assert!(cx.debug_bounds("tool-panel").is_some());

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(second.clone(), false, window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("tool-panel").is_none());

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(first.clone(), false, window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("tool-panel").is_some());

    click("topbar-agents", cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(second, true, window, cx)));
    click("topbar-agents", cx);
    assert!(cx.debug_bounds("tool-column").is_some());
    assert!(cx.debug_bounds("tool-panel").is_none());
}

/// Review reuses its one view across Over and Beside, and Files shares its panel with Search.
#[gpui_kit::test]
fn review_reuses_its_view_and_files_shares_search(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    crate::workspace::tests::start_now(&workspace, cx);
    click("topbar-review", cx);
    assert!(cx.debug_bounds("tool-panel").is_some());
    let over = workspace
        .read_with(cx, |w, _| w.review().cloned())
        .expect("review over");
    click("tool-place", cx);
    let beside = workspace
        .read_with(cx, |w, _| w.review().cloned())
        .expect("review beside");
    assert_eq!(over.entity_id(), beside.entity_id());
    click("tool-place", cx);
    let back = workspace
        .read_with(cx, |w, _| w.review().cloned())
        .expect("review back over");
    assert_eq!(over.entity_id(), back.entity_id());

    cx.simulate_keystrokes("secondary-shift-f");
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("search-collapse").is_some());
    });
    click("tab-files-side", cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("files-collapse").is_some());
    });
}

/// Terminal opens over the sheet by default, moves to the bottom strip and back without
/// restarting its shell, keeps Esc inside a live shell, and opens beside in a split.
#[cfg(unix)]
#[gpui_kit::test]
fn terminal_moves_forms_without_restarting_its_shell(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    cx.simulate_keystrokes("ctrl-`");
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert!(cx.debug_bounds("terminal").is_none());
    let shell = workspace
        .read_with(cx, |w, _| w.terminal().cloned())
        .expect("shell");

    // Esc in a live terminal reaches the shell and leaves the panel open.
    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("tool-panel").is_some());

    // Moving Over -> Beside -> Over keeps the exact same shell entity.
    click("tool-place", cx);
    assert!(cx.debug_bounds("tool-panel").is_none());
    assert!(cx.debug_bounds("terminal").is_some());
    assert_eq!(
        workspace.read_with(cx, |w, _| w.terminal().cloned()),
        Some(shell.clone())
    );

    click("tool-place", cx);
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert!(cx.debug_bounds("terminal").is_none());
    assert_eq!(
        workspace.read_with(cx, |w, _| w.terminal().cloned()),
        Some(shell)
    );
}

/// Browser opens beside by default; moved over the sheet it reuses the same page at >= 768 px,
/// falls back to Beside below 844 px, and an agent opening a page while Over is chosen never
/// covers the chat (it lights the dot instead).
#[gpui_kit::test]
fn browser_defaults_beside_and_reuses_its_page_over(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(2000.), px(982.)));
    let session = crate::workspace::tests::start_now(&workspace, cx);

    click("topbar-browser", cx);
    assert!(cx.debug_bounds("browser-pane-1").is_some());
    assert!(cx.debug_bounds("tool-panel").is_none());
    let beside = workspace
        .read_with(cx, |w, _| w.browsers.get(&session.entity_id()).cloned())
        .expect("browser beside");

    // Moving Beside -> Over keeps the same BrowserPane entity and gives it >= BROWSER_MIN.
    click("tool-place", cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("browser-pane-1").is_none());
    let panel = cx.debug_bounds("tool-panel").expect("browser panel");
    assert!(panel.size.width >= px(crate::workspace::BROWSER_MIN));
    let over = workspace
        .read_with(cx, |w, _| w.browsers.get(&session.entity_id()).cloned())
        .expect("browser over");
    assert_eq!(beside.entity_id(), over.entity_id());

    // Closing Over leaves `browser_hidden` set and lets `reveal_browser(..., false)` light the dot
    // without covering the chat.
    click("tool-close", cx);
    assert!(cx.debug_bounds("tool-panel").is_none());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.reveal_browser(&session, false, window, cx);
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("tool-panel").is_none());
    assert!(workspace.read_with(cx, |w, _| w.tools.waiting_pages.len() == 1));
    assert!(cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find("browser-dot").is_some()
    }));

    // Opening it clears the dot.
    click("topbar-browser", cx);
    assert!(workspace.read_with(cx, |w, _| w.tools.waiting_pages.is_empty()));

    // Below 844 px it falls back to Beside (a shared tab).
    cx.simulate_resize(size(px(760.), px(640.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("tool-panel").is_none());
    assert!(cx.debug_bounds("stacked-pane-0").is_some());
}

/// Hovering a tool icon peeks it after 200 ms (70 ms beside an open peek, gone 260 ms after
/// leaving), never creates a shell or a page, never takes the focus, and clicking it pins it.
#[gpui_kit::test]
fn peek_opens_without_side_effects_and_pins_on_click(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let move_to = |at, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.run_until_parked();
    };
    let wait = |ms: u64, cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    };
    let term = center_of("topbar-terminal", cx);
    let rev = center_of("topbar-review", cx);
    let pane_focus = cx.update(|window, cx| window.focused(cx));

    move_to(term, cx);
    wait(190, cx);
    assert!(cx.debug_bounds("tool-peek").is_none());
    wait(20, cx);
    assert!(cx.debug_bounds("tool-peek").is_some());
    assert!(workspace.read_with(cx, |w, _| w.terminals.is_empty()));
    assert_eq!(cx.update(|window, cx| window.focused(cx)), pane_focus);

    // Next icon switches in 70 ms.
    move_to(rev, cx);
    wait(60, cx);
    assert_eq!(
        workspace.read_with(cx, |w, cx| w.tools.peek.read(cx).shown().copied()),
        Some(super::Tool::Terminal)
    );
    wait(20, cx);
    assert_eq!(
        workspace.read_with(cx, |w, cx| w.tools.peek.read(cx).shown().copied()),
        Some(super::Tool::Review)
    );

    // Moving onto the card keeps it open; leaving closes it after 260 ms.
    let card = center_of("tool-peek", cx);
    move_to(card, cx);
    wait(500, cx);
    assert!(cx.debug_bounds("tool-peek").is_some());
    move_to(gpui_kit::point(px(200.), px(200.)), cx);
    wait(250, cx);
    assert!(cx.debug_bounds("tool-peek").is_some());
    wait(20, cx);
    assert!(cx.debug_bounds("tool-peek").is_none());

    // Clicking inside the peek pins the tool and closes the peek.
    move_to(term, cx);
    wait(210, cx);
    let card = center_of("tool-peek", cx);
    cx.simulate_click(card, Default::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("tool-peek").is_none());
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert_eq!(workspace.read_with(cx, |w, _| w.terminals.len()), 1);
}

/// Toasts clear a floating panel's 50 px header; Esc in a column gives focus back without
/// closing it, and closing a focused panel gives focus back to the pane.
#[gpui_kit::test]
fn toast_clears_panel_header_and_focus_returns_to_pane(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt as _;

    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let pane_focus = cx.update(|window, cx| window.focused(cx));

    click("topbar-agents", cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.push_notification(crate::campo::toast::fail("Heads up", cx), cx);
        window.render_frame(cx);
    });
    // Let the toast's slide-in finish.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let panel = cx.debug_bounds("tool-panel").expect("panel");
    let toast = cx.update(|window, _| window.find("toast-words").bounds());
    assert!(
        toast.top() >= panel.top() + px(super::HEADER),
        "toast {toast:?} covers header of {panel:?}"
    );

    // Focus inside the panel and close it: focus returns to the pane.
    let over_focus = workspace.read_with(cx, |w, _| w.tools.focus[0].clone());
    cx.update(|window, cx| window.focus(&over_focus, cx));
    click("tool-close", cx);
    assert!(cx.debug_bounds("tool-panel").is_none());
    assert_eq!(cx.update(|window, cx| window.focused(cx)), pane_focus);

    // Column beside: Esc returns focus without closing the column.
    click("topbar-agents", cx);
    click("tool-place", cx);
    let col_focus = workspace.read_with(cx, |w, _| w.tools.focus[1].clone());
    cx.update(|window, cx| window.focus(&col_focus, cx));
    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("tool-column").is_some());
    assert_eq!(cx.update(|window, cx| window.focused(cx)), pane_focus);
}

/// Lets the panel's slide end.
fn settled(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn hover(at: gpui_kit::Point<gpui_kit::Pixels>, ms: u64, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(ms));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

/// The panes split under the terminal's panel, by no act of the user: it goes to its strip, and
/// what the user is writing keeps the caret.
#[cfg(unix)]
#[gpui_kit::test]
fn a_split_under_the_panel_leaves_the_caret(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let session = start_now(&workspace, cx);
    cx.simulate_keystrokes("ctrl-`");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(0, window, cx)));
    cx.simulate_input("a");
    workspace.update(cx, |w, cx| {
        w.panes.push(Pane::Empty(None));
        cx.notify();
    });
    settled(cx);
    assert!(cx.debug_bounds("terminal").is_some() && cx.debug_bounds("tool-panel").is_none());
    cx.simulate_input("b");
    assert_eq!(session.read_with(cx, |s, cx| s.draft(cx)), "ab");
}

/// A page alone in the sheet goes over its session's chat, which takes its pane.
#[gpui_kit::test]
fn a_lone_page_goes_over_its_chat(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(2000.), px(982.)));
    let session = start_now(&workspace, cx);
    click("topbar-browser", cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(0, window, cx)));
    settled(cx);
    assert!(workspace.read_with(cx, |w, _| matches!(w.panes[..], [Pane::Browser(_)])));
    click("tool-place", cx);
    settled(cx);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.panes[0].session(), Some(&session));
        assert!(w.tool_shown(Tool::Browser, cx));
    });
    let page = workspace.read_with(cx, |w, _| w.browsers[&session.entity_id()].clone());
    cx.update(|window, cx| page.update(cx, |page, cx| page.focus(window, cx)));
    settled(cx);
    let on = cx.update(|window, cx| workspace.read(cx).focused_tool(window, cx));
    assert_eq!(on, Some(Tool::Browser), "the page is in the panel");
}

/// The Browser over the sheet at the last quit is there at the next launch, with a page in it.
#[gpui_kit::test]
fn the_browser_over_the_sheet_comes_back(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![crate::workspace::tests::saved("fake", "abc", 0)],
        beside: [("wai.browser-toggle".to_string(), false)].into(),
        open_tool: Some("wai.browser-toggle".into()),
        ..AppState::default()
    };
    state.save(&path).unwrap();
    cx.executor().allow_parking();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
    cx.simulate_resize(size(px(1512.), px(982.)));
    launch(&workspace, cx);
    settled(cx);
    workspace.read_with(cx, |w, cx| {
        assert!(w.tool_shown(Tool::Browser, cx));
        assert_eq!(w.browsers.len(), 1, "a page, not an empty panel");
    });
}

/// A peek whose tool opened by its keys is over: it does not come back when the tool closes.
#[cfg(unix)]
#[gpui_kit::test]
fn a_peek_ends_when_its_tool_opens(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let icon = center_of("topbar-terminal", cx);
    hover(icon, 210, cx);
    let card = center_of("tool-peek", cx);
    hover(card, 300, cx);
    assert!(cx.debug_bounds("tool-peek").is_some());
    cx.simulate_keystrokes("ctrl-`");
    settled(cx);
    assert!(cx.debug_bounds("tool-peek").is_none());
    hover(gpui_kit::point(px(400.), px(400.)), 500, cx);
    cx.simulate_keystrokes("ctrl-`");
    settled(cx);
    assert!(workspace.read_with(cx, |w, cx| !w.tool_shown(Tool::Terminal, cx)));
    assert!(cx.debug_bounds("tool-peek").is_none(), "the peek is back");

    // Nor after the place it was over went and came back.
    hover(icon, 210, cx);
    assert!(cx.debug_bounds("tool-peek").is_some());
    cx.simulate_keystrokes("secondary-,");
    hover(gpui_kit::point(px(400.), px(400.)), 10, cx);
    cx.simulate_keystrokes("escape");
    settled(cx);
    assert!(cx.debug_bounds("tool-peek").is_none());
}

/// A click anywhere in a peek pins it, on a control too.
#[gpui_kit::test]
fn a_click_on_a_control_pins_the_peek(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    workspace.update(cx, |w, _| w.tools.searching = true);
    let icon = center_of("tab-files", cx);
    hover(icon, 210, cx);
    let button = center_of("search-regex", cx);
    cx.simulate_click(button, Default::default());
    settled(cx);
    assert!(cx.debug_bounds("tool-peek").is_none());
    assert!(workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Files, cx)));
    assert!(workspace.read_with(cx, |w, _| w.tools.searching));
}

/// The dot is the session's whose agent opened the page: it does not stand for another one, and
/// a page already in sight lights none.
#[gpui_kit::test]
fn a_waiting_page_is_its_sessions(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(2000.), px(982.)));
    let first = start_now(&workspace, cx);
    let second = start_now(&workspace, cx);
    workspace.update(cx, |w, _| {
        w.beside.insert("wai.browser-toggle".into(), false)
    });
    let show = |s: &gpui_kit::Entity<crate::chat::ChatSession>, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(s.clone(), false, window, cx));
            window.render_frame(cx);
        })
    };
    let dot = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("browser-dot").is_some()
        })
    };
    let reveal = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.reveal_browser(&first, false, window, cx))
        })
    };
    reveal(cx);
    assert!(!dot(cx), "the session in front has no page");
    click("topbar-browser", cx);
    show(&first, cx);
    assert!(dot(cx), "opening the other's page leaves it");
    click("topbar-browser", cx);
    assert!(!dot(cx));
    let said = label("topbar-browser", cx).unwrap();
    assert!(said.ends_with(". 2 pages open"), "{said}");
    // Back on screen, the session has its page in the panel only.
    show(&second, cx);
    show(&first, cx);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.tool_over(cx), Some(Tool::Browser));
    });
    // Its page beside it, in sight.
    click("tool-place", cx);
    workspace.update(cx, |w, _| {
        w.beside.insert("wai.browser-toggle".into(), false)
    });
    reveal(cx);
    assert!(!dot(cx));
}

/// Beside a session, a file has the session's tools: the Browser's icon opens and hides its page.
#[gpui_kit::test]
fn the_browser_opens_from_a_file_beside_its_session(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(3200.), px(982.)));
    start_now(&workspace, cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, "hi").unwrap();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.panes.push(Pane::Empty(None));
            w.focus_pane(1, window, cx);
            w.open_file(file, None, window, cx)
        })
    });
    wait_until(cx, "the file", |cx| {
        workspace.read_with(cx, |w, _| {
            matches!(w.panes[w.focused_pane], Pane::Editor(_))
        })
    });
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.render_frame(cx));
        workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Browser, cx))
    };
    click("topbar-browser", cx);
    assert!(shown(cx), "it opens");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(1, window, cx)));
    assert!(shown(cx), "it is lit from the file too");
    click("topbar-browser", cx);
    assert!(!shown(cx), "and hides");
}

/// ⌘⇧F from the prompt box, where the text field has a command of its own on these keys.
#[gpui_kit::test]
fn search_opens_from_the_prompt_box(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    cx.simulate_input("a");
    cx.simulate_keystrokes("secondary-shift-f");
    assert!(
        workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Files, cx)
            && w.tools.searching)
    );
    cx.simulate_input("b");
    assert_eq!(session.read_with(cx, |s, cx| s.draft(cx)), "a");
}

/// The peek has the tool's name, its keys and what waits behind it, so no tooltip covers it; once
/// the tool is open its icon has one again.
#[gpui_kit::test]
fn a_peek_says_what_the_tooltip_would(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let files = center_of("tab-files", cx);
    hover(files, 1000, cx);
    assert!(cx.debug_bounds("tool-peek").is_some());
    assert_eq!(
        label("peek-hint", cx).as_deref(),
        Some("Click to pin (⌘⇧E)")
    );
    assert!(cx.debug_bounds("tip").is_none(), "a tooltip over the peek");
    click("tab-files", cx);
    settled(cx);
    hover(gpui_kit::point(px(700.), px(500.)), 300, cx);
    hover(files, 1000, cx);
    assert!(cx.debug_bounds("tool-peek").is_none());
    assert!(cx.debug_bounds("tip").is_some());
}

/// What waits behind Summary is what the top bar counts, a failure too.
#[gpui_kit::test]
fn icons_say_what_waits(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let states = [
        crate::chat::TurnState::NeedsYou,
        crate::chat::TurnState::Error("it broke".into()),
    ];
    let summary = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.tool_waits(Tool::Summary, cx))
    };
    assert_eq!(summary(cx), None);
    for (state, words) in states.into_iter().zip(["1 needs you", "2 need you"]) {
        let session = start_now(&workspace, cx);
        session.update(cx, |s, _| s.model.state = state);
        assert_eq!(summary(cx).as_deref(), Some(words));
    }
}

/// Hiding the icon of an open tool closes it, and the keys go back to the pane.
#[gpui_kit::test]
fn hiding_an_open_tool_closes_it(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    click("tab-files", cx);
    settled(cx);
    assert!(workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Files, cx)));
    menu_item("tools", "Files", cx);
    assert!(!workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Files, cx)));
    // Its key still opens it.
    cx.simulate_keystrokes("secondary-shift-e");
    assert!(workspace.read_with(cx, |w, cx| w.tool_shown(Tool::Files, cx)));
}

/// A page is told it is drawn wherever it shows (its pane, the panel), and that it is not under
/// another tool, another place or Settings.
#[gpui_kit::test]
fn a_page_knows_whether_it_is_on_screen(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    start_now(&workspace, cx);
    let id = workspace.read_with(cx, |w, _| w.sessions[0].entity_id());
    let drawn = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| w.page_drawn(id, cx))
    };
    assert!(!drawn(cx), "no page yet");
    click("topbar-browser", cx);
    assert!(drawn(cx), "beside");
    for place in ["place-home", "place-room", "place-history"] {
        click(place, cx);
        assert!(!drawn(cx), "{place}");
        click(place, cx);
        assert!(drawn(cx), "back from {place}");
    }
    click("tool-place", cx);
    settled(cx);
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert!(drawn(cx), "over");
    click("place-room", cx);
    assert!(!drawn(cx), "over, in Room");
    click("place-room", cx);
    cx.simulate_keystrokes("secondary-,");
    assert!(!drawn(cx), "over, under Settings");
    cx.simulate_keystrokes("escape");
    assert!(drawn(cx), "back from Settings");
    click("tab-files", cx);
    assert!(!drawn(cx), "another tool in its panel");
}

/// A page's error, a path wider than the panel, wraps inside it.
#[gpui_kit::test]
fn a_long_page_error_stays_in_the_panel(cx: &mut TestAppContext) {
    if !crate::browser::BUILT {
        return;
    }
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    start_now(&workspace, cx);
    click("topbar-browser", cx);
    let page = workspace.read_with(cx, |w, _| w.browsers.values().next().unwrap().clone());
    page.update(cx, |p, cx| {
        p.fail_for_test(&"/a/long/path".repeat(40), cx);
    });
    click("tool-place", cx);
    settled(cx);
    let panel = cx.debug_bounds("tool-panel").expect("the panel");
    let note = cx.debug_bounds("page-note").expect("the error");
    assert!(note.left() >= panel.left(), "{note:?} in {panel:?}");
    assert!(note.right() <= panel.right(), "{note:?} in {panel:?}");
}

/// A session that ends while its tool is open takes the panel with it, and the keys still reach
/// what is left.
#[gpui_kit::test]
fn a_session_that_closes_takes_its_panel(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    start_now(&workspace, cx);
    click("tab-files", cx);
    settled(cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    let id = session.entity_id();
    let handle = workspace.read_with(cx, |w, _| w.tools.focus[0].clone());
    cx.update(|window, cx| window.focus(&handle, cx));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.archive_session(&session, window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(workspace.read_with(cx, |w, _| !w.tools.over.contains_key(&Some(id))));
    cx.simulate_keystrokes("secondary-shift-e");
    settled(cx);
    assert!(cx.debug_bounds("tool-panel").is_some(), "the keys work");
}

/// With "Reduce motion" the panel is in its place at once.
#[gpui_kit::test]
fn reduced_motion_has_no_slide(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (_, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    let pane = cx.debug_bounds("pane-0").expect("pane-0");
    click("topbar-agents", cx);
    cx.update(|window, cx| window.render_frame(cx));
    let panel = cx.debug_bounds("tool-panel").expect("the panel");
    assert_eq!(panel.right(), pane.right() - px(8.));
}

/// ⌘W with the focus in a tool closes the tool, over the chat or beside it, and never the
/// session's pane.
#[gpui_kit::test]
fn the_close_key_takes_the_tool_in_focus(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    start_now(&workspace, cx);
    for (form, id) in ["tool-panel", "tool-column"].into_iter().enumerate() {
        click("tab-files", cx);
        settled(cx);
        if form == 1 {
            click("tool-place", cx);
            settled(cx);
        }
        assert!(cx.debug_bounds(id).is_some(), "{id}");
        let handle = workspace.read_with(cx, |w, _| w.tools.focus[form].clone());
        cx.update(|window, cx| window.focus(&handle, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-w");
        settled(cx);
        assert!(cx.debug_bounds(id).is_none(), "{id}");
        assert!(workspace.read_with(cx, |w, _| w.panes[0].session().is_some()));
    }
}

/// Option with an arrow moves the icon in focus, past a hidden one, and not off the ends.
#[gpui_kit::test]
fn the_keyboard_moves_an_icon(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, cx| w.toggle_hidden("wai.files", cx));
    let rest = |cx: &mut VisualTestContext| {
        let mut drawn = drawn_icons(cx);
        drawn.truncate(2);
        drawn
    };
    assert_eq!(rest(cx), ["topbar-agents", "topbar-review"]);
    // The first stop of the bar that answers is its first icon.
    let reached = (0..60).any(|_| {
        cx.simulate_keystrokes("tab alt-up");
        assert_eq!(rest(cx), ["topbar-agents", "topbar-review"]);
        cx.simulate_keystrokes("alt-down");
        rest(cx) == ["topbar-review", "topbar-agents"]
    });
    assert!(reached, "Tab never reached the bar");
    cx.simulate_keystrokes("alt-up");
    assert_eq!(rest(cx), ["topbar-agents", "topbar-review"]);
}
