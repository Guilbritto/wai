//! The window's layout: what shows, what gives way and where the focus goes.

use super::*;
use crate::sidebar::tests::center_of;
use crate::workspace::Place;

/// A lone empty pane fills the sheet and has nothing to close: no ×, and ⌘W leaves it. In a
/// split, an empty pane's × drops that pane; one that says why its session did not open is
/// dismissed.
#[gpui_kit::test]
fn a_lone_empty_pane_stays(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    assert_eq!(label("pane-close", cx), None);
    cx.simulate_keystrokes("secondary-w");
    assert!(drawn("pane-0", cx).is_some());

    start_now(&workspace, cx);
    workspace.update(cx, |w, _| w.panes.push(Pane::Empty(None)));
    click("pane-close", cx);
    workspace.read_with(cx, |w, _| {
        assert!(matches!(w.panes[..], [Pane::Session(_)]));
        assert_eq!(w.sessions.len(), 1, "the session stays open");
    });

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(0, window, cx)));
    assert!(drawn("pane-0", cx).is_some(), "an empty pane is left");
    workspace.update(cx, |w, _| w.panes[0] = Pane::Empty(Some("It broke".into())));
    click("pane-close", cx);
    assert!(workspace.read_with(cx, |w, _| matches!(w.panes[..], [Pane::Empty(None)])));
}

/// The terminal lives in the project: it goes with it while another place shows, its shell
/// running, and its key brings both back.
#[gpui_kit::test]
fn the_terminal_goes_with_the_project(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the terminal runs a real shell
    let (workspace, cx) = open(cx, Settings::default());
    cx.simulate_keystrokes("ctrl-`");
    let shell = workspace.read_with(cx, |w, _| w.terminal().cloned());
    assert!(drawn("tool-panel", cx).is_some() && shell.is_some());
    click("place-home", cx);
    assert!(drawn("pane-0", cx).is_none() && drawn("tool-panel", cx).is_none());
    cx.simulate_keystrokes("ctrl-`");
    assert!(drawn("pane-0", cx).is_some() && drawn("tool-panel", cx).is_some());
    assert_eq!(workspace.read_with(cx, |w, _| w.terminal().cloned()), shell);
}

/// Home, Room and History show in the sheet with their button filled, and a click on the
/// current one goes back to the project. Room, which shows every session, has no list.
#[gpui_kit::test]
fn places_show_in_the_sheet(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let places = [
        ("place-home", ElementId::from("home-heading")),
        ("place-room", ("agent-card", 1usize).into()),
        ("place-history", "all-projects".into()),
    ];
    let lit = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let on = |id: &&str| window.find(id.to_string()).selected() == Some(true);
            let buttons = ["place-home", "place-room", "place-history"];
            buttons.into_iter().filter(on).collect::<Vec<_>>()
        })
    };
    for (button, content) in places {
        click(button, cx);
        assert_eq!(lit(cx), [button]);
        assert!(drawn("place", cx).is_some() && drawn("pane-0", cx).is_none());
        assert_eq!(drawn("sidebar", cx).is_some(), button != "place-room");
        let there = cx.update(|window, _| window.try_find(content).is_some());
        assert!(there, "{button} shows what it names");
        click(button, cx);
        assert!(lit(cx).is_empty());
        assert!(drawn("place", cx).is_none() && drawn("pane-0", cx).is_some());
    }
    // Settings and Extensions are pages over the place: it is there again when they close.
    click("place-home", cx);
    cx.simulate_keystrokes("secondary-,");
    assert!(lit(cx).is_empty() && drawn("place", cx).is_none());
    cx.simulate_keystrokes("escape");
    assert_eq!(lit(cx), ["place-home"]);
    // From a page, a place's button leaves the page.
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
    click("place-room", cx);
    assert_eq!(lit(cx), ["place-room"]);
}

