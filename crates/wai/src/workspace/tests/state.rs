//! What is saved, and what the next launch restores of it.

use super::*;

/// A draft is never saved: the state has no session for it and a relaunch has none.
#[gpui_kit::test]
fn drafts_are_not_saved(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("x");
    workspace.read_with(cx, |w, cx| w.save_state(cx));
    assert!(AppState::load(&path).open_sessions.is_empty());

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
    launch(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.drafts.is_empty());
        assert!(matches!(w.panes[..], [Pane::Empty(None)]));
    });
}

/// The list comes back folded, saved so or hidden by a wai from before it folded; each change is
/// saved.
#[gpui_kit::test]
fn a_folded_list_is_restored(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        sidebar_hidden: true,
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
    assert!(workspace.read_with(cx, |w, _| w.list_folded));
    let saved = AppState::load(&path);
    assert!(saved.list_folded && !saved.sidebar_hidden);

    cx.simulate_keystrokes("secondary-b");
    assert!(!AppState::load(&path).list_folded);
    workspace.update(cx, |w, cx| {
        w.compact_rows = !w.compact_rows;
        w.save_state(cx);
        cx.notify();
    });
    assert!(AppState::load(&path).compact_rows);
}

#[gpui_kit::test]
fn state_saved_on_new_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    // The config dir does not exist yet on a first run.
    let path = dir.path().join("wai").join("state.json");
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    // Nothing but the built-ins is approved yet: the agent and the shell are asked for.
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }

    start_now(&workspace, cx);

    let state = AppState::load(&path);
    assert_eq!(
        state.open_sessions,
        [OpenSession {
            agent: "fake".into(),
            session_id: "fake-1".into(),
            cwd: canonical(&std::env::temp_dir()),
            pane: 0,
            name: None,
            hidden_by: None,
            terminal: false,
            title: None,
            done: false,
            snoozed_until: None,
            snoozed_at: None,
            review_comments: Vec::new(),
            pr: None,
            opened_by: None,
        }]
    );
    assert_eq!(state.project, Some(canonical(&std::env::temp_dir())));
}

/// Sessions come back into their panes, replayed by `load_session`, without notifying, and
/// the terminal shows again. A session saved in no pane only joins the open list; an agent the
/// settings no longer have drops its session.
#[gpui_kit::test]
fn restore_reopens_sessions(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let sessions = vec![
        saved("fake", "abc", 0),
        saved("ghost", "gone", 1),
        saved("fake", "def", 1),
        saved("fake", "ghi", crate::workspace::MAX_PANES),
    ];
    let state = AppState {
        open_sessions: sessions,
        terminal_visible: true,
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    cx.deactivate_window();

    launch(&workspace, cx);

    let previous = ChatItem::User {
        text: "previous prompt".into(),
    };
    for ix in 0..2 {
        let session = pane_session(&workspace, ix, cx);
        wait_until(cx, "the replay", |cx| {
            session.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && s.model.items.contains(&previous)
            })
        });
    }
    let ids = workspace.read_with(cx, |w, cx| {
        let ids = w
            .panes
            .iter()
            .map(|p| p.session().unwrap().read(cx).id.clone());
        ids.collect::<Vec<_>>()
    });
    assert_eq!(ids, ["abc", "def"]);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 3);
    assert!(workspace.read_with(cx, |w, _| w.terminal_visible && !w.terminals.is_empty()));
    // The ghost's stays for a launch whose settings have its agent.
    let kept = AppState::load(&path).open_sessions;
    let hidden = saved("fake", "ghi", crate::workspace::MAX_PANES);
    let ghost = saved("ghost", "gone", 1);
    assert_eq!(
        kept,
        [
            saved("fake", "abc", 0),
            saved("fake", "def", 1),
            hidden,
            ghost
        ]
    );
    assert_eq!(notify::sent(), []);
}

/// Only the sessions on screen load at launch: one left in the sidebar starts nothing in the
/// agent until it shows (each load runs an agent process; 60 saved sessions froze a Mac).
#[gpui_kit::test]
fn restore_loads_only_sessions_on_screen(cx: &mut TestAppContext) {
    let (workspace, cx) = launch_one_on_screen(cx);

    let shown = pane_session(&workspace, 0, cx);
    wait_until(cx, "the replay", |cx| replayed(&shown, cx));
    let off = workspace.read_with(cx, |w, cx| w.session("fake", "def", cx).unwrap());
    off.read_with(cx, |s, _| {
        assert_eq!(s.model.state, TurnState::Idle);
        assert!(s.model.items.is_empty(), "not loaded");
    });

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(off.clone(), false, window, cx)));
    wait_until(cx, "the replay once shown", |cx| replayed(&off, cx));
}

