//! The sessions' life, and what extensions see and do of it.

use super::*;

#[gpui_kit::test]
fn no_default_opens_settings_on_new_session(cx: &mut TestAppContext) {
    let settings = Settings {
        default_agent: None,
        ..fake_settings("")
    };
    let (workspace, cx) = open(cx, settings);
    cx.simulate_keystrokes("secondary-n");
    workspace.read_with(cx, |w, cx| {
        let view = w.settings_view().expect("the settings modal");
        assert_eq!(view.read(cx).section(), crate::settings_view::Section::Ai);
        assert_eq!(
            view.read(cx).notice().as_deref(),
            Some(crate::workspace::CHOOSE_AI)
        );
        assert!(matches!(w.panes.as_slice(), [Pane::Empty(_)]));
        assert!(w.registry.read(cx).status("fake").is_none());
    });
}

#[gpui_kit::test]
fn new_session_opens_a_draft_without_starting_anything(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let flag = format!("--pid-file {}", wai_agent::quote(&pid));
    let (workspace, cx) = open(cx, fake_settings(&flag));

    cx.simulate_keystrokes("secondary-n");
    cx.run_until_parked();
    workspace.read_with(cx, |w, cx| {
        assert!(matches!(w.panes[0], Pane::Draft(_)));
        assert_eq!(w.drafts.len(), 1);
        assert!(w.sessions.is_empty());
        assert!(w.registry.read(cx).status("fake").is_none());
    });
    assert!(!pid.exists(), "no agent process started");
}

#[gpui_kit::test]
fn every_entry_point_opens_a_draft(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, _| {
        w.templates = vec![template("t", Some("fake"), "Write tests")]
    });
    let drafts = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.drafts.len());
    let last = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.drafts.last().unwrap().read(cx).text(cx))
    };
    let untouched = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| {
            w.sessions.is_empty() && w.registry.read(cx).status("fake").is_none()
        })
    };

    click("sessions-new", cx);
    assert_eq!(drafts(cx), 1);
    assert!(untouched(cx));

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click("sessions-blank", cx);
    });
    assert_eq!(drafts(cx), 2);
    assert!(untouched(cx));

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.start_template(0, window, cx)));
    assert_eq!(drafts(cx), 3);
    assert_eq!(last(cx), "Write tests");
    assert!(untouched(cx));

    let ext = wai_ext::ExtId::new("opener").unwrap();
    let command = wai_ext::CommandSpec {
        id: "review".into(),
        title: "Review".into(),
        prompt: Some("Review".into()),
    };
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.run_ext_command(&ext, command, window, cx))
    });
    assert_eq!(drafts(cx), 4);
    assert_eq!(last(cx), "Review");
    assert!(untouched(cx));
}

/// ⌘W on a draft never sent discards it: no session, nothing left in the Open list.
#[gpui_kit::test]
fn closing_a_blank_draft_discards_it(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_keystrokes("secondary-n secondary-w");
    workspace.read_with(cx, |w, _| {
        assert!(w.drafts.is_empty());
        assert!(matches!(w.panes[..], [Pane::Empty(None)]));
    });
}

#[gpui_kit::test]
fn new_session_twice_gives_two_drafts(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_keystrokes("secondary-n secondary-n");
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.drafts.len(), 2);
        assert_eq!(w.panes[0].draft(), Some(&w.drafts[1]));
    });
}

#[gpui_kit::test]
fn sending_a_draft_starts_one_session_in_its_folder(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() == 1)
    });
    let session = workspace.read_with(cx, |w, _| {
        assert!(w.drafts.is_empty());
        assert_eq!(w.panes[0].session(), w.sessions.first());
        w.sessions[0].clone()
    });
    session.read_with(cx, |s, _| {
        assert_eq!(canonical(&s.cwd), canonical(&std::env::temp_dir()));
        assert_eq!(
            s.model.items[0],
            ChatItem::User {
                text: "hello".into()
            }
        );
    });
    wait_until(cx, "the reply", |cx| {
        session.read_with(cx, |s, _| {
            s.model.items.iter().any(
                |i| matches!(i, ChatItem::Agent { text } if text.contains("Hello from fake agent")),
            )
        })
    });
}

#[gpui_kit::test]
fn failed_start_keeps_the_draft(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "a").unwrap();
    let (workspace, cx) = open(cx, fake_settings("--require-auth"));
    cx.simulate_keystrokes("secondary-n");
    let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
    cx.update(|window, cx| draft.update(cx, |d, cx| d.attach(&[file], window, cx)));
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");

    wait_until(cx, "the notice", |cx| {
        draft.read_with(cx, |d, _| d.notice == Some(signed_out("fake")))
    });
    draft.read_with(cx, |d, cx| {
        assert!(d.starting.is_none());
        assert_eq!(d.text(cx), "@a.txt hello");
    });
    workspace.read_with(cx, |w, _| {
        assert!(w.sessions.is_empty());
        assert_eq!(w.panes[0].draft(), Some(&draft));
    });
}

#[gpui_kit::test]
fn send_to_a_missing_folder_keeps_the_draft(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_keystrokes("secondary-n");
    let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
    draft.update(cx, |d, _| d.folder = gone.clone());
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    draft.read_with(cx, |d, cx| {
        let want = format!("The folder {} no longer exists.", shown(&gone));
        assert_eq!(d.notice.as_deref(), Some(want.as_str()));
        assert!(d.starting.is_none());
        assert_eq!(d.text(cx), "hello");
    });
    workspace.read_with(cx, |w, cx| {
        assert!(w.registry.read(cx).status("fake").is_none());
    });
}

#[gpui_kit::test]
fn new_session_appears_in_open_list(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let tmp = tempfile::tempdir().unwrap();
    let (settings, gate) = gated("", tmp.path());
    let (workspace, cx) = open(cx, settings);
    let start = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.start_session("fake".into(), None, false, None, window, cx)
            })
        })
    };

    start(cx);
    workspace.read_with(cx, |w, _| {
        assert!(
            matches!(&w.panes[0], Pane::Preparing { agent, .. } if agent == "fake"),
            "the pane is reserved while the agent prepares the session"
        )
    });
    // Ignored: the pane is already waiting for a session.
    start(cx);
    workspace.read_with(cx, |w, _| assert_eq!(w.starting.get("fake"), Some(&1)));

    std::fs::write(&gate, "").unwrap();
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
    });
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 1);
        assert_eq!(w.panes[0].session(), w.sessions.first());
    });
}

/// An agent may describe a session (title, usage, commands) before `new_session` returns:
/// those events wait for the session, up to 1,000 of them.
#[gpui_kit::test]
fn events_before_the_session_lands_are_replayed(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let tmp = tempfile::tempdir().unwrap();
    let (settings, gate) = gated("", tmp.path());
    let (workspace, cx) = open(cx, settings);
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());

    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.start_session("fake".into(), None, false, None, window, cx)
        })
    });
    let preparing = |w: &Workspace, _: &_| matches!(w.panes[0], Pane::Preparing { .. });
    assert!(workspace.read_with(cx, preparing));
    registry.update(cx, |_, cx| {
        for i in 0..=1_000 {
            cx.emit(RegistryEvent::Session {
                agent: "fake".into(),
                session: "fake-1".into(),
                event: SessionEvent::Title(format!("title {i}")),
            });
        }
    });

    std::fs::write(&gate, "").unwrap();
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
    });
    let title = workspace.read_with(cx, |w, cx| {
        w.panes[0].session().unwrap().read(cx).model.title.clone()
    });
    // The 1,001st event was dropped.
    assert_eq!(title.as_deref(), Some("title 999"));
}

/// ⌘W on a "Preparing…" pane only takes it off the screen: the session still opens, in the
/// sidebar.
#[gpui_kit::test]
fn hide_while_preparing_still_opens_the_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));

    start_unwaited(&workspace, cx);
    cx.simulate_keystrokes("secondary-w");
    workspace.read_with(cx, |w, _| {
        assert!(matches!(w.panes[..], [Pane::Empty(None)]))
    });
    start_unwaited(&workspace, cx);
    wait_until(cx, "both sessions to land", |cx| {
        workspace.read_with(cx, |w, _| {
            w.starting.get("fake") == Some(&0) && w.panes[0].session().is_some()
        })
    });

    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 2, "both sessions open");
        assert_eq!(w.panes[0].session(), w.sessions.last());
    });
}

/// R87: a session pane's × does what ⌘W does there, focused or not: its pane goes and the
/// session stays open in the sidebar, running.
#[gpui_kit::test]
fn close_button_hides_its_own_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for (row, side) in rows.iter().zip([false, true]) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
    }
    let first = pane_session(&workspace, 0, cx);
    let second = pane_session(&workspace, 1, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(0, window, cx)));

    cx.update(|window, cx| {
        window.render_frame(cx);
        let pane = ElementId::View(second.entity_id());
        window.within(pane).click("session-close", cx);
    });

    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.panes[0].session(), Some(&first));
        assert!(w.sessions.contains(&second), "it stays in the open list");
    });

    // A click's mouse-down already focuses its pane; the × pressed from the keyboard does
    // not, and still hides its own pane.
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.show(second.clone(), true, window, cx);
            w.focus_pane(0, window, cx);
        })
    });
    second.update(cx, |_, cx| cx.emit(ChatEvent::Hide));
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.panes[0].session(), Some(&first));
    });

    // ⌘W on the last pane leaves it empty; both sessions stay open.
    cx.simulate_keystrokes("secondary-w");
    workspace.read_with(cx, |w, _| {
        assert!(matches!(w.panes[..], [Pane::Empty(None)]));
        assert_eq!(w.sessions, [first.clone(), second.clone()]);
    });
}

/// An Open row's × ends that session: it leaves the open list and the pane showing it goes.
#[gpui_kit::test]
fn open_row_close_ends_the_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(3));
    let rows = load_history(&workspace, 3, cx);
    for (row, side) in rows.iter().zip([false, false, true]) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
    }
    let close = |session: &Entity<crate::chat::ChatSession>, cx: &mut VisualTestContext| {
        let ix = workspace.read_with(cx, |w, _| w.sessions.iter().position(|s| s == session));
        reveal_card(ix.unwrap(), cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("open-close", ix.unwrap()), cx);
        });
    };
    let (left, right) = (
        pane_session(&workspace, 0, cx),
        pane_session(&workspace, 1, cx),
    );
    // A plain click shows the session alone (work areas D9): the first is open, in no pane.
    let hidden = workspace.read_with(cx, |w, _| {
        w.sessions
            .iter()
            .find(|s| ![&left, &right].contains(s))
            .cloned()
    });

    close(&hidden.expect("a session in no pane"), cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions, [left.clone(), right.clone()]);
        assert_eq!(w.panes.len(), 2, "no pane showed it");
    });

    close(&right, cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions, std::slice::from_ref(&left));
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.panes[0].session(), Some(&left));
    });
}