/// Whatever shows a session, a file, a terminal or a pane goes back to the project, from any
/// place; the keys of what is open already show it, they do not close it.
#[gpui_kit::test]
fn what_lives_in_the_project_brings_it_back(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, "hi").unwrap();
    let session = pane_session(&workspace, 0, cx);
    let edit =
        |act: &dyn Fn(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>),
         cx: &mut VisualTestContext| {
            cx.update(|window, cx| workspace.update(cx, |w, cx| act(w, window, cx)))
        };
    type Act<'a> = &'a dyn Fn(&mut VisualTestContext);
    let acts: [(&str, Act); 9] = [
        ("⌃`", &|cx| cx.simulate_keystrokes("ctrl-`")),
        ("⌘T", &|cx| cx.simulate_keystrokes("secondary-t")),
        ("⌘1", &|cx| cx.simulate_keystrokes("secondary-1")),
        ("⌘W", &|cx| cx.simulate_keystrokes("secondary-w")),
        ("⌥⌘B", &|cx| cx.simulate_keystrokes("secondary-alt-b")),
        ("⌘N", &|cx| cx.simulate_keystrokes("secondary-n")),
        ("a row", &|cx| {
            edit(
                &|w, window, cx| w.show(session.clone(), false, window, cx),
                cx,
            )
        }),
        ("to the side", &|cx| {
            edit(
                &|w, window, cx| w.show(session.clone(), true, window, cx),
                cx,
            )
        }),
        ("a file", &|cx| {
            edit(
                &|w, window, cx| w.open_file(file.clone(), None, window, cx),
                cx,
            )
        }),
    ];
    for (what, act) in acts {
        for place in [Place::Home, Place::Room, Place::History] {
            edit(&|w, window, cx| w.show_place(place, window, cx), cx);
            assert!(drawn("pane-0", cx).is_none());
            act(cx);
            assert!(drawn("pane-0", cx).is_some(), "{what} from {place:?}");
        }
    }
    let state = workspace.read_with(cx, |w, cx| {
        (
            w.tool_form(crate::tools::Tool::Terminal, cx).is_some(),
            w.inspector_shown(cx),
        )
    });
    assert_eq!(state, (true, true));
}

/// The keys go with the place: what is typed in Home never lands in the prompt box behind it,
/// and the box has the caret again with the project.
#[gpui_kit::test]
fn a_place_takes_the_keys(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let session = pane_session(&workspace, 1, cx);
    let typed = |text: &str, cx: &mut VisualTestContext| {
        cx.simulate_input(text);
        session.read_with(cx, |s, cx| s.draft(cx))
    };
    assert_eq!(typed("a", cx), "a");
    click("place-home", cx);
    assert_eq!(typed("b", cx), "a");
    // What ends or moves in the panes meanwhile takes no key either.
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(1, window, cx)));
    assert_eq!(typed("c", cx), "a");
    click("place-home", cx);
    assert_eq!(typed("d", cx), "ad");
}

/// A session dragged from another place brings the panes on screen for the drop, and only
/// while the drag lasts: let go over none of them, the place is back.
#[gpui_kit::test]
fn a_drag_shows_the_panes_while_it_lasts(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    click("place-room", cx);
    let card = center_of(("agent-card", 0usize), cx);
    let none = Modifiers::none();
    cx.simulate_mouse_move(card, None, none);
    cx.simulate_mouse_down(card, MouseButton::Left, none);
    cx.simulate_mouse_move(card + point(px(8.), px(0.)), MouseButton::Left, none);
    assert!(drawn("pane-0", cx).is_some());
    let bar = point(px(600.), px(20.));
    cx.simulate_mouse_move(bar, MouseButton::Left, none);
    cx.simulate_mouse_up(bar, MouseButton::Left, none);
    assert!(drawn("pane-0", cx).is_none());
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Room);
    let card = center_of(("agent-card", 0usize), cx);
    drag_to_pane(card, 1, 0.5, cx);
    assert!(
        drawn("pane-0", cx).is_some(),
        "the drop stays in the project"
    );
}