/// A session hidden by an enabled extension stays hidden after a restart.
#[cfg(unix)]
#[gpui_kit::test]
fn restore_keeps_hidden_sessions_of_an_enabled_opener(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = launch_hidden(Some("opener"), true, "", cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 1);
        assert!(w.is_hidden(&w.sessions[0]));
        assert_eq!(w.visible_sessions().count(), 0);
    });
}

/// Its opener removed meanwhile: nothing could ever show it, so it is visible.
#[cfg(unix)]
#[gpui_kit::test]
fn restore_unhides_sessions_of_a_missing_opener(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = launch_hidden(Some("gone"), false, "", cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 1);
        assert!(!w.is_hidden(&w.sessions[0]));
        assert_eq!(w.visible_sessions().count(), 1);
    });
}

/// Its opener crashed meanwhile: nothing could show it, so it is visible.
#[cfg(unix)]
#[gpui_kit::test]
fn crashed_opener_unhides_its_sessions(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = launch_hidden(Some("opener"), true, "--crash", cx);
    wait_until(cx, "the session shows", |cx| {
        workspace.read_with(cx, |w, _| w.visible_sessions().count() == 1)
    });
}

/// A session of an agent the settings do not have (a broken file at launch, a pending
/// command) is not lost: the state keeps it for a launch that can restore it.
#[gpui_kit::test]
fn unrestored_sessions_stay_in_the_state(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("x", "1", 0)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
    launch(&workspace, cx);
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    assert_eq!(AppState::load(&path).open_sessions, [saved("x", "1", 0)]);
}

#[gpui_kit::test]
fn restored_session_keeps_the_agents_model(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "abc", 0)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let mut settings = fake_settings("--models");
    settings.models.insert("fake".into(), "fake-large".into());
    let (workspace, cx) = open_at(cx, settings, Some(path));
    cx.deactivate_window();
    launch(&workspace, cx);
    let session = pane_session(&workspace, 0, cx);
    wait_until(cx, "the replay", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && !s.model.items.is_empty()
        })
    });
    session.update(cx, |s, cx| s.send_text("which?", cx));
    wait_until(cx, "the reply", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle
                && s.model
                    .items
                    .iter()
                    .any(|i| matches!(i, ChatItem::Agent { text } if text == "model:fake-small"))
        })
    });
}

/// R14: the state keeps no titles; a restored session takes its title from the history.
#[gpui_kit::test]
fn restored_session_takes_history_title(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "session-1", 0)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, history_settings(3), Some(path));

    launch(&workspace, cx);

    let session = pane_session(&workspace, 0, cx);
    wait_until(cx, "the history title", |cx| {
        session.read_with(cx, |s, _| s.model.title.as_deref() == Some("Session 1"))
    });
}

#[gpui_kit::test]
fn restore_failure_shows_notice(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "missing-1", 0)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));

    launch(&workspace, cx);

    let session = pane_session(&workspace, 0, cx);
    let notice = ChatItem::Notice {
        text: "Could not restore session missing-1".into(),
        kind: NoticeKind::Info,
    };
    wait_until(cx, "the notice", |cx| {
        session.read_with(cx, |s, _| s.model.items.contains(&notice))
    });
    assert!(workspace.read_with(cx, |w, _| w.sessions.is_empty()));
    assert_eq!(AppState::load(&path).open_sessions, []);
}

/// A 1M session comes back at 1M, whether restored at launch or reopened from History.
#[gpui_kit::test]
fn restore_sends_meta_for_long_ids(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "abc", 0)],
        long_context: ["abc".to_string()].into(),
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let flags = format!(
        "--echo-meta --sessions 2 --sessions-cwd {}",
        wai_agent::quote(std::env::temp_dir())
    );
    let (workspace, cx) = open_at(cx, fake_settings(&flags), Some(path.clone()));
    launch(&workspace, cx);
    let session = pane_session(&workspace, 0, cx);
    assert!(session.read_with(cx, |s, _| s.long_context));
    assert!(meta_reply(&session, cx).contains(ONE_MILLION));
    assert!(AppState::load(&path).long_context.contains("abc"));

    let rows = load_history(&workspace, 2, cx);
    let row = rows.iter().find(|r| r.id != "abc").unwrap().clone();
    workspace.update(cx, |w, _| w.long_context.insert(row.id.clone()));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&row, true, window, cx)));
    let session = workspace.read_with(cx, |w, cx| w.session("fake", &row.id, cx).unwrap());
    assert!(session.read_with(cx, |s, _| s.long_context));
    assert!(meta_reply(&session, cx).contains(ONE_MILLION));
}