fn center_of(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds().center()
    })
}

/// R89: an Open row dropped on a pane's right quarter opens in a new pane there, focused.
#[gpui_kit::test]
fn drag_open_row_to_right_edge_splits(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for row in &rows {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, false, window, cx)));
    }
    // The second took the only pane: the first is open in none.
    let (first, second) =
        workspace.read_with(cx, |w, _| (w.sessions[0].clone(), w.sessions[1].clone()));
    assert_eq!(pane_session(&workspace, 0, cx), second);

    let from = center_of(("open", 0usize), cx);
    drag_to_pane(from, 0, 0.9, cx);

    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 2);
        assert_eq!(w.panes[0].session(), Some(&second));
        assert_eq!(w.panes[1].session(), Some(&first));
        assert_eq!(w.focused_pane, 1);
    });
}

/// While a row is dragged over a pane, what lights is the place the session will take: the
/// half it opens beside, or the whole pane it replaces; nothing once it leaves.
#[gpui_kit::test]
fn drag_lights_the_place_the_session_takes(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    for row in load_history(&workspace, 2, cx) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&row, false, window, cx)));
    }
    let from = center_of(("open", 0usize), cx);
    let pane = cx.debug_bounds("pane-0").unwrap();
    let none = Modifiers::none();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    let lit = |at: Point<Pixels>, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, MouseButton::Left, none);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("drop-target").map(|el| el.bounds())
        })
    };
    assert_eq!(lit(from + point(px(8.), px(0.)), cx), None);
    let over = |x: f32| point(pane.left() + pane.size.width * x, pane.center().y);
    for (x, left, right) in [(0.1, 0., 0.5), (0.5, 0., 1.), (0.9, 0.5, 1.)] {
        let place = lit(over(x), cx).expect("lit");
        let edge = |x: f32| over(x).x;
        assert!(
            (place.left() - edge(left)).abs() <= px(1.),
            "{x}: {place:?}"
        );
        assert!(
            (place.right() - edge(right)).abs() <= px(1.),
            "{x}: {place:?}"
        );
    }
    assert_eq!(lit(from, cx), None, "off the panes");
    cx.simulate_mouse_up(from, MouseButton::Left, none);
}

/// An Agents card drags like an Open row: dropped on a pane's right quarter, its session
/// opens in a new pane there.
#[gpui_kit::test]
fn drag_agent_card_to_right_edge_splits(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for row in &rows {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, false, window, cx)));
    }
    let (first, second) =
        workspace.read_with(cx, |w, _| (w.sessions[0].clone(), w.sessions[1].clone()));
    assert_eq!(pane_session(&workspace, 0, cx), second);

    click("place-room", cx);
    let from = center_of(("agent-card", 0usize), cx);
    drag_to_pane(from, 0, 0.9, cx);

    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 2);
        assert_eq!(w.panes[0].session(), Some(&second));
        assert_eq!(w.panes[1].session(), Some(&first));
        assert_eq!(w.focused_pane, 1);
    });
}

/// R89: a History row dropped on a pane's center resumes there; the session it replaced
/// stays open, in no pane.
#[gpui_kit::test]
fn history_drop_on_center_keeps_the_replaced_session_open(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let first = pane_session(&workspace, 0, cx);

    click("place-history", cx);
    let from = center_of(("history", 1usize), cx);
    drag_to_pane(from, 0, 0.5, cx);

    let shown = pane_session(&workspace, 0, cx);
    assert_eq!(shown.read_with(cx, |s, _| s.id.clone()), rows[1].id);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.sessions.len(), 2);
        assert!(
            w.sessions.contains(&first),
            "the replaced session stays open"
        );
    });
}

/// R89: a pane's header dropped on another pane's center swaps the two.
#[gpui_kit::test]
fn drag_header_onto_pane_swaps(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for (row, side) in rows.iter().zip([false, true]) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
    }
    let (first, second) = (
        pane_session(&workspace, 0, cx),
        pane_session(&workspace, 1, cx),
    );

    let from = cx.update(|window, cx| {
        window.render_frame(cx);
        let header = window.within(ElementId::View(second.entity_id()));
        header.find("session-title").bounds().center()
    });
    drag_to_pane(from, 0, 0.5, cx);

    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 2);
        assert_eq!(w.panes[0].session(), Some(&second));
        assert_eq!(w.panes[1].session(), Some(&first));
        assert_eq!(w.focused_pane, 0);
    });
}

/// R89: a center drop never replaces an editor with unsaved edits: the session opens beside.
#[gpui_kit::test]
fn center_drop_keeps_an_unsaved_editor(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "a").unwrap();
    let (workspace, cx) = open(cx, history_settings(1));
    let rows = load_history(&workspace, 1, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let session = pane_session(&workspace, 0, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(path, None, window, cx)));
    cx.run_until_parked();
    // The session stays open, in no pane; the editor holds an unsaved tab.
    let editor = workspace.update(cx, |w, _| {
        w.panes.remove(0);
        w.focused_pane = 0;
        match &w.panes[..] {
            [Pane::Editor(editor)] => editor.clone(),
            _ => panic!("the editor pane alone"),
        }
    });
    let tab = editor.read_with(cx, |e, _| e.tabs[0].clone());
    tab.update(cx, |t, _| t.dirty = true);

    let dragged = crate::workspace::DraggedSession {
        title: "Session".into(),
        source: crate::workspace::Dragged::Open(session.clone()),
    };
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.drop_session(&dragged, 0, crate::layout::Zone::Center, window, cx)
        })
    });

    workspace.read_with(cx, |w, _| {
        assert!(matches!(&w.panes[0], Pane::Editor(e) if *e == editor));
        assert_eq!(w.panes.len(), 2);
        assert_eq!(w.panes[1].session(), Some(&session));
        assert_eq!(w.focused_pane, 1);
    });
    assert!(tab.read_with(cx, |t, _| t.dirty), "the edits stay");
}

fn template(name: &str, agent: Option<&str>, prompt: &str) -> wai_settings::Template {
    wai_settings::Template {
        name: name.into(),
        agent: agent.map(Into::into),
        prompt: prompt.into(),
    }
}

#[gpui_kit::test]
fn template_prefills_prompt_without_sending(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, cx| {
        w.templates = vec![template("review", None, "Review this diff\nline 2")];
        cx.notify();
    });
    cx.run_until_parked();

    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.start_template(0, window, cx));
    });
    workspace.read_with(cx, |w, cx| {
        let draft = w.panes[0].draft().unwrap().read(cx);
        assert_eq!(draft.agent, "fake");
        assert_eq!(draft.text(cx), "Review this diff\nline 2");
        assert!(w.sessions.is_empty(), "nothing started");
    });
}

#[gpui_kit::test]
fn template_unknown_agent_is_error(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, _| {
        w.templates = vec![template("review", Some("ghost"), "x")];
    });
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.start_template(0, window, cx));
    });
    workspace.read_with(cx, |w, _| {
        assert!(matches!(
            &w.panes[0],
            Pane::Empty(Some(m)) if m == "Template \"review\" uses unknown agent \"ghost\""
        ));
        assert!(w.sessions.is_empty());
    });
}

#[gpui_kit::test]
fn open_to_side_caps_at_four_panes(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(5));
    let rows = load_history(&workspace, 5, cx);

    let mut panes = Vec::new();
    for row in &rows {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, true, window, cx)));
        panes.push(workspace.read_with(cx, |w, _| w.panes.len()));
    }

    // The empty pane takes the first; at four, the focused pane takes the fifth.
    assert_eq!(panes, [1, 2, 3, 4, 4]);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 5);

    let focused = workspace.read_with(cx, |w, _| w.focused_pane);
    cx.simulate_keystrokes("secondary-alt-right");
    assert_eq!(
        workspace.read_with(cx, |w, _| w.focused_pane),
        (focused + 1) % 4
    );
    cx.simulate_keystrokes("secondary-alt-left secondary-alt-left");
    assert_eq!(
        workspace.read_with(cx, |w, _| w.focused_pane),
        (focused + 3) % 4
    );
    for (key, pane) in [("1", 0), ("4", 3), ("2", 1)] {
        let keys = &format!("secondary-alt-{key}");
        cx.simulate_keystrokes(keys);
        assert_eq!(
            workspace.read_with(cx, |w, _| w.focused_pane),
            pane,
            "{keys}"
        );
    }
}

#[gpui_kit::test]
fn fork_opens_side_pane_with_history(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(3));
    let rows = load_history(&workspace, 3, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));

    click("place-history", cx);
    // A history row's menu offers Fork, and so does an open session's row.
    menu_item(("history", 1usize), "Fork", cx);
    wait_until(cx, "the fork", |cx| {
        workspace.read_with(cx, |w, _| w.panes.len() == 2)
    });
    let session = workspace
        .read_with(cx, |w, _| w.panes[1].session().cloned())
        .expect("the fork opens to the side");
    wait_until(cx, "the replay", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && s.model.items.len() == 2
        })
    });
    session.read_with(cx, |s, _| {
        assert!(s.id.starts_with("fork-"), "{}", s.id);
        assert_eq!(s.model.title.as_deref(), Some("Session 1 (fork)"));
        assert_eq!(
            s.model.items[0],
            ChatItem::User {
                text: "previous prompt".into()
            }
        );
    });
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 2);
        assert_eq!(w.focused_pane, 1);
    });

    // An open session forks too, by its row.
    menu_item(("open", 0usize), "Fork", cx);
    wait_until(cx, "the second fork", |cx| {
        workspace.read_with(cx, |w, _| w.panes.len() == 3)
    });
    let title = workspace.read_with(cx, |w, cx| {
        w.panes[2].session().unwrap().read(cx).model.title.clone()
    });
    assert_eq!(title.as_deref(), Some("Session 0 (fork)"));
}

#[gpui_kit::test]
fn fork_failure_shows_a_notice_and_adds_no_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let cwd = std::env::temp_dir();
    let flags = format!(
        "--fail-fork --sessions 2 --sessions-cwd {}",
        wai_agent::quote(&cwd)
    );
    let (workspace, cx) = open(cx, fake_settings(&flags));
    load_history(&workspace, 2, cx);
    click("place-history", cx);

    menu_item(("history", 0usize), "Fork", cx);
    wait_until(cx, "the notice", |cx| {
        cx.update(|window, cx| !window.notifications(cx).is_empty())
    });
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 1);
        assert!(w.sessions.is_empty());
    });
    let error = AgentError::Protocol("Internal error".into());
    assert_eq!(
        crate::workspace::sessions::fork_failure(&error),
        "Could not fork session: agent protocol error: Internal error"
    );
}