/// ⌘B folds the list to its faces and unfolds it, as the button at the top of the faces does. In
/// Room, which has no list, ⌘B goes back to it.
#[gpui_kit::test]
fn the_list_folds_and_unfolds(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    cx.simulate_resize(size(px(1400.), px(900.)));
    let width = |cx: &mut VisualTestContext| {
        let drawn = drawn("sidebar", cx).expect("the list").size.width;
        let folded = workspace.read_with(cx, |w, _| w.list_folded);
        assert_eq!(drawn == px(crate::workspace::FOLDED_WIDTH), folded);
        drawn
    };
    let pane = drawn("pane-0", cx).expect("pane drawn");
    assert_eq!(width(cx), px(crate::workspace::LIST_WIDTH));
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(width(cx), px(58.));
    let wide = drawn("pane-0", cx).expect("pane drawn");
    assert_eq!(
        wide.size.width - pane.size.width,
        px(crate::workspace::LIST_WIDTH - 58.)
    );
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(width(cx), px(crate::workspace::LIST_WIDTH));

    cx.simulate_keystrokes("secondary-b");
    click("topbar-sidebar", cx);
    assert_eq!(width(cx), px(crate::workspace::LIST_WIDTH));
    cx.simulate_resize(size(px(1079.), px(900.)));
    assert_eq!(width(cx), px(244.));

    click("place-room", cx);
    assert!(drawn("sidebar", cx).is_none());
    cx.simulate_keystrokes("secondary-b");
    assert_eq!(width(cx), px(244.));
    assert!(drawn("pane-0", cx).is_some());
}

/// Nothing floats over the transcript: every session pane has its header in flow above its
/// transcript, and only a split shows close.
#[gpui_kit::test]
fn pane_header_never_covers_the_transcript(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let header = window.find("session-header").bounds();
        let transcript = window.find("transcript").bounds();
        assert_eq!(header.size.height, px(56.));
        assert!(
            header.bottom() <= transcript.top(),
            "{header:?} covers {transcript:?}"
        );
        assert!(window.try_find("session-title").is_some());
        assert!(window.try_find("session-close").is_none(), "alone: no ×");
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[1], true, window, cx)));
    let panes = workspace.read_with(cx, |w, _| {
        w.panes
            .iter()
            .filter_map(|p| p.session().cloned())
            .collect::<Vec<_>>()
    });
    assert_eq!(panes.len(), 2);
    cx.update(|window, cx| {
        window.render_frame(cx);
        for session in &panes {
            let pane = window.within(ElementId::View(session.entity_id()));
            let header = pane.find("session-header").bounds();
            let transcript = pane.find("transcript").bounds();
            assert_eq!(header.size.height, px(40.));
            assert!(
                header.bottom() <= transcript.top(),
                "{header:?} covers {transcript:?}"
            );
            assert!(pane.try_find("session-close").is_some());
        }
    });
}

#[gpui_kit::test]
fn toggle_terminal_action_flips_visibility(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the terminal runs a real shell
    let (workspace, cx) = open(cx, Settings::default());
    cx.simulate_keystrokes("ctrl-`");
    assert!(workspace.read_with(cx, |w, cx| {
        w.tool_form(crate::tools::Tool::Terminal, cx).is_some()
    }));
    cx.simulate_keystrokes("ctrl-`");
    assert!(workspace.read_with(cx, |w, cx| {
        w.tool_form(crate::tools::Tool::Terminal, cx).is_none()
    }));
}