/// A 1M session the agent no longer has keeps its size for a launch that can load it.
#[gpui_kit::test]
fn failed_load_keeps_long_context(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "missing-1", 0)],
        long_context: ["missing-1".to_string()].into(),
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings("--echo-meta"), Some(path.clone()));
    launch(&workspace, cx);
    wait_until(cx, "the failure", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.is_empty())
    });
    assert!(workspace.read_with(cx, |w, _| w.long_context.contains("missing-1")));
    assert!(AppState::load(&path).long_context.contains("missing-1"));
}

#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn a_session_in_the_terminal_is_saved_with_its_title(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    // A state from before approvals: with none, `claude` is not the fake but Claude Code.
    AppState::default().save(&path).unwrap();
    let (workspace, cx) = fake_claude_at(cx, "", Some(path.clone()));
    let session = start_now(&workspace, cx);
    session.update(cx, |s, cx| s.send_text("hello there", cx));
    wait_until(cx, "the reply", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && s.model.items.len() > 1
        })
    });
    let title = session.read_with(cx, |s, _| s.model.shown_title().map(str::to_string));
    assert!(title.is_some());
    menu_item(("open", 0usize), "Continue in terminal", cx);

    let saved = &AppState::load(&path).open_sessions[0];
    assert!(saved.terminal);
    assert_eq!(saved.title, title);
}

#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn a_session_in_the_terminal_comes_back_in_the_terminal(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![
            OpenSession {
                terminal: true,
                title: Some("Fix the build".into()),
                ..saved("claude", "fake-1", 0)
            },
            // A new one in the terminal that never got a message.
            OpenSession {
                terminal: true,
                ..saved("claude", "fake-2", 9)
            },
        ],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = fake_claude_at(cx, "", Some(path));
    let home = dir.path().join("claude");
    std::fs::create_dir_all(home.join("projects/-p")).unwrap();
    std::fs::write(home.join("projects/-p/fake-1.jsonl"), "").unwrap();
    workspace.update(cx, |w, _| w.claude_home = home);

    launch(&workspace, cx);

    let session = pane_session(&workspace, 0, cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 2);
    assert!(session.read_with(cx, |s, _| s.in_terminal()));
    let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());
    assert!(terminal.read_with(cx, |t, _| t.has_shell()));
    wait_until(cx, "the resume", |cx| {
        terminal_lines(&session, "claude --resume 'fake-1'", cx) > 0
    });
    let row = crate::sidebar::tests::label(("open", 0usize), cx);
    assert_eq!(row.as_deref(), Some("Fix the build"));
    // No conversation to resume: Claude Code starts it under its id.
    let new = workspace.read_with(cx, |w, cx| {
        (w.sessions
            .iter()
            .find(|s| s.read(cx).id == "fake-2")
            .cloned())
        .unwrap()
    });
    workspace.update_in(cx, |w, window, cx| w.show(new.clone(), false, window, cx));
    wait_until(cx, "the start", |cx| {
        terminal_lines(&new, "claude --session-id 'fake-2'", cx) > 0
    });
}

/// Restore puts a session back in its pane without moving the workspace to its folder.
#[gpui_kit::test]
fn restore_never_follows_a_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let there = tmp_project("restore");
    let mut away = saved("fake", "abc", 0);
    away.cwd = there.clone();
    let state = AppState {
        open_sessions: vec![away],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));

    launch(&workspace, cx);

    let session = pane_session(&workspace, 0, cx);
    wait_until(cx, "the replay", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::Idle)
    });
    workspace.read_with(cx, |w, cx| {
        assert_eq!(session.read(cx).cwd, there);
        assert_eq!(w.project, canonical(&std::env::temp_dir()));
    });
    std::fs::remove_dir_all(there).ok();
}

fn off_screen(id: &str) -> OpenSession {
    saved("fake", id, 99)
}