/// Fork loads the copy to replay it, so it needs both capabilities, on the session's agent.
#[gpui_kit::test]
fn fork_needs_fork_and_load_on_the_sessions_agent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let mut settings = fake_settings("");
    let plain = fake_settings("--no-load").agents["fake"].clone();
    settings.agents.insert("plain".into(), plain);
    let (workspace, cx) = open(cx, settings);
    workspace.update(cx, |w, cx| {
        w.registry.update(cx, |r, cx| {
            r.handle("fake", cx);
            r.handle("plain", cx);
        })
    });
    wait_until(cx, "both agents", |cx| {
        workspace.read_with(cx, |w, cx| {
            ["fake", "plain"]
                .iter()
                .all(|a| matches!(w.registry.read(cx).status(a), Some(AgentStatus::Ready(_))))
        })
    });
    workspace.read_with(cx, |w, cx| {
        assert!(w.can_fork("fake", cx));
        assert!(!w.can_fork("plain", cx), "fork without load is hidden");
        assert!(!w.can_fork("unknown", cx));
    });
}

#[gpui_kit::test]
fn registry_reports_auth_required(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--require-auth"));
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());

    start_unwaited(&workspace, cx);

    wait_until(cx, "SignedOut", |cx| {
        registry.read_with(cx, |r, _| r.status("fake") == Some(&AgentStatus::SignedOut))
    });
}

/// claude-agent-acp reports a sign-out when a prompt is sent. After the user signs in, the next
/// session that starts on the same live process must bring the agent back to `Ready`.
#[gpui_kit::test]
fn successful_session_clears_signed_out(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--require-auth-on-prompt"));
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());

    let session = start_now(&workspace, cx).read_with(cx, |s, _| s.id.clone());
    let handle = registry.update(cx, |r, cx| r.handle("fake", cx)).unwrap();
    handle.prompt(session, vec![PromptBlock::Text("hi".into())]);
    wait_until(cx, "SignedOut", |cx| {
        registry.read_with(cx, |r, _| r.status("fake") == Some(&AgentStatus::SignedOut))
    });
    assert_eq!(
        workspace
            .read_with(cx, |w, cx| w.agent_problem(cx))
            .as_deref(),
        Some(
            "fake is not signed in. Open a terminal and run its login (for Claude: claude /login)."
        )
    );

    start_now(&workspace, cx);
    wait_until(cx, "Ready", |cx| {
        registry.read_with(cx, |r, _| {
            matches!(r.status("fake"), Some(AgentStatus::Ready(_)))
        })
    });
    assert_eq!(workspace.read_with(cx, |w, cx| w.agent_problem(cx)), None);
}

/// The process ends ~200 ms after the quit hooks: the agents must be killed by then.
#[cfg(unix)]
#[gpui_kit::test]
fn quit_stops_agents(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("agent.pid");
    let flag = format!("--pid-file '{}'", pid_file.display());
    let (workspace, cx) = open(cx, fake_settings(&flag));
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());
    workspace.update(cx, |w, cx| w.start_agent(cx));
    wait_until(cx, "Ready", |cx| {
        registry.read_with(cx, |r, _| {
            matches!(r.status("fake"), Some(AgentStatus::Ready(_)))
        })
    });
    let pid = std::fs::read_to_string(&pid_file).unwrap();

    // What the platform's quit runs: the quit hooks, then the windows close.
    cx.cx.update(|app| app.shutdown());

    let alive = || {
        std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while alive() {
        assert!(Instant::now() < deadline, "agent {pid} still alive");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The quit hooks have ~200 ms before the process ends: the agents are signalled first,
/// so a shell slow to die (this one ignores SIGHUP, which costs portable-pty 200 ms) cannot
/// hold their kill back.
#[cfg(unix)]
#[gpui_kit::test]
fn quit_signals_agents_before_the_terminal(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("agent.pid");
    let flag = format!("--pid-file '{}'", pid_file.display());
    let (workspace, cx) = open(cx, fake_settings(&flag));
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());
    workspace.update(cx, |w, cx| w.start_agent(cx));
    wait_until(cx, "Ready", |cx| {
        registry.read_with(cx, |r, _| {
            matches!(r.status("fake"), Some(AgentStatus::Ready(_)))
        })
    });
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    // The shell ignores SIGHUP, so the terminal's stop holds it ~200 ms before the kill. It
    // marks the agent's death, which it sees only while it still runs: before that stop.
    let seen = dir.path().join("agent-dead");
    cx.simulate_keystrokes("ctrl-`");
    cx.simulate_input(&format!(
        "trap '' HUP; printf wai-%s watching; while kill -0 {} 2>/dev/null; do :; done; : > '{}'",
        pid.trim(),
        seen.display()
    ));
    cx.simulate_keystrokes("enter");
    let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().unwrap());
    wait_until(cx, "the watch", |cx| {
        terminal.read_with(cx, |t, _| {
            t.grid().rows.iter().any(|row| {
                let text: String = row.iter().map(|run| run.text.as_str()).collect();
                text.contains("wai-watching")
            })
        })
    });

    cx.cx.update(|app| app.shutdown());

    assert!(seen.exists(), "the terminal stopped before the agent died");
}

/// R41: each agent numbers its requests from 1, so a resolution reaches only the sessions of
/// the agent it came from. Agents `a` and `b` each ask request #1 (`flag`); `a`'s cancels.
fn resolution_stays_with_its_agent(flag: &str, cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agents are real processes
    let mut settings = fake_settings(flag);
    let fake = settings.agents.remove("fake").unwrap();
    settings.agents = [("a".into(), fake.clone()), ("b".into(), fake)].into();
    settings.default_agent = Some("a".into());
    let (workspace, cx) = open(cx, settings);
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());
    let mut sessions = Vec::new();
    for agent in ["a", "b"] {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.start_session(agent.into(), None, false, None, window, cx)
            })
        });
        let find = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.sessions
                    .iter()
                    .find(|s| s.read(cx).agent == agent)
                    .cloned()
            })
        };
        wait_until(cx, "the session", |cx| find(cx).is_some());
        let session = find(cx).unwrap();
        let id = session.read_with(cx, |s, _| s.id.clone());
        let handle = registry.update(cx, |r, cx| r.handle(agent, cx)).unwrap();
        handle.prompt(id, vec![PromptBlock::Text("go".into())]);
        sessions.push(session);
    }
    let request = |ix: usize, cx: &mut VisualTestContext| {
        sessions[ix].read_with(cx, |s, _| {
            (s.model.waiting.iter().chain(&s.model.items)).find_map(|item| match item {
                ChatItem::Permission { request, answered } => Some((request.id, answered.clone())),
                ChatItem::Question { request, answered } => Some((request.id, answered.clone())),
                _ => None,
            })
        })
    };
    wait_until(cx, "both requests", |cx| {
        request(0, cx).is_some() && request(1, cx).is_some()
    });
    assert_eq!(request(0, cx), Some((1, None)));
    assert_eq!(request(1, cx), Some((1, None)));

    let (a, id) = sessions[0].read_with(cx, |s, _| (s.agent.clone(), s.id.clone()));
    let handle = registry.update(cx, |r, cx| r.handle(&a, cx)).unwrap();
    handle.cancel(id);
    wait_until(cx, "a's request resolved", |cx| {
        request(0, cx).is_some_and(|(_, answered)| answered.is_some())
    });

    assert_eq!(request(1, cx), Some((1, None)), "b's request still waits");
    let state = sessions[1].read_with(cx, |s, _| s.model.state.clone());
    assert_eq!(state, TurnState::NeedsYou);
}

#[gpui_kit::test]
fn permission_resolution_stays_with_its_agent(cx: &mut TestAppContext) {
    resolution_stays_with_its_agent("--ask-permission", cx);
}

#[gpui_kit::test]
fn question_resolution_stays_with_its_agent(cx: &mut TestAppContext) {
    resolution_stays_with_its_agent("--ask-question", cx);
}

/// An extension's prompt to a session not loaded yet loads it, then sends after the replay;
/// until then its transcript reads as an error (a reader keeps its place).
#[gpui_kit::test]
fn extension_prompt_loads_an_unloaded_session(cx: &mut TestAppContext) {
    let (workspace, cx) = launch_one_on_screen(cx);
    let read = |w: &Workspace, cx: &gpui_kit::App| w.read_session("fake", "def", None, None, cx);
    assert!(workspace.read_with(cx, read).is_err());

    let prompt = wai_ext::ExtEvent::Prompt {
        agent: "fake".into(),
        session: "def".into(),
        text: "hi".into(),
    };
    let pet = wai_ext::ExtId::new("pet").unwrap();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.session_call(pet, prompt, window, cx)));

    let off = workspace.read_with(cx, |w, cx| w.session("fake", "def", cx).unwrap());
    wait_until(cx, "the answer", |cx| {
        off.read_with(cx, |s, _| matches!(s.model.items.last(), Some(ChatItem::Agent { text }) if text == "Hello from fake agent"))
    });
    let users: Vec<_> = off.read_with(cx, |s, _| {
        (s.model.items.iter())
            .filter_map(|i| match i {
                ChatItem::User { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    });
    assert_eq!(users, ["previous prompt", "hi"]);
    assert!(workspace.read_with(cx, read).is_ok());
}

fn reload(session: &Entity<ChatSession>, long: bool, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        session.update(cx, |s, cx| {
            s.long_context = long;
            s.load(false, window, cx)
        })
    });
}

#[gpui_kit::test]
fn long_session_loads_with_meta(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--echo-meta"));
    let session = start_now(&workspace, cx);
    let id = session.read_with(cx, |s, _| s.id.clone());
    workspace.update(cx, |w, _| w.long_context.insert(id));
    reload(&session, true, cx);
    let reply = meta_reply(&session, cx);
    assert!(reply.starts_with(r#"meta:{"claudeCode""#), "{reply}");
    assert!(reply.contains(ONE_MILLION), "{reply}");
}

#[gpui_kit::test]
fn short_session_loads_without_meta(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--echo-meta"));
    let session = start_now(&workspace, cx);
    reload(&session, false, cx);
    assert_eq!(meta_reply(&session, cx), "meta:");
}

#[gpui_kit::test]
fn fork_inherits_long_context(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = format!(
        "--echo-meta --sessions 1 --sessions-cwd {}",
        wai_agent::quote(std::env::temp_dir())
    );
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let rows = load_history(&workspace, 1, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let source = pane_session(&workspace, 0, cx);
    source.update(cx, |s, cx| {
        s.long_context = true;
        cx.emit(ChatEvent::ContextChanged);
    });
    assert!(workspace.read_with(cx, |w, _| w.long_context.contains(&rows[0].id)));

    let (id, cwd) = (rows[0].id.clone(), rows[0].cwd.clone());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.fork("fake".into(), id, None, cwd, window, cx))
    });
    wait_until(cx, "the fork", |cx| {
        workspace.read_with(cx, |w, _| w.panes.len() == 2)
    });
    let fork = pane_session(&workspace, 1, cx);
    let fork_id = fork.read_with(cx, |s, _| s.id.clone());
    assert!(workspace.read_with(cx, |w, _| w.long_context.contains(&fork_id)));
    assert!(fork.read_with(cx, |s, _| s.long_context));
    assert!(meta_reply(&fork, cx).contains(ONE_MILLION));
}