/// The top bar and the footer run across the window; between them the sheet touches both, with
/// the list at its left and the right bar at its right, or 10 px of frame where there is no bar.
/// A window under 1080 px has a narrower list. The terminal keeps its height.
#[gpui_kit::test]
fn the_frame_keeps_its_measures(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the terminal runs a real shell
    let (_, cx) = open(cx, Settings::default());
    cx.simulate_keystrokes("ctrl-`");
    click("tool-place", cx);
    for (window, list) in [
        (size(px(1512.), px(982.)), 290.),
        (size(px(1080.), px(700.)), 290.),
        (size(px(760.), px(640.)), 244.),
    ] {
        cx.simulate_resize(window);
        cx.run_until_parked();
        let mut at = |name: &'static str| cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        let (bar, footer) = (at("title-bar-row"), at("bottombar"));
        assert_eq!(
            (bar.origin, bar.size.width),
            (Point::default(), window.width)
        );
        assert_eq!(bar.size.height, px(50.));
        assert_eq!(footer.size, size(window.width, px(38.)));
        assert_eq!(footer.bottom(), window.height);
        let (sidebar, pane, terminal) = (at("sidebar"), at("pane-0"), at("terminal"));
        assert_eq!(sidebar.size.width, px(list), "window {window:?}");
        assert_eq!((pane.top(), pane.left()), (bar.bottom(), sidebar.right()));
        let bar = at("tools");
        assert_eq!((bar.left(), bar.right()), (pane.right(), window.width));
        assert_eq!(bar.size.width, px(54.));
        assert_eq!(
            terminal.size.height,
            px(crate::workspace::shell::TERMINAL_HEIGHT)
        );
        assert_eq!(terminal.bottom(), footer.top());
        click("place-history", cx);
        let list = cx.debug_bounds("sidebar").expect("the list");
        let sheet = drawn("place", cx).expect("the place").center().x;
        assert_eq!(sheet, (list.right() + window.width - px(10.)) / 2.);
        click("place-history", cx);
    }
}

/// Presses at `from` and moves 1 px: on the macOS title bar, a window move. The test
/// window's `start_window_move` is `unimplemented!`, so a move panics.
fn press_and_nudge(from: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.drag(from, from + point(px(1.), px(0.)), cx));
}

/// A press on a control of the top bar never moves the window.
#[gpui_kit::test]
fn top_bar_actions_do_not_move_the_window(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Settings::default());
    for id in [
        "topbar-palette",
        "topbar-account",
        "project-add",
        "place-home",
        "place-room",
        "place-history",
    ] {
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().center()
        });
        press_and_nudge(at, cx);
    }
}

/// On its empty space it does.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn the_top_bar_moves_the_window(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Settings::default());
    let free = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("topbar-free").bounds()
    });
    let empty = free.center();
    let moved = std::panic::AssertUnwindSafe(|| press_and_nudge(empty, cx));
    assert!(std::panic::catch_unwind(moved).is_err());
}

/// The top bar starts after the traffic lights; in full screen they leave, and so does the gap.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn full_screen_has_no_gap_for_the_traffic_lights(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Settings::default());
    let start = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("topbar").bounds().left()
        })
    };
    assert_eq!(start(cx), px(86.));
    cx.update(|window, _| window.toggle_fullscreen());
    assert_eq!(start(cx), px(16.));
}

/// A toast never covers the prompt box: it keeps to a tool's column, under a panel's header, or
/// at the top when neither is open.
#[gpui_kit::test]
fn toasts_stay_clear_of_the_prompt_box(cx: &mut TestAppContext) {
    let (workspace, cx) = marked_done(cx);
    assert!(!workspace.read_with(cx, |w, cx| w.inspector_shown(cx)));
    assert!(toast_shows("undo", cx));
    let toast =
        |cx: &mut VisualTestContext| cx.update(|window, _| window.find("toast-words").bounds());
    let pane = cx.debug_bounds("pane-1").unwrap();
    let card = toast(cx);
    assert!(card.right() < pane.right(), "{card:?} over {pane:?}");
    assert!(card.bottom() < pane.center().y, "{card:?} over {pane:?}");

    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.toggle_summary(&ToggleAgents, window, cx))
    });
    assert!(workspace.read_with(cx, |w, cx| w.inspector_shown(cx)));
    assert!(toast_shows("undo", cx));
    let pane = cx.debug_bounds("pane-1").unwrap();
    let card = toast(cx);
    assert!(card.left() > pane.right(), "{card:?} beside {pane:?}");
}