/// AT-17: a session keeps the id of the session that opened it across a restart.
#[gpui_kit::test]
fn r06_opener_survives_a_restart(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let child = OpenSession {
        opened_by: Some("parent".into()),
        ..off_screen("child")
    };
    let state = AppState {
        open_sessions: vec![off_screen("parent"), child],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let opener = |workspace: &Entity<Workspace>, id: &str, cx: &mut VisualTestContext| {
        let session = workspace.read_with(cx, |w, cx| w.session("fake", id, cx).unwrap());
        session.read_with(cx, |s, _| s.opened_by.clone())
    };
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    assert_eq!(opener(&workspace, "child", cx), Some("parent".to_string()));
    assert_eq!(opener(&workspace, "parent", cx), None);

    let parent = workspace.read_with(cx, |w, cx| w.session("fake", "parent", cx).unwrap());
    parent.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    let kept = AppState::load(&path).open_sessions;
    let find = |id: &str| kept.iter().find(|s| s.session_id == id).unwrap();
    assert_eq!(find("child").opened_by, Some("parent".to_string()));
    assert_eq!(find("parent").opened_by, None);

    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
    launch(&workspace, cx);
    assert_eq!(opener(&workspace, "child", cx), Some("parent".to_string()));
}

/// LIFE-52: a snoozed session keeps its wake time and snooze moment, a done one stays done,
/// whether the file came from the last launch or from a change made while running.
#[gpui_kit::test]
fn inbox_lifecycle_survives_a_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let (until, at) = (unix_now() + 7200, unix_now() - 60);
    let snoozed = OpenSession {
        snoozed_until: Some(until),
        snoozed_at: Some(at),
        ..off_screen("snoozed")
    };
    let done = OpenSession {
        done: true,
        ..off_screen("done")
    };
    let state = AppState {
        open_sessions: vec![snoozed, done, off_screen("active")],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    let parked = Lifecycle::Snoozed { until, at };
    assert_eq!(lifecycle_of(&workspace, "snoozed", cx), parked);
    assert_eq!(lifecycle_of(&workspace, "done", cx), Lifecycle::Done);
    assert_eq!(lifecycle_of(&workspace, "active", cx), Lifecycle::Active);

    // A change while running reaches the file.
    let active = workspace.read_with(cx, |w, cx| w.session("fake", "active", cx).unwrap());
    active.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    let saved_state = AppState::load(&path).open_sessions;
    let find = |id: &str| saved_state.iter().find(|s| s.session_id == id).unwrap();
    assert_eq!(find("snoozed").snoozed_until, Some(until));
    assert_eq!(find("snoozed").snoozed_at, Some(at));
    assert!(!find("snoozed").done);
    assert!(find("done").done);
    assert!(find("active").done, "the change was saved");

    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
    launch(&workspace, cx);
    assert_eq!(lifecycle_of(&workspace, "snoozed", cx), parked);
    assert_eq!(lifecycle_of(&workspace, "done", cx), Lifecycle::Done);
    assert_eq!(lifecycle_of(&workspace, "active", cx), Lifecycle::Done);
}

/// LIFE-53: a wake time that passed while wai was closed relaunches Active.
#[gpui_kit::test]
fn inbox_a_passed_snooze_relaunches_active(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let lapsed = OpenSession {
        snoozed_until: Some(unix_now() - 5),
        snoozed_at: Some(unix_now() - 3600),
        ..off_screen("lapsed")
    };
    let state = AppState {
        open_sessions: vec![lapsed],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    assert_eq!(lifecycle_of(&workspace, "lapsed", cx), Lifecycle::Active);
    let kept = AppState::load(&path).open_sessions;
    assert_eq!(kept[0].snoozed_until, None);
    assert_eq!(kept[0].snoozed_at, None);
}

/// LIFE-54: a state file written before the lifecycle fields existed restores Active.
#[gpui_kit::test]
fn inbox_an_old_state_file_relaunches_active(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let old = r#"{"open_sessions":[{"agent":"fake","session_id":"old","cwd":"/tmp","pane":99}]}"#;
    std::fs::write(&path, old).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
    launch(&workspace, cx);
    assert_eq!(lifecycle_of(&workspace, "old", cx), Lifecycle::Active);
}

/// Saved tool state (`open_tool`, `column_tool`, `beside`, `tool_wide`) round-trips and restores,
/// and a legacy `terminal_visible: true` state opens the terminal again.
#[gpui_kit::test]
fn tool_state_and_legacy_terminal_restore(cx: &mut TestAppContext, legacy: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_tool: Some("wai.files".into()),
        column_tool: Some("wai.agents-toggle".into()),
        beside: [("wai.agents-toggle".into(), true)].into(),
        tool_wide: true,
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
    cx.simulate_resize(size(px(1512.), px(982.)));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert!(cx.debug_bounds("tool-column").is_some());
    assert_eq!(cx.debug_bounds("tool-panel").unwrap().size.width, px(720.));
    assert!(AppState::load(&path).tool_wide);

    legacy.executor().allow_parking();
    let old_path = dir.path().join("old.json");
    std::fs::write(&old_path, r#"{"terminal_visible":true}"#).unwrap();
    let (workspace, cx) = open_at(legacy, Settings::default(), Some(old_path));
    cx.simulate_resize(size(px(1512.), px(982.)));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |w, cx| {
        w.tool_form(crate::tools::Tool::Terminal, cx).is_some()
    }));
    assert!(cx.debug_bounds("tool-panel").is_some());
}