/// API 1.11: a background start takes no pane, not even its extension's last one.
#[gpui_kit::test]
fn extension_background_open_takes_no_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let ext = wai_ext::ExtId::new("opener").unwrap();
    let start = |background: bool, cx: &mut VisualTestContext| {
        let n = workspace.read_with(cx, |w, _| w.sessions.len());
        let by = Some((ext.clone(), None, background));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.start_session("fake".into(), None, false, by, window, cx)
            })
        });
        wait_until(cx, "their session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == n + 1)
        });
        workspace.read_with(cx, |w, _| w.sessions[n].clone())
    };
    let panes = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            w.panes
                .iter()
                .map(|p| p.session().cloned())
                .collect::<Vec<_>>()
        })
    };

    let first = start(false, cx);
    let before = panes(cx);
    assert!(before.contains(&Some(first)));
    let second = start(true, cx);
    let after = panes(cx);
    assert_eq!(after, before);
    assert!(!after.contains(&Some(second)));
}

#[gpui_kit::test]
fn open_row_close_asks_while_its_session_works(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    let session = start_now(&workspace, cx);
    work(&session, cx);

    click_close(cx);
    assert!(asked(cx));
    cx.update(|window, _| window.find_by_label("This session is still working"));
    click("cancel", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);

    click_close(cx);
    click("confirm", cx);
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
}

/// LIFE-50: archiving a working session asks in the Archive words.
#[gpui_kit::test]
fn inbox_archiving_a_working_session_asks(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    let session = start_now(&workspace, cx);
    work(&session, cx);

    workspace.update_in(cx, |w, window, cx| w.close_session(&session, window, cx));
    cx.run_until_parked();
    assert!(asked(cx));
    cx.update(|window, _| {
        window.find_by_label("This session is still working");
        window.find_by_label("Archiving it stops its turn. Archive it anyway?");
        assert_eq!(window.find("confirm").label(), Some("Archive"));
    });
    click("cancel", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);
    workspace.update_in(cx, |w, window, cx| w.close_session(&session, window, cx));
    click("confirm", cx);
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
}

#[gpui_kit::test]
fn idle_session_row_close_does_not_ask(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    start_now(&workspace, cx);

    click_close(cx);
    assert!(!asked(cx));
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
}

#[test]
fn claude_command_quotes_the_folder_and_id() {
    assert_eq!(
        crate::workspace::claude_command(Path::new("/tmp/it's here"), "abc", true, None),
        r"cd '/tmp/it'\''s here' && claude --resume 'abc'"
    );
    let config = Some(Path::new("/c/abc.json"));
    assert_eq!(
        crate::workspace::claude_command(Path::new("/tmp"), "abc", false, config),
        "cd '/tmp' && claude --session-id 'abc' --mcp-config '/c/abc.json'"
    );
}

/// The terminal's Claude Code gets the chat's servers, in a file only the user reads.
#[test]
fn the_mcp_config_holds_the_servers_privately() {
    let dir = tempfile::tempdir().unwrap();
    let servers = [wai_agent::McpServer {
        name: "browser".into(),
        command: "npx".into(),
        args: vec!["--cdp-endpoint".into(), "ws://127.0.0.1:1/t".into()],
        env: vec![("KEY".into(), "v".into())],
    }];
    let path =
        crate::workspace::write_mcp_config(&dir.path().join("mcp"), "a/../b", &servers).unwrap();
    assert_eq!(path, dir.path().join("mcp").join("ab.json"));
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"mcpServers": {"browser": {
            "command": "npx",
            "args": ["--cdp-endpoint", "ws://127.0.0.1:1/t"],
            "env": {"KEY": "v"},
        }}})
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&dir.path().join("mcp")), 0o700);
    }
}

fn closes_file(dir: &Path) -> (PathBuf, String) {
    let file = dir.join("closed");
    let flag = format!("--close-file {}", wai_agent::quote(&file));
    (file, flag)
}

fn closed(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|s| s.contains("fake-1"))
}

#[gpui_kit::test]
fn ending_a_session_closes_it_in_the_agent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (file, flag) = closes_file(dir.path());
    let (workspace, cx) = open(cx, fake_settings(&flag));
    start_now(&workspace, cx);

    click_close(cx);
    wait_until(cx, "the close", |_| closed(&file));
}

#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn continue_in_terminal_keeps_the_session_and_runs_the_resume(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let dir = tempfile::tempdir().unwrap();
    let (file, flag) = closes_file(dir.path());
    let (workspace, cx) = fake_claude(cx, &flag);
    let session = start_now(&workspace, cx);
    said_hi(&session, cx);

    menu_item(("open", 0usize), "Continue in terminal", cx);

    workspace.read_with(cx, |w, _| {
        assert!(w.sessions == [session.clone()]);
        assert_eq!(w.panes[w.focused_pane].session(), Some(&session));
        assert!(!w.terminal_visible && w.terminals.is_empty());
    });
    wait_until(cx, "the close", |_| closed(&file));
    // `cat` writes the line back only once Enter sent it.
    wait_until(cx, "the command, run", |cx| {
        terminal_lines(&session, "claude --resume 'fake-1'", cx) == 2
    });
}

#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn the_header_and_the_pane_switch_a_conversation_back_and_forth(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = fake_claude(cx, "");
    let session = start_now(&workspace, cx);
    // No transcript yet: nothing for `claude --resume` to open.
    let offers = |id: &'static str, there: &'static str, cx: &mut VisualTestContext| {
        click(id, cx);
        let offers = cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find_by_label(there).is_some(), "no menu");
            window.try_find_by_label("Continue in terminal").is_some()
        });
        cx.simulate_keystrokes("escape");
        offers
    };
    assert!(!offers("session-menu", "Rename…", cx));
    assert!(session.update(cx, |s, cx| s.send_text("hi", cx)));
    wait_until(cx, "the turn", |cx| {
        session.read_with(cx, |s, _| !s.model.items.is_empty() && !s.busy())
    });
    let pane = workspace.read_with(cx, |w, _| w.focused_pane);

    assert!(
        !offers("plus", "Attach files", cx),
        "it left the message box"
    );
    assert!(offers("session-menu", "Rename…", cx));
    menu_item("session-header", "Continue in terminal", cx);
    wait_until(cx, "the resume", |cx| {
        terminal_lines(&session, "claude --resume 'fake-1'", cx) > 0
    });

    cx.update(|window, cx| {
        window.render_frame(cx);
        let header = window.find("session-header").bounds();
        let to_chat = window.find("terminal-to-chat").bounds();
        assert!(header.bottom() <= to_chat.top(), "the header stays");
    });
    let bound = session.read_with(cx, |s, _| s.bound);
    click("terminal-to-chat", cx);
    wait_until(cx, "the chat, loaded", |cx| {
        session.read_with(cx, |s, _| {
            !s.in_terminal()
                && s.bound != bound
                && *s.status() == TurnState::Idle
                && !s.model.items.is_empty()
        })
    });
    workspace.read_with(cx, |w, _| {
        assert!(w.sessions == [session.clone()]);
        assert_eq!(w.panes[pane].session(), Some(&session));
        assert!(!w.terminal_visible);
    });
}

/// ⌘W in the pane's terminal hides the pane; Claude keeps running and the bottom panel's
/// shells stay.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn closing_the_terminal_pane_keeps_claude_running(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = fake_claude(cx, "");
    let session = start_now(&workspace, cx);
    said_hi(&session, cx);
    cx.dispatch_action(crate::app::NewTerminal);
    menu_item(("open", 0usize), "Continue in terminal", cx);
    let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());
    cx.update(|window, cx| {
        session.update(cx, |s, cx| s.focus(window, cx));
        window.render_frame(cx);
    });

    cx.simulate_keystrokes("secondary-w");

    workspace.read_with(cx, |w, _| {
        assert!(w.sessions == [session.clone()]);
        assert!(w.panes.iter().all(|p| p.session() != Some(&session)));
        assert_eq!(w.terminals.len(), 1);
    });
    assert!(terminal.read_with(cx, |t, _| t.has_shell()));

    click(("open", 0usize), cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.panes.iter().any(|p| p.session() == Some(&session)));
    });
    assert!(session.read_with(cx, |s, _| s.in_terminal()));
}

/// The row's × ends the shell, and Claude with it, without asking.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn closing_a_session_in_the_terminal_ends_its_shell(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = fake_claude(cx, "");
    let session = start_now(&workspace, cx);
    said_hi(&session, cx);
    menu_item(("open", 0usize), "Continue in terminal", cx);
    let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());

    click_close(cx);

    assert!(!asked(cx));
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    assert!(!terminal.read_with(cx, |t, _| t.has_shell()));
}

#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn continuing_in_the_terminal_again_keeps_the_running_one(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = fake_claude(cx, "");
    let session = start_now(&workspace, cx);
    said_hi(&session, cx);
    menu_item(("open", 0usize), "Continue in terminal", cx);
    let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());

    workspace.update_in(cx, |w, window, cx| {
        w.continue_in_terminal(&session, window, cx)
    });

    let now = session.read_with(cx, |s, _| s.terminal_view().cloned());
    assert_eq!(now, Some(terminal.clone()));
    assert!(terminal.read_with(cx, |t, _| t.has_shell()));
}

#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn back_to_the_terminal_while_the_chat_waits_skips_its_load(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = fake_claude(cx, "");
    let session = start_now(&workspace, cx);
    said_hi(&session, cx);
    menu_item(("open", 0usize), "Continue in terminal", cx);

    workspace.update_in(cx, |w, window, cx| {
        w.continue_in_chat(&session, window, cx);
        w.continue_in_terminal(&session, window, cx);
    });
    let until = Instant::now() + Duration::from_secs(1);
    wait_until(cx, "the chat's wait", |_| Instant::now() > until);

    session.read_with(cx, |s, _| {
        assert!(s.in_terminal());
        let loaded = (s.model.items.iter())
            .any(|i| matches!(i, ChatItem::User { text } if text == "previous prompt"));
        assert!(!loaded, "the chat loaded under the terminal");
    });
}