/// Extensions stands in the panes' place, so what a toolbar button shows is not on screen:
/// the button is not lit, and it brings the panes back with the thing open.
#[gpui_kit::test]
fn toolbar_buttons_uncover_what_they_show(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the shell is a real process
    let (workspace, cx) = open(cx, Settings::default());
    let lit = |id: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id.to_string()).selected() == Some(true)
        })
    };
    click("topbar-terminal", cx);
    assert!(lit("topbar-terminal", cx));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
    // Extensions has no right bar, but the keys work there.
    assert!(cx.debug_bounds("tools").is_none());
    cx.simulate_keystrokes("ctrl-`");
    assert!(lit("topbar-terminal", cx), "shown, not closed");
    assert!(workspace.read_with(
        cx,
        |w, cx| w.tool_form(crate::tools::Tool::Terminal, cx).is_some() && !w.extensions_open
    ));
    click("topbar-terminal", cx);
    assert!(workspace.read_with(cx, |w, cx| {
        w.tool_form(crate::tools::Tool::Terminal, cx).is_none()
    }));
}

/// Settings covers the whole window. A key for something behind it goes back there and shows
/// that, never changing what the user cannot see: ⌘W closes Settings and no pane, ⌘E marks
/// nothing, and what was open already stays open.
#[gpui_kit::test]
fn keys_leave_settings_for_what_they_name(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    cx.simulate_keystrokes("ctrl-`");
    let press = |keys: &str, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("secondary-,");
        cx.run_until_parked();
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    };
    let back = |keys: &str, cx: &mut VisualTestContext| {
        press(keys, cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.settings_view().is_none(), "{keys} leaves Settings");
            assert_eq!(w.panes.len(), 2, "{keys}");
            assert!(w.terminal_visible && !w.list_folded, "{keys}");
        });
    };
    for keys in ["ctrl-`", "secondary-b", "secondary-alt-b", "secondary-w"] {
        back(keys, cx);
    }
    // The project on screen stays, ⌘⇧W too.
    for keys in ["secondary-1", "ctrl-tab", "secondary-shift-w"] {
        back(keys, cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.tabs.active), Some(0));
    }
    for (keys, pane) in [("secondary-alt-1", 0), ("secondary-alt-2", 1)] {
        back(keys, cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), pane);
    }
    back("secondary-alt-right", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 0);
    back("secondary-t", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.terminals.len()), 2);

    press("secondary-e", cx);
    assert!(workspace.read_with(cx, |w, _| w.settings_view().is_some()));
    let done = pane_session(&workspace, 0, cx);
    assert_eq!(
        done.read_with(cx, |s, _| s.model.lifecycle),
        Lifecycle::Active
    );
    // Back in the workspace the same keys act again.
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("secondary-b");
    assert!(workspace.read_with(cx, |w, _| w.list_folded));
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(workspace.read_with(cx, |w, _| w.panes.len()), 1);
}

/// What covers the panes does not take the focus with it when it closes: the next key works.
#[gpui_kit::test]
fn keys_work_after_extensions_closes(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let search = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        let field = cx.debug_bounds("ext-search").expect("the search field");
        cx.simulate_click(field.center(), Modifiers::none());
    };
    let covered = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2);
            (w.extensions_open, w.settings_view().is_some())
        })
    };
    for keys in ["secondary-w", "secondary-alt-b"] {
        search(cx);
        cx.simulate_keystrokes(keys);
        assert_eq!(covered(cx), (false, false), "{keys}");
        cx.simulate_keystrokes("secondary-,");
        assert_eq!(covered(cx), (false, true), "{keys}, then a key");
        cx.simulate_keystrokes("escape");
    }
    // From Settings to Extensions, then out of it.
    cx.simulate_keystrokes("secondary-,");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_extensions(window, cx)));
    assert_eq!(covered(cx), (true, false));
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(covered(cx), (false, false));
    // The sidebar goes and comes back over Extensions.
    search(cx);
    for hidden in [true, false] {
        cx.simulate_keystrokes("secondary-b");
        assert_eq!(covered(cx), (true, false));
        assert_eq!(workspace.read_with(cx, |w, _| w.list_folded), hidden);
    }
}