/// `conversation.new_sessions = "terminal"`: a new Claude Code session opens in the terminal
/// under a new id, and no draft; a prompt to fill in still gets a draft.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn a_new_session_opens_in_the_terminal_when_chosen(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = fake_claude(cx, "");
    workspace.update(cx, |w, _| {
        w.settings.conversation.new_sessions = wai_settings::NewSessions::Terminal
    });

    workspace.update_in(cx, |w, window, cx| {
        w.new_session(&crate::app::NewSession, window, cx)
    });

    let session = pane_session(&workspace, 0, cx);
    let id = session.read_with(cx, |s, _| s.id.clone());
    assert!(uuid::Uuid::parse_str(&id).is_ok(), "{id}");
    assert!(session.read_with(cx, |s, _| s.in_terminal()));
    workspace.read_with(cx, |w, _| {
        assert!(w.drafts.is_empty() && w.sessions == [session.clone()])
    });
    // `cat` writes the line back only once Enter sent it.
    wait_until(cx, "the start", |cx| {
        terminal_lines(&session, "claude --session-id", cx) == 2
    });

    workspace.update_in(cx, |w, window, cx| {
        w.open_draft("claude".into(), Some("hi".into()), window, cx)
    });
    workspace.read_with(cx, |w, _| assert_eq!(w.drafts.len(), 1));
}

#[gpui_kit::test]
fn continue_in_terminal_is_only_for_claude(cx: &mut TestAppContext) {
    use gpui_kit::test::TestQueryExt as _;
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    start_now(&workspace, cx);

    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("open", 0usize)).bounds().center()
    });
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find_by_label("Continue in terminal").is_none());
        assert!(window.try_find_by_label("Rename…").is_some());
    });
}

fn click_close(cx: &mut VisualTestContext) {
    reveal_card(0usize, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("open-close", 0usize), cx);
    });
    cx.run_until_parked();
}

/// What the workspace broadcast to extensions, so far.
fn sent(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<HostEvent> {
    workspace.read_with(cx, |w, cx| w.ext_host.read(cx).sent.borrow().clone())
}

/// Starts a session of `flags`' fake agent and sends `prompt`; returns the session and its id.
fn prompted<'a>(
    flags: &str,
    prompt: &str,
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    String,
    &'a mut VisualTestContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(flags));
    let session = start_now(&workspace, cx);
    assert!(session.update(cx, |s, cx| s.send_text(prompt, cx)));
    let id = session.read_with(cx, |s, _| s.id.clone());
    (workspace, session, id, cx)
}

fn turn_state(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> TurnState {
    session.read_with(cx, |s, _| s.model.state.clone())
}

fn click_now(id: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
}

/// HOST-02: a running turn reaches a `sessions:content` extension as `event/session_update`s;
/// applied in order, they rebuild the session's transcript.
#[gpui_kit::test]
fn remote_turn_streams_session_update(cx: &mut TestAppContext) {
    let words: Vec<String> = (0..10).map(|i| format!("w{i}")).collect();
    let flags = format!(
        "--steps 1 --reply '{}' --chunk-delay-ms 15",
        words.join(" ")
    );
    let (workspace, session, id, cx) = prompted(&flags, "hi", cx);
    let expected = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let items = ext_sessions::transcript(&s.model);
            items
                .into_iter()
                .map(ext_sessions::item_json)
                .collect::<Vec<_>>()
        })
    };
    let mirrored = |cx: &mut VisualTestContext| {
        let mut mirror: Vec<Value> = Vec::new();
        for event in sent(&workspace, cx) {
            let HostEvent::SessionUpdate {
                agent,
                session,
                total,
                items,
            } = event
            else {
                continue;
            };
            assert_eq!((agent.as_str(), session.as_str()), ("fake", id.as_str()));
            mirror.resize(total, Value::Null);
            for (ix, item) in items {
                mirror[ix] = item;
            }
        }
        mirror
    };
    wait_until(cx, "the whole turn mirrored", |cx| {
        turn_state(&session, cx) == TurnState::Idle && mirrored(cx) == expected(cx)
    });
    let mirror = mirrored(cx);
    assert_eq!(mirror[0], json!({"kind": "user", "text": "hi"}));
    assert!(mirror.contains(&json!({"kind": "agent", "text": words.join(" ")})));
    assert!(
        mirror.contains(&json!({"kind": "tool", "title": "Read README.md",
        "tool_kind": "read", "status": "completed"}))
    );
    let updates = sent(&workspace, cx);
    let updates = updates
        .iter()
        .filter(|e| matches!(e, HostEvent::SessionUpdate { .. }));
    assert!(updates.count() > 1, "streamed, not sent once at the end");
}

/// HOST-04: `event/permission_requested` carries the session, the request id, the tool call's
/// title and the options.
#[gpui_kit::test]
fn remote_permission_requested_event(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
    wait_until(cx, "the permission card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    let asked: Vec<_> = (sent(&workspace, cx).into_iter())
        .filter_map(|e| match e {
            HostEvent::PermissionRequested {
                agent,
                session,
                request,
                title,
                options,
            } => Some((agent, session, request, title, options)),
            _ => None,
        })
        .collect();
    let options = json!([
        {"id": "allow-once", "name": "Yes", "kind": "allow_once"},
        {"id": "allow-always", "name": "Yes, always", "kind": "allow_always"},
        {"id": "reject-once", "name": "No", "kind": "reject_once"},
    ]);
    assert_eq!(
        asked,
        [("fake".into(), id, 1, "Write notes.md".into(), options)]
    );
}

/// The `event/permission_resolved`s broadcast so far: `(agent, session, request, option)`.
fn permissions_resolved(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Vec<(String, String, u64, Option<String>)> {
    (sent(workspace, cx).into_iter())
        .filter_map(|e| match e {
            HostEvent::PermissionResolved {
                agent,
                session,
                request,
                option,
            } => Some((agent, session, request, option)),
            _ => None,
        })
        .collect()
}

/// HOST-06: an answer clicked in wai sends `event/permission_resolved` with the option.
#[gpui_kit::test]
fn remote_permission_resolved_event(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
    wait_until(cx, "the permission card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    assert!(permissions_resolved(&workspace, cx).is_empty());
    click_now("perm-allow_once", cx);
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        permissions_resolved(&workspace, cx),
        [("fake".into(), id, 1, Some("allow-once".into()))]
    );
}

/// QST-01: `event/question_requested` carries the message and each field's key, title,
/// description, required flag, kind and choices.
#[gpui_kit::test]
fn remote_question_requested_event(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
    wait_until(cx, "the question card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    let asked: Vec<_> = (sent(&workspace, cx).into_iter())
        .filter_map(|e| match e {
            HostEvent::QuestionRequested {
                agent,
                session,
                request,
                message,
                fields,
            } => Some((agent, session, request, message, fields)),
            _ => None,
        })
        .collect();
    let fields = json!([
        {"key": "color", "title": "Color", "description": null, "required": true,
            "kind": "single", "choices": [
                {"value": "red", "label": "Red", "description": null},
                {"value": "blue", "label": "Blue", "description": null},
            ]},
        {"key": "note", "title": "Note", "description": null, "required": false,
            "kind": "text", "choices": []},
    ]);
    assert_eq!(
        asked,
        [("fake".into(), id, 1, "Pick a color".into(), fields)]
    );
}

/// The `event/question_resolved`s broadcast so far: `(agent, session, request, answer)`.
fn questions_resolved(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Vec<(String, String, u64, String)> {
    (sent(workspace, cx).into_iter())
        .filter_map(|e| match e {
            HostEvent::QuestionResolved {
                agent,
                session,
                request,
                answer,
            } => Some((agent, session, request, answer)),
            _ => None,
        })
        .collect()
}

/// QST-03: a question answered in wai sends `event/question_resolved` with the answer kind.
#[gpui_kit::test]
fn remote_question_resolved_event(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
    wait_until(cx, "the question card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    assert!(questions_resolved(&workspace, cx).is_empty());
    click_now("question-decline", cx);
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        questions_resolved(&workspace, cx),
        [("fake".into(), id, 1, "decline".into())]
    );
}

/// HOST-01: `sessions/read` returns the user's message, the agent's and its tool call (title
/// and status, no output), in order.
#[gpui_kit::test]
fn remote_read_returns_transcript(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--steps 1", "hi", cx);
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
            && session.read_with(cx, |s, _| {
                matches!(s.model.items.last(), Some(ChatItem::Agent { .. }))
            })
    });
    let read = |from, limit, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.read_session("fake", &id, from, limit, cx))
    };
    let (user, thought, tool, agent) = (
        json!({"kind": "user", "text": "hi"}),
        json!({"kind": "thought", "text": "Looking around"}),
        json!({"kind": "tool", "title": "Read README.md", "tool_kind": "read",
            "status": "completed"}),
        json!({"kind": "agent", "text": "Hello from fake agent"}),
    );
    assert_eq!(
        read(None, None, cx),
        Ok(json!({"items": [user, thought, tool, agent], "total": 4}))
    );
    assert_eq!(
        read(Some(1), Some(2), cx),
        Ok(json!({"items": [thought, tool], "total": 4}))
    );
    assert!(
        !read(None, None, cx)
            .unwrap()
            .to_string()
            .contains("step 0 output")
    );
}

/// HOST-03: a session that is not open is an error naming it.
#[gpui_kit::test]
fn remote_read_unknown_session_errors(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    let id = session.read_with(cx, |s, _| s.id.clone());
    let read = |agent: &str, session: &str, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.read_session(agent, session, None, None, cx))
    };
    assert!(read("fake", &id, cx).is_ok());
    assert_eq!(
        read("fake", "nope", cx),
        Err("No open session fake nope".into())
    );
    assert_eq!(
        read("other", &id, cx),
        Err(format!("No open session other {id}"))
    );
}

/// HOST-08: `sessions/cancel` stops a running turn as wai's Stop does: it ends `cancelled`.
#[gpui_kit::test]
fn remote_cancel_ends_turn_cancelled(cx: &mut TestAppContext) {
    let words: Vec<String> = (0..40).map(|i| format!("w{i}")).collect();
    let flags = format!("--reply '{}' --chunk-delay-ms 50", words.join(" "));
    let (workspace, session, id, cx) = prompted(&flags, "go", cx);
    assert_eq!(turn_state(&session, cx), TurnState::Working);
    let cancel = |session: &str, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.cancel_session("fake", session, cx))
    };
    assert_eq!(cancel("nope", cx), Err("No open session fake nope".into()));
    assert_eq!(cancel(&id, cx), Ok(Value::Null));
    wait_until(cx, "the cancelled turn", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    let ended: Vec<_> = (sent(&workspace, cx).into_iter())
        .filter_map(|e| match e {
            HostEvent::TurnEnded {
                agent,
                session,
                reason,
            } => Some((agent, session, reason)),
            _ => None,
        })
        .collect();
    assert_eq!(ended, [("fake".into(), id, "cancelled".into())]);
    let last = session.read_with(cx, |s, _| s.model.items.last().cloned());
    assert!(
        matches!(&last, Some(ChatItem::Notice { text, .. }) if text == "Cancelled"),
        "{last:?}"
    );
}

/// The closed permission or question card's `answered`, once there is one.
fn answered(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
    session.read_with(cx, |s, _| {
        s.model.items.iter().rev().find_map(|item| match item {
            ChatItem::Permission { answered, .. } | ChatItem::Question { answered, .. } => {
                answered.clone()
            }
            _ => None,
        })
    })
}

fn last_agent(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
    session.read_with(cx, |s, _| {
        s.model.items.iter().rev().find_map(|item| match item {
            ChatItem::Agent { text } => Some(text.clone()),
            _ => None,
        })
    })
}

/// `permission/answer` on `request` of the fake agent's session `id`.
fn answer_permission(
    workspace: &Entity<Workspace>,
    id: &str,
    request: u64,
    option: &str,
    cx: &mut VisualTestContext,
) -> Result<Value, String> {
    workspace.update(cx, |w, cx| {
        w.answer_permission("fake", id, request, option, cx)
    })
}

/// `question/answer` on `request` of the fake agent's session `id`.
fn answer_question(
    workspace: &Entity<Workspace>,
    id: &str,
    request: u64,
    answer: &str,
    values: Option<Value>,
    cx: &mut VisualTestContext,
) -> Result<Value, String> {
    let values = values.map(|v| v.as_object().unwrap().clone());
    workspace.update(cx, |w, cx| {
        w.answer_question("fake", id, request, answer, values, cx)
    })
}

/// HOST-05/06: `permission/answer` answers the agent with the option, closes wai's card as
/// answered and sends `event/permission_resolved` with it.
#[gpui_kit::test]
fn remote_permission_answer_reaches_agent(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
    wait_until(cx, "the permission card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    assert_eq!(
        answer_permission(&workspace, &id, 1, "allow", cx),
        Err("No option allow in request 1".into())
    );
    assert_eq!(
        answer_permission(&workspace, "nope", 1, "allow-always", cx),
        Err("No open session fake nope".into())
    );
    assert_eq!(turn_state(&session, cx), TurnState::NeedsYou, "still waits");

    assert_eq!(
        answer_permission(&workspace, &id, 1, "allow-always", cx),
        Ok(Value::Null)
    );
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        last_agent(&session, cx).as_deref(),
        Some("chose:allow-always")
    );
    assert_eq!(answered(&session, cx).as_deref(), Some("Yes, always"));
    assert!(session.read_with(cx, |s, _| s.model.waiting.is_empty()));
    assert_eq!(
        permissions_resolved(&workspace, cx),
        [("fake".into(), id, 1, Some("allow-always".into()))]
    );
}

/// HOST-07: a request already answered, or never asked, is an error; the agent keeps the
/// first answer.
#[gpui_kit::test]
fn remote_permission_answer_twice_errors(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-permission", "edit", cx);
    wait_until(cx, "the permission card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    let stale = Err("Request 1 is already answered or unknown".to_string());
    assert_eq!(
        answer_permission(&workspace, &id, 9, "allow-once", cx),
        Err("Request 9 is already answered or unknown".into())
    );
    click_now("perm-reject_once", cx);
    assert_eq!(
        answer_permission(&workspace, &id, 1, "allow-once", cx),
        stale
    );
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        answer_permission(&workspace, &id, 1, "allow-once", cx),
        stale
    );
    assert_eq!(
        last_agent(&session, cx).as_deref(),
        Some("chose:reject-once")
    );
    assert_eq!(answered(&session, cx).as_deref(), Some("No"));
    assert_eq!(
        permissions_resolved(&workspace, cx),
        [("fake".into(), id, 1, Some("reject-once".into()))]
    );
}

/// QST-02/03: `question/answer` with `accept` and values, `decline` or `cancel` reaches the
/// agent, closes wai's card as answered and sends `event/question_resolved`.
#[gpui_kit::test]
fn remote_question_answer_reaches_agent(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
    let cases = [
        ("accept", Some(json!({"color": "blue", "note": "hi"}))),
        ("decline", None),
        ("cancel", None),
    ];
    let replies = [
        r#"answered:{"color":"blue","note":"hi"}"#,
        "answered:declined",
        "answered:cancelled",
    ];
    let closed = ["Answered: Blue, hi", "Declined", "Cancelled"];
    for (k, (answer, values)) in cases.into_iter().enumerate() {
        let request = k as u64 + 1;
        if k > 0 {
            assert!(session.update(cx, |s, cx| s.send_text("again", cx)));
        }
        wait_until(cx, "the question card", |cx| {
            turn_state(&session, cx) == TurnState::NeedsYou
        });
        assert_eq!(
            answer_question(&workspace, &id, request, answer, values, cx),
            Ok(Value::Null)
        );
        wait_until(cx, "the answer", |cx| {
            turn_state(&session, cx) == TurnState::Idle
        });
        assert_eq!(last_agent(&session, cx).as_deref(), Some(replies[k]));
        assert_eq!(answered(&session, cx).as_deref(), Some(closed[k]));
    }
    assert_eq!(
        questions_resolved(&workspace, cx),
        [
            ("fake".into(), id.clone(), 1, "accept".into()),
            ("fake".into(), id.clone(), 2, "decline".into()),
            ("fake".into(), id, 3, "cancel".into()),
        ]
    );
}

/// QST-04: a question already answered, or never asked, is an error and changes nothing.
#[gpui_kit::test]
fn remote_question_answer_twice_errors(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
    wait_until(cx, "the question card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    let red = Some(json!({"color": "red"}));
    assert_eq!(
        answer_question(&workspace, &id, 9, "accept", red.clone(), cx),
        Err("Request 9 is already answered or unknown".into())
    );
    assert_eq!(
        answer_question(&workspace, &id, 1, "accept", red, cx),
        Ok(Value::Null)
    );
    let stale = Err("Request 1 is already answered or unknown".to_string());
    let blue = Some(json!({"color": "blue"}));
    assert_eq!(
        answer_question(&workspace, &id, 1, "accept", blue, cx),
        stale
    );
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        answer_question(&workspace, &id, 1, "decline", None, cx),
        stale
    );
    assert_eq!(
        last_agent(&session, cx).as_deref(),
        Some(r#"answered:{"color":"red"}"#)
    );
    assert_eq!(answered(&session, cx).as_deref(), Some("Answered: Red"));
    assert_eq!(
        questions_resolved(&workspace, cx),
        [("fake".into(), id, 1, "accept".into())]
    );
}

/// QST-05: an `accept` missing a required field, or with a value outside its kind or choices,
/// is an error naming the field, and the question still waits.
#[gpui_kit::test]
fn remote_question_answer_invalid_stays_pending(cx: &mut TestAppContext) {
    let (workspace, session, id, cx) = prompted("--ask-question", "ask", cx);
    wait_until(cx, "the question card", |cx| {
        turn_state(&session, cx) == TurnState::NeedsYou
    });
    let cases = [
        ("accept", None, "Field color: a value is required"),
        (
            "accept",
            Some(json!({"note": "hi"})),
            "Field color: a value is required",
        ),
        (
            "accept",
            Some(json!({"color": "green"})),
            "Field color: not one of its choices",
        ),
        (
            "accept",
            Some(json!({"color": "red", "note": 5})),
            "Field note: not text",
        ),
        (
            "maybe",
            None,
            "Unknown answer maybe: use accept, decline or cancel",
        ),
    ];
    for (answer, values, error) in cases {
        assert_eq!(
            answer_question(&workspace, &id, 1, answer, values, cx),
            Err(error.into())
        );
    }
    cx.run_until_parked();
    assert_eq!(turn_state(&session, cx), TurnState::NeedsYou);
    assert!(session.read_with(cx, |s, _| s.model.waiting_question(1).is_some()));
    assert!(questions_resolved(&workspace, cx).is_empty());
    // Still answerable.
    let blue = Some(json!({"color": "blue"}));
    assert_eq!(
        answer_question(&workspace, &id, 1, "accept", blue, cx),
        Ok(Value::Null)
    );
    wait_until(cx, "the answer", |cx| {
        turn_state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        last_agent(&session, cx).as_deref(),
        Some(r#"answered:{"color":"blue"}"#)
    );
}

/// LIFE-51: a session ended while Done, resumed from History, opens Active.
#[gpui_kit::test]
fn inbox_a_resumed_history_session_is_active(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(1));
    let rows = load_history(&workspace, 1, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let session = pane_session(&workspace, 0, cx);
    session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&session, window, cx)));
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 0);

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    assert_eq!(lifecycle_of(&workspace, &rows[0].id, cx), Lifecycle::Active);
}

/// LIFE-16: ⌘E marks the focused pane's session, and only that one.
#[gpui_kit::test]
fn inbox_cmd_e_marks_the_focused_session_done(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
    assert_eq!(lifecycle_of(&workspace, "abc", cx), Lifecycle::Active);
}

/// LIFE-23: a working session, or one that waits on an approval or a question, ignores ⌘E.
#[gpui_kit::test]
fn inbox_cmd_e_is_ignored_while_working_or_waiting(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let session = pane_session(&workspace, 1, cx);
    for state in [TurnState::Working, TurnState::NeedsYou] {
        session.update(cx, |s, _| s.model.state = state.clone());
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(
            lifecycle_of(&workspace, "def", cx),
            Lifecycle::Active,
            "{state:?}"
        );
    }
    // An error is not a wait: it can be put away.
    session.update(cx, |s, _| s.model.state = TurnState::Error("exited".into()));
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
}

/// LIFE-24: ⌘E on a Done session makes it Active.
#[gpui_kit::test]
fn inbox_cmd_e_makes_a_done_session_active(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
}

/// Lets `secs` of the toast list's 50 ms clock pass.
fn pass(secs: u64, cx: &mut VisualTestContext) {
    pass_ms(secs * 1000, cx)
}

/// LIFE-17: the toast names the session, says a message reactivates it, and offers Undo.
#[gpui_kit::test]
fn inbox_marking_done_shows_the_undo_toast(cx: &mut TestAppContext) {
    let (_workspace, cx) = marked_done(cx);
    assert_eq!(
        label("toast-words", cx).as_deref(),
        Some("Marked as done: Login fix. A new message makes it active again.")
    );
    assert!(toast_shows("undo", cx));
}