/// What holds the focus leaves the screen: the next key works all the same, and the caret is
/// in the prompt again once the panes are back.
#[gpui_kit::test]
fn focus_leaves_with_what_leaves_the_screen(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let session = pane_session(&workspace, 1, cx);
    let typed = |text: &str, cx: &mut VisualTestContext| {
        cx.simulate_input(text);
        session.read_with(cx, |s, cx| s.draft(cx))
    };
    // From the palette, which gives the focus back to what had it.
    let run = |command: &str, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("secondary-shift-p");
        cx.simulate_input(command);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };
    // The prompt goes behind Extensions.
    run("extensions", cx);
    cx.simulate_keystrokes("secondary-b");
    assert!(workspace.read_with(cx, |w, _| w.extensions_open && w.list_folded));
    cx.simulate_keystrokes("secondary-b");
    cx.simulate_keystrokes("escape");
    assert_eq!(typed("a", cx), "a");
    // Closing the Search panel returns the focus to the prompt.
    run("search", cx);
    run("files", cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(typed("b", cx), "ab");
    // Settings closes.
    cx.simulate_keystrokes("secondary-,");
    cx.simulate_keystrokes("escape");
    assert!(workspace.read_with(cx, |w, _| w.settings_view().is_none()));
    assert_eq!(typed("c", cx), "abc");
}

/// The newest toast shows alone, with a count of the rest; the pointer over it brings them
/// all out, none over another, and leaving puts them back.
#[gpui_kit::test]
fn toasts_show_one_at_a_time(cx: &mut TestAppContext) {
    let (_workspace, cx) = open(cx, Settings::default());
    for title in ["One", "Two", "Three"] {
        cx.update(|window, cx| {
            let toast = campo::toast::fail(title, cx);
            window.push_notification(toast, cx)
        });
        pass_ms(500, cx);
    }
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let all = window.find_all("toast-words").into_iter();
            all.map(|t| (t.label().unwrap_or_default().to_string(), t.bounds()))
                .collect::<Vec<_>>()
        })
    };
    let alone = shown(cx);
    assert_eq!(alone.len(), 1, "{alone:?}");
    assert_eq!(alone[0].0, "Three");
    assert_eq!(label("toast-more", cx).as_deref(), Some("2 more"));

    cx.simulate_mouse_move(alone[0].1.center(), None, Modifiers::none());
    // They slide out.
    for _ in 0..20 {
        shown(cx);
        pass_ms(50, cx);
    }
    let all = shown(cx);
    let names: Vec<_> = all.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["One", "Two", "Three"], "the newest lowest: {all:?}");
    assert!(
        all.windows(2).all(|w| w[0].1.bottom() < w[1].1.top()),
        "{all:?}"
    );
    assert!(!toast_shows("toast-more", cx));

    let away = point(px(4.), px(4.));
    cx.simulate_mouse_move(away, None, Modifiers::none());
    assert_eq!(shown(cx).len(), 1);

    // The last one goes under the pointer: the next ones still come one at a time.
    let at = shown(cx)[0].1.center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.update(|window, cx| window.clear_notifications(cx));
    pass_ms(500, cx);
    assert_eq!(shown(cx).len(), 0);
    for title in ["Four", "Five"] {
        cx.update(|window, cx| {
            window.push_notification(campo::toast::fail(title, cx), cx);
        });
        pass_ms(500, cx);
    }
    assert_eq!(shown(cx).len(), 1);
    assert_eq!(label("toast-more", cx).as_deref(), Some("1 more"));
}