/// A question opens on Cancel: Return alone never destroys anything.
#[gpui_kit::test]
fn a_question_opens_on_cancel(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            let title = "Sure?".to_string();
            w.confirm(
                title,
                "It goes.",
                "Discard",
                |w, _, _| w.list_folded = true,
                window,
                cx,
            )
        })
    });
    assert_eq!(label("confirm-heading", cx).as_deref(), Some("Sure?"));
    cx.simulate_keystrokes("enter");
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(!workspace.read_with(cx, |w, _| w.list_folded));
}

/// LIFE-18: Undo puts back what the session was, a snooze with its same wake time.
#[gpui_kit::test]
fn inbox_undo_restores_the_previous_lifecycle(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let parked = Lifecycle::Snoozed {
        until: unix_now() + 7200,
        at: unix_now() - 60,
    };
    let session = pane_session(&workspace, 1, cx);
    session.update(cx, |s, cx| s.set_lifecycle(parked, cx));
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Done);
    pass(1, cx);
    click("undo", cx);
    assert_eq!(lifecycle_of(&workspace, "def", cx), parked);
}

/// LIFE-19: Undo after the lifecycle changed again leaves the session as it is.
#[gpui_kit::test]
fn inbox_a_stale_undo_does_nothing(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let parked = Lifecycle::Snoozed {
        until: unix_now() + 7200,
        at: unix_now() - 60,
    };
    let session = pane_session(&workspace, 1, cx);
    session.update(cx, |s, cx| s.set_lifecycle(parked, cx));
    cx.simulate_keystrokes("secondary-e");
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
    pass(1, cx);
    click("undo", cx);
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
}

/// LIFE-20: the toast closes itself 5 s after it appears.
#[gpui_kit::test]
fn inbox_the_undo_toast_closes_after_5s(cx: &mut TestAppContext) {
    let (_workspace, cx) = marked_done(cx);
    pass_ms(4900, cx);
    assert!(toast_shows("undo", cx), "still there at 4.9 s");
    pass_ms(800, cx);
    assert!(
        !toast_shows("undo", cx),
        "gone at 5.7 s, after its 200 ms exit"
    );
}

/// LIFE-11: a snoozed session whose time has passed is active within a minute; one whose
/// time is ahead stays snoozed.
#[gpui_kit::test]
fn inbox_a_passed_wake_time_wakes_within_a_minute(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let ahead = Lifecycle::Snoozed {
        until: unix_now() + 7200,
        at: unix_now(),
    };
    let passed = Lifecycle::Snoozed {
        until: unix_now() - 5,
        at: unix_now() - 600,
    };
    pane_session(&workspace, 0, cx).update(cx, |s, cx| s.set_lifecycle(passed, cx));
    pane_session(&workspace, 1, cx).update(cx, |s, cx| s.set_lifecycle(ahead, cx));
    pass(60, cx);
    assert_eq!(lifecycle_of(&workspace, "abc", cx), Lifecycle::Active);
    assert_eq!(lifecycle_of(&workspace, "def", cx), ahead);
}

/// LIFE-12: snoozing a snoozed session again keeps only the new time.
#[gpui_kit::test]
fn inbox_snoozing_again_replaces_the_time(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let session = pane_session(&workspace, 1, cx);
    let first = unix_now() + 3600;
    let second = unix_now() + 86400;
    workspace.update(cx, |w, cx| w.snooze(&session, first, cx));
    workspace.update(cx, |w, cx| w.snooze(&session, second, cx));
    match lifecycle_of(&workspace, "def", cx) {
        Lifecycle::Snoozed { until, .. } => assert_eq!(until, second),
        other => panic!("expected a snooze, got {other:?}"),
    }
}

fn custom_snooze_open(
    workspace: &Entity<Workspace>,
    id: &str,
    ahead: Option<chrono::Duration>,
    cx: &mut VisualTestContext,
) {
    let session = workspace.read_with(cx, |w, cx| w.session("fake", id, cx).unwrap());
    workspace.update_in(cx, |w, window, cx| match ahead {
        None => w.custom_snooze(&session, window, cx),
        Some(d) => w.custom_snooze_from(&session, chrono::Local::now() + d, window, cx),
    });
    cx.run_until_parked();
}

fn custom_dialog_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find("custom-snooze-title".to_string()).is_some()
    })
}

fn snooze_disabled(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("custom-snooze-apply").disabled() == Some(true)
    })
}

/// LIFE-73: Custom… opens a date-and-time field reading tomorrow 9:00, with Snooze ready.
#[gpui_kit::test]
fn inbox_custom_snooze_opens_prefilled(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    custom_snooze_open(&workspace, "def", None, cx);
    assert!(custom_dialog_open(cx));
    let tomorrow = (chrono::Local::now().date_naive() + chrono::Duration::days(1))
        .format("%Y-%m-%d 09:00")
        .to_string();
    assert_eq!(label("custom-snooze-moment", cx), Some(tomorrow));
    assert!(!snooze_disabled(cx));
}

/// LIFE-74: a moment under a minute ahead leaves Snooze disabled, and clicking it does nothing.
#[gpui_kit::test]
fn inbox_custom_snooze_disables_a_moment_under_a_minute(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    custom_snooze_open(&workspace, "def", Some(chrono::Duration::seconds(30)), cx);
    assert!(snooze_disabled(cx));
    click("custom-snooze-apply", cx);
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
    assert!(custom_dialog_open(cx), "the dialog stays open");
}

/// LIFE-75: Snooze snoozes the session until the moment and closes the dialog.
#[gpui_kit::test]
fn inbox_custom_snooze_applies_the_moment(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let start = chrono::Local::now() + chrono::Duration::hours(2);
    custom_snooze_open(&workspace, "def", Some(chrono::Duration::hours(2)), cx);
    assert!(!snooze_disabled(cx));
    click("custom-snooze-apply", cx);
    match lifecycle_of(&workspace, "def", cx) {
        Lifecycle::Snoozed { until, .. } => {
            // The field keeps minutes: the moment is the start, cut to its minute.
            assert!((start.timestamp() - 59..=start.timestamp()).contains(&until));
        }
        other => panic!("expected a snooze, got {other:?}"),
    }
    assert!(!custom_dialog_open(cx));
}

/// LIFE-76: Cancel and Escape close the dialog and leave the lifecycle as it was.
#[gpui_kit::test]
fn inbox_custom_snooze_cancel_keeps_the_lifecycle(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    custom_snooze_open(&workspace, "def", None, cx);
    click("custom-snooze-cancel", cx);
    assert!(!custom_dialog_open(cx));
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);

    custom_snooze_open(&workspace, "def", None, cx);
    assert!(custom_dialog_open(cx));
    cx.simulate_keystrokes("escape");
    assert!(!custom_dialog_open(cx));
    assert_eq!(lifecycle_of(&workspace, "def", cx), Lifecycle::Active);
}

/// The `event/session_state` events sent for session `id`: `(lifecycle, snoozed_until)`.
fn lifecycle_events(
    workspace: &Entity<Workspace>,
    id: &str,
    cx: &mut VisualTestContext,
) -> Vec<(String, Option<i64>)> {
    sent(workspace, cx)
        .into_iter()
        .filter_map(|e| match e {
            HostEvent::SessionState {
                session,
                lifecycle,
                snoozed_until,
                ..
            } if session == id => Some((lifecycle, snoozed_until)),
            _ => None,
        })
        .collect()
}

/// LIFE-78: each lifecycle change sends `event/session_state` for that session, with the
/// new lifecycle and, only while snoozed, the wake time.
#[gpui_kit::test]
fn inbox_a_lifecycle_change_reaches_extensions(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let session = pane_session(&workspace, 1, cx);
    let until = unix_now() + 3600;
    workspace.update(cx, |w, cx| w.snooze(&session, until, cx));
    assert_eq!(
        lifecycle_events(&workspace, "def", cx).last(),
        Some(&("snoozed".to_string(), Some(until)))
    );
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(
        lifecycle_events(&workspace, "def", cx).last(),
        Some(&("done".to_string(), None))
    );
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(
        lifecycle_events(&workspace, "def", cx).last(),
        Some(&("active".to_string(), None))
    );
    // The untouched session never reports anything but active.
    assert!(
        (lifecycle_events(&workspace, "abc", cx).iter())
            .all(|e| *e == ("active".to_string(), None))
    );
}

/// LIFE-79: each `sessions/list` entry carries `lifecycle` and, while snoozed, `snoozed_until`.
#[gpui_kit::test]
fn inbox_sessions_list_carries_lifecycle(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let session = pane_session(&workspace, 1, cx);
    let until = unix_now() + 3600;
    workspace.update(cx, |w, cx| w.snooze(&session, until, cx));
    let listed = workspace.read_with(cx, |w, cx| w.listed_sessions(cx));
    let entry = |id: &str| {
        listed
            .iter()
            .find(|e| e["session"] == id)
            .unwrap_or_else(|| panic!("{id} is listed"))
            .clone()
    };
    assert_eq!(entry("def")["lifecycle"], "snoozed");
    assert_eq!(entry("def")["snoozed_until"], until);
    assert_eq!(entry("abc")["lifecycle"], "active");
    assert!(entry("abc").get("snoozed_until").is_none());
    cx.simulate_keystrokes("secondary-e");
    let listed = workspace.read_with(cx, |w, cx| w.listed_sessions(cx));
    let done = listed.iter().find(|e| e["session"] == "def").unwrap();
    assert_eq!(done["lifecycle"], "done");
    assert!(done.get("snoozed_until").is_none());
}

/// A session in the linked worktree `.worktrees/dock-dark` of a throwaway repository whose
/// project file holds `config` (a `[worktree]` table): (workspace, session, main, worktree).
#[cfg(unix)]
fn archiving_in<'a>(
    cx: &'a mut TestAppContext,
    config: &str,
    tmp: &Path,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    PathBuf,
    PathBuf,
    &'a mut VisualTestContext,
) {
    use crate::git::tests::{git, repo_with};
    cx.executor().allow_parking();
    let main = repo_with(&tmp.join("repo"), &[]);
    git(
        &main,
        &[
            "worktree",
            "add",
            ".worktrees/dock-dark",
            "-b",
            "wai/dock-dark",
        ],
    );
    std::fs::create_dir_all(main.join(".wai")).unwrap();
    std::fs::write(main.join(".wai/settings.toml"), config).unwrap();
    let wt = wai_settings::canonical(&main.join(".worktrees/dock-dark"));
    let state = tmp.join("state.json");
    AppState::default().save(&state).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(state));
    let command = fake_settings("").agents["fake"].command.clone();
    std::fs::write(
        tmp.join("settings.toml"),
        format!("default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{command}\'\'\'\n"),
    )
    .unwrap();
    workspace.update(cx, |w, _| w.user_dir = tmp.to_path_buf());
    let folder = wt.clone();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
    let session = start_now(&workspace, cx);
    wait_until(cx, "the session's repository", |cx| {
        session.read_with(cx, |s, _| s.head.is_some())
    });
    let main = session.read_with(cx, |s, _| s.head.as_ref().unwrap().folder.clone());
    (workspace, session, main, wt, cx)
}

#[cfg(unix)]
fn approve_in(
    workspace: &Entity<Workspace>,
    main: &Path,
    command: &str,
    cx: &mut VisualTestContext,
) {
    workspace.update(cx, |w, cx| w.approve_script(main, command, cx));
}

#[cfg(unix)]
fn close_in(
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_session(session, window, cx)));
}

#[cfg(unix)]
const ARCHIVE: &str =
    "[worktree]\non_archive = \"touch \\\"$WAI_ROOT_PATH/ran\\\"\"\nremove_on_archive = true\n";

#[cfg(unix)]
#[gpui_kit::test]
fn wt_archive_runs_the_script_then_removes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (workspace, session, main, wt, cx) = archiving_in(cx, ARCHIVE, tmp.path());
    workspace.update(cx, |w, cx| {
        w.record_worktree(
            wt.clone(),
            wai_settings::WorktreeRecord {
                from: "main".into(),
                copied: None,
                setup: None,
            },
            cx,
        );
    });
    approve_in(&workspace, &main, "touch \"$WAI_ROOT_PATH/ran\"", cx);
    close_in(&workspace, &session, cx);
    wait_until(cx, "the worktree to go", |_| !wt.exists());
    assert!(main.join("ran").exists());
    wait_until(cx, "the record to go", |cx| {
        workspace.read_with(cx, |w, _| w.worktree_records.is_empty())
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_archive_waits_for_the_last_session(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (workspace, first, main, wt, cx) = archiving_in(cx, ARCHIVE, tmp.path());
    let second = start_now(&workspace, cx);
    wait_until(cx, "the second repository", |cx| {
        second.read_with(cx, |s, _| s.head.is_some())
    });
    approve_in(&workspace, &main, "touch \"$WAI_ROOT_PATH/ran\"", cx);
    close_in(&workspace, &first, cx);
    idle(cx);
    assert!(wt.exists() && !main.join("ran").exists());
    close_in(&workspace, &second, cx);
    wait_until(cx, "the worktree to go", |_| !wt.exists());
    assert!(main.join("ran").exists());
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_clear_runs_no_script(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (workspace, session, main, wt, cx) = archiving_in(cx, ARCHIVE, tmp.path());
    approve_in(&workspace, &main, "touch \"$WAI_ROOT_PATH/ran\"", cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.clear_session(&session, window, cx)));
    idle(cx);
    assert!(wt.exists() && !main.join("ran").exists());
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_archive_leaves_at_once_and_runs_in_the_background(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let slow = "sleep 1; touch \"$WAI_ROOT_PATH/ran\"";
    let config = format!("[worktree]\non_archive = '{slow}'\nremove_on_archive = true\n");
    let (workspace, session, main, wt, cx) = archiving_in(cx, &config, tmp.path());
    approve_in(&workspace, &main, slow, cx);
    close_in(&workspace, &session, cx);
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    assert!(!main.join("ran").exists() && wt.exists());
    wait_until(cx, "the script", |_| main.join("ran").exists());
    wait_until(cx, "the worktree to go", |_| !wt.exists());
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_failed_archive_script_shows_a_toast_and_keeps(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let config = "[worktree]\non_archive = \"exit 3\"\nremove_on_archive = true\n";
    let (workspace, session, main, wt, cx) = archiving_in(cx, config, tmp.path());
    approve_in(&workspace, &main, "exit 3", cx);
    close_in(&workspace, &session, cx);
    wait_until(cx, "the toast", |cx| label("toast-words", cx).is_some());
    let said = label("toast-words", cx).unwrap();
    assert!(
        said.contains("Archive script failed in dock-dark"),
        "{said}"
    );
    assert!(said.contains("Exited with code 3"), "{said}");
    idle(cx);
    assert!(wt.exists());
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_archive_with_a_bad_project_file_shows_a_toast(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let config = "[worktree\nremove_on_archive = ";
    let (workspace, session, _main, wt, cx) = archiving_in(cx, config, tmp.path());
    close_in(&workspace, &session, cx);
    wait_until(cx, "the toast", |cx| label("toast-words", cx).is_some());
    let said = label("toast-words", cx).unwrap();
    assert!(said.contains("Could not read settings"), "{said}");
    assert!(said.contains(".wai/settings.toml"), "{said}");
    idle(cx);
    assert!(wt.exists(), "nothing ran, nothing was removed");
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_archive_keeps_a_dirty_or_outside_worktree(cx: &mut TestAppContext) {
    use crate::git::tests::git;
    let tmp = tempfile::tempdir().unwrap();
    let config = "[worktree]\nremove_on_archive = true\n";
    let (workspace, session, main, wt, cx) = archiving_in(cx, config, tmp.path());
    // Uncommitted work stays.
    std::fs::write(wt.join("wip.txt"), "x").unwrap();
    close_in(&workspace, &session, cx);
    idle(cx);
    assert!(wt.exists());
    // So does a worktree outside `.worktrees/`.
    let outside = tmp.path().join("outside");
    git(
        &main,
        &[
            "worktree",
            "add",
            outside.to_str().unwrap(),
            "-b",
            "wai/outside",
        ],
    );
    let outside = wai_settings::canonical(&outside);
    let folder = outside.clone();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
    let second = start_now(&workspace, cx);
    wait_until(cx, "the repository", |cx| {
        second.read_with(cx, |s, _| s.head.is_some())
    });
    close_in(&workspace, &second, cx);
    idle(cx);
    assert!(outside.exists());
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_unapproved_archive_script_asks(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let touch = |name: &str| format!("touch \"$WAI_ROOT_PATH/{name}\"");
    let write = |main: &Path, name: &str, remove: bool| {
        let config = format!(
            "[worktree]\non_archive = '{}'\nremove_on_archive = {remove}\n",
            touch(name)
        );
        std::fs::write(main.join(".wai/settings.toml"), config).unwrap();
    };
    let (workspace, session, main, wt, cx) = archiving_in(
        cx,
        &format!("[worktree]\non_archive = '{}'\n", touch("once")),
        tmp.path(),
    );
    // Asks, in these words, with the command in a block.
    close_in(&workspace, &session, cx);
    assert_eq!(
        label("archive-title", cx).as_deref(),
        Some("Run this project's archive script?")
    );
    assert_eq!(
        label("archive-body", cx).as_deref(),
        Some("The repository asks wai to run this when a session's worktree is archived.")
    );
    assert_eq!(label("archive-command", cx).unwrap(), touch("once"));
    for button in ["archive-dont-run", "archive-always", "archive-run-once"] {
        assert!(label(button, cx).is_some(), "{button}");
    }
    // Run Once runs and records nothing.
    click("archive-run-once", cx);
    wait_until(cx, "the script", |_| main.join("once").exists());
    assert!(!workspace.read_with(cx, |w, _| w.script_approved(&main, &touch("once"))));
    // Always approves the command and runs it.
    write(&main, "always", false);
    let again = start_now(&workspace, cx);
    wait_until(cx, "the repository", |cx| {
        again.read_with(cx, |s, _| s.head.is_some())
    });
    close_in(&workspace, &again, cx);
    click("archive-always", cx);
    wait_until(cx, "the script", |_| main.join("always").exists());
    assert!(workspace.read_with(cx, |w, _| w.script_approved(&main, &touch("always"))));
    // Don't Run runs nothing, yet the worktree still goes.
    write(&main, "never", true);
    let last = start_now(&workspace, cx);
    wait_until(cx, "the repository", |cx| {
        last.read_with(cx, |s, _| s.head.is_some())
    });
    close_in(&workspace, &last, cx);
    click("archive-dont-run", cx);
    wait_until(cx, "the worktree to go", |_| !wt.exists());
    assert!(!main.join("never").exists());
}

/// R-15: how many times the sidebar planned its rows, after a first pass that lets the
/// session settle. The count is of this test's thread.
#[cfg(unix)]
fn plans(cx: &mut VisualTestContext) -> usize {
    idle(cx);
    crate::sidebar::LINE_PLANS.with(|n| n.get())
}

#[cfg(unix)]
fn subagent(id: &str, title: &str, state: wai_agent::SubagentState) -> SessionEvent {
    SessionEvent::Subagent(wai_agent::SubagentPatch {
        id: id.into(),
        title: Some(title.into()),
        state: Some(state),
        ..Default::default()
    })
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_a_chunk_does_not_rebuild_the_sidebar(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    session.update(cx, |s, cx| {
        s.set_rows_open(true, false, cx);
        s.handle_event(&subagent("a", "A", wai_agent::SubagentState::Running), cx)
    });
    let before = plans(cx);
    assert!(before > 0, "the sidebar planned its rows");
    session.update(cx, |s, cx| {
        for i in 0..20 {
            let said = SessionEvent::SubagentSaid {
                id: "a".into(),
                thought: i % 2 == 0,
                text: format!("word {i}"),
            };
            s.handle_event(&said, cx);
        }
        let call = wai_agent::ToolCallView {
            id: "t".into(),
            title: "Grep x".into(),
            kind: "search".into(),
            status: wai_agent::ToolStatus::InProgress,
            content: vec![],
            locations: vec![],
            subagent: Some("a".into()),
        };
        s.handle_event(&SessionEvent::ToolCall(call), cx);
    });
    assert_eq!(plans(cx), before, "20 chunks and a tool call plan nothing");
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_structure_changes_rebuild_once(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::{Done, Running};
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    session.update(cx, |s, cx| s.set_rows_open(true, false, cx));
    let seen = std::cell::Cell::new(plans(cx));
    let once = |what: &str, cx: &mut VisualTestContext| {
        let now = plans(cx);
        assert_eq!(now, seen.get() + 1, "{what}: one rebuild");
        seen.set(now);
    };
    let send = |ev: SessionEvent, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| s.handle_event(&ev, cx));
    };
    send(subagent("a", "A", Running), cx);
    once("added", cx);
    send(subagent("a", "Renamed", Running), cx);
    once("renamed", cx);
    send(subagent("b", "B", Running), cx);
    once("a second one added", cx);
    cx.executor().advance_clock(Duration::from_secs(60));
    // Both went idle: each timer sends its own event, and the rows are planned once for the pair.
    let now = plans(cx);
    assert!(
        now > seen.get() && now <= seen.get() + 2,
        "idle: {} -> {now}",
        seen.get()
    );
    seen.set(now);
    send(subagent("a", "Renamed", Done), cx);
    once("state changed", cx);
}
