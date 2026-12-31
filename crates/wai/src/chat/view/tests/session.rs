//! A session's life: loading, restarting, its state and clock, its snooze and its terminal.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use wai_agent::StopReason;

use super::super::{spin_angle, tick_period, until_next_tick};
use super::{last_agent_text, send, start_session, state, typed};
#[cfg(unix)]
use super::{shows, turn};
use crate::agents::RegistryEvent;
use crate::chat::model::{ChatItem, TurnState};
use crate::chat::{ChatEvent, ChatSession};
use crate::lifecycle::Lifecycle;
#[cfg(unix)]
use crate::workspace::Workspace;
use crate::workspace::tests::{
    click, fake_settings, history_settings, live, load_history, open, reveal_card, wait_until,
};

/// The agent replays a loaded session before `load_session` returns, so the session must
/// be routed by then.
#[gpui_kit::test]
fn history_row_resumes_with_replay(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(3));
    let rows = load_history(&workspace, 3, cx);

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let session = workspace
        .read_with(cx, |w, _| w.panes[0].session().cloned())
        .expect("the focused pane shows it");

    wait_until(cx, "the replay", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && s.model.items.len() == 2
        })
    });
    session.read_with(cx, |s, _| {
        assert_eq!(s.id, "session-0");
        assert_eq!(s.model.title.as_deref(), Some("Session 0"));
        assert_eq!(
            s.model.items,
            [
                ChatItem::User {
                    text: "previous prompt".into()
                },
                ChatItem::Agent {
                    text: "previous answer".into()
                },
            ]
        );
    });

    // Clicked again, it shows the open session instead of loading a second copy.
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);
}

#[test]
fn working_mark_turns_15_degrees_a_tick() {
    let deg = |ms| {
        let angle = spin_angle(Duration::from_millis(ms));
        angle.0.to_degrees().round()
    };
    assert_eq!([0, 125, 250, 375, 3000].map(deg), [0., 15., 30., 45., 0.]);
}

#[test]
fn tick_period_follows_the_state() {
    assert_eq!(
        tick_period(&TurnState::Working),
        Some(Duration::from_millis(125))
    );
    assert_eq!(
        tick_period(&TurnState::NeedsYou),
        Some(Duration::from_secs(1))
    );
    assert_eq!(tick_period(&TurnState::Idle), None);
    assert_eq!(tick_period(&TurnState::Error(String::new())), None);
}

/// The clock switches period with the state and keeps the turn's start.
#[gpui_kit::test]
fn clock_follows_the_state_and_keeps_its_start(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let step = |state: TurnState, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| {
            s.model.state = state;
            s.sync_clock(cx);
            s.turn.as_ref().map(|(at, period, _)| (*at, *period))
        })
    };
    let (at, period) = step(TurnState::Working, cx).unwrap();
    assert_eq!(period, Duration::from_millis(125));
    let (waiting_at, period) = step(TurnState::NeedsYou, cx).unwrap();
    assert_eq!((waiting_at, period), (at, Duration::from_secs(1)));
    let (again_at, period) = step(TurnState::Working, cx).unwrap();
    assert_eq!((again_at, period), (at, Duration::from_millis(125)));
    assert!(step(TurnState::Idle, cx).is_none());
}

#[test]
fn ticks_align_to_the_period() {
    let p = Duration::from_millis(125);
    let wait = |ms| until_next_tick(p, Duration::from_millis(ms));
    assert_eq!(wait(0), p);
    assert_eq!(wait(100), Duration::from_millis(25));
    assert_eq!(wait(125), p);
}

#[gpui_kit::test]
fn since_follows_the_state(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = live(cx, fake_settings("--steps 1 --chunk-delay-ms 300"), None);
    let session = start_session(&workspace, cx);
    assert!(session.read_with(cx, |s, _| s.since.is_none()));
    send("go", cx);
    wait_until(cx, "the turn", |cx| {
        session.read_with(cx, |s, _| s.since.is_some())
    });
    let working = session.read_with(cx, |s, _| s.since).unwrap();
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    assert!(session.read_with(cx, |s, _| s.since).unwrap() > working);
}

/// A session that lands after ⌘N must not pull the caret out of the pane the user is in.
#[gpui_kit::test]
fn landing_session_keeps_focus_on_focused_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(1));
    let rows = load_history(&workspace, 1, cx);

    // Pane 0 prepares a session; meanwhile a history row opens to the side and takes focus.
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.start_session("fake".into(), None, false, None, window, cx)
        })
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], true, window, cx)));
    let side = workspace.read_with(cx, |w, _| w.panes[1].session().cloned().unwrap());

    wait_until(cx, "the new session", |cx| {
        workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
    });
    let landed = workspace.read_with(cx, |w, _| w.panes[0].session().cloned().unwrap());
    cx.simulate_input("typed");

    assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 1);
    assert_eq!(typed(&side, cx), "typed");
    assert_eq!(typed(&landed, cx), "");
}

/// R12: the Open row's × on a session waiting for a permission ends it and drops its pane,
/// and the agent's turn ends instead of waiting for an answer nobody can give.
#[gpui_kit::test]
fn close_drops_session_and_pane_and_ends_its_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let cwd = std::env::temp_dir();
    let flags = format!(
        "--ask-permission --sessions 1 --sessions-cwd {}",
        wai_agent::quote(&cwd)
    );
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let rows = load_history(&workspace, 1, cx);
    let first = start_session(&workspace, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], true, window, cx)));
    let side = workspace.read_with(cx, |w, _| w.panes[1].session().cloned().unwrap());
    wait_until(cx, "the replay", |cx| state(&side, cx) == TurnState::Idle);

    let registry = workspace.read_with(cx, |w, _| w.registry.clone());
    let ended = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, cx| {
        let ended = ended.clone();
        cx.subscribe(&registry, move |_, event, _| {
            if let RegistryEvent::TurnEnded {
                session, reason, ..
            } = event
            {
                ended.borrow_mut().push((session.clone(), reason.clone()));
            }
        })
        .detach();
    });

    send("edit", cx); // into the focused side pane
    wait_until(cx, "the permission card", |cx| {
        state(&side, cx) == TurnState::NeedsYou
    });
    reveal_card(1usize, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("open-close", 1usize), cx);
    });
    click("confirm", cx);

    workspace.read_with(cx, |w, _| {
        assert!(
            w.sessions == [first.clone()],
            "only the first session stays open"
        );
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.focused_pane, 0);
        assert!(w.panes[0].session() == Some(&first));
    });
    wait_until(cx, "the closed session's turn to end", |_| {
        ended
            .borrow()
            .contains(&("session-0".into(), StopReason::Cancelled))
    });
}

#[gpui_kit::test]
fn restart_reloads_session_after_crash(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--crash-after 1"));
    let session = start_session(&workspace, cx);

    send("hi", cx);
    wait_until(cx, "the error", |cx| {
        matches!(state(&session, cx), TurnState::Error(_))
    });
    cx.update(|window, cx| window.click("restart", cx));

    // A new process replays the conversation into the emptied list.
    wait_until(cx, "the replay", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let items = session.read_with(cx, |s, _| s.model.items.clone());
    assert_eq!(
        items,
        [
            ChatItem::User {
                text: "previous prompt".into()
            },
            ChatItem::Agent {
                text: "previous answer".into()
            },
        ]
    );
}

/// `a` loses its process (killed once it has replied); a new process starts `b` with the same id.
#[cfg(unix)]
fn two_sessions_one_id(
    cx: &mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    Entity<ChatSession>,
    &mut VisualTestContext,
    tempfile::TempDir,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let flag = format!("--pid-file '{}'", dir.path().join("agent.pid").display());
    let (workspace, cx) = open(cx, fake_settings(&flag));
    let a = start_session(&workspace, cx);
    a.update(cx, |s, cx| s.send_text("hi", cx));
    wait_until(cx, "a's reply", |cx| {
        last_agent_text(&a, cx).as_deref() == Some("Hello from fake agent")
    });
    let pid = std::fs::read_to_string(dir.path().join("agent.pid")).unwrap();
    // a process this test spawned
    std::process::Command::new("kill")
        .arg(pid.trim())
        .status()
        .unwrap();
    wait_until(cx, "the crash", |cx| {
        matches!(state(&a, cx), TurnState::Error(_))
    });
    let b = start_session(&workspace, cx);
    let ids = (
        a.read_with(cx, |s, _| s.id.clone()),
        b.read_with(cx, |s, _| s.id.clone()),
    );
    assert_eq!(ids, ("fake-1".to_string(), "fake-1".to_string()));
    (workspace, a, b, cx, dir)
}

#[cfg(unix)]
fn notices(session: &Entity<ChatSession>, text: &str, cx: &mut VisualTestContext) -> bool {
    session.read_with(cx, |s, _| {
        (s.model.items.iter()).any(|i| matches!(i, ChatItem::Notice { text: t, .. } if t == text))
    })
}

#[cfg(unix)]
#[gpui_kit::test]
fn an_id_the_agent_reuses_goes_to_its_new_session(cx: &mut TestAppContext) {
    let (_workspace, a, b, cx, _dir) = two_sessions_one_id(cx);
    let count = |cx: &mut VisualTestContext| {
        a.read_with(cx, |s, _| {
            (s.model.items.iter())
                .filter(|i| matches!(i, ChatItem::Agent { .. }))
                .count()
        })
    };
    let before = count(cx);
    b.update(cx, |s, cx| s.send_text("go", cx));
    wait_until(cx, "b's reply", |cx| {
        last_agent_text(&b, cx).as_deref() == Some("Hello from fake agent")
    });
    assert_eq!(count(cx), before, "a keeps only its own reply");
    assert!(notices(&a, super::super::REUSED, cx));
}

#[cfg(unix)]
#[gpui_kit::test]
fn restart_takes_a_reused_id_back(cx: &mut TestAppContext) {
    let (_workspace, a, b, cx, _dir) = two_sessions_one_id(cx);
    cx.update(|window, cx| a.update(cx, |s, cx| s.load(false, window, cx)));
    wait_until(cx, "the replay", |cx| state(&a, cx) == TurnState::Idle);
    let replay = [
        ChatItem::User {
            text: "previous prompt".into(),
        },
        ChatItem::Agent {
            text: "previous answer".into(),
        },
    ];
    assert_eq!(a.read_with(cx, |s, _| s.model.items.clone()), replay);
    let b_items = b.read_with(cx, |s, _| s.model.items.clone());
    assert!(replay.iter().all(|i| !b_items.contains(i)));
    assert!(notices(&b, super::super::REUSED, cx));
}

/// The rows of a session's terminal that contain `text`.
#[cfg(unix)]
fn terminal_rows(session: &Entity<ChatSession>, text: &str, cx: &mut VisualTestContext) -> usize {
    let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());
    terminal.read_with(cx, |t, _| {
        (t.grid().rows.iter())
            .filter(|row| {
                let row: String = row.iter().map(|run| run.text.as_str()).collect();
                row.contains(text)
            })
            .count()
    })
}

/// In the terminal the pane draws the terminal and its "Continue in chat", not the chat.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn the_terminal_takes_the_chats_place(cx: &mut TestAppContext) {
    use gpui_kit::test::TestQueryExt as _;

    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    assert!(shows("send", cx));

    session.update(cx, |s, cx| {
        s.open_terminal(Some("/bin/cat".into()), true, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find_by_label("Continue in chat").is_some());
    });
    assert!(!shows("send", cx), "no prompt box");
    // `cat` writes the line back only once Enter sent it.
    wait_until(cx, "the command, run", |cx| {
        terminal_rows(&session, "claude --resume 'fake-1'", cx) == 2
    });
    assert!(session.update(cx, |s, cx| s.in_terminal() && !s.send_text("hi", cx)));
    // A turn the closed chat never finished does not count.
    session.update(cx, |s, _| s.model.state = TurnState::Working);
    session.read_with(cx, |s, _| {
        assert!(!s.busy() && *s.status() == TurnState::Idle)
    });
}

/// Esc goes to the terminal, not to the chat's CancelTurn.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn escape_reaches_the_terminal(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.open_terminal(Some("/bin/cat".into()), true, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        session.update(cx, |s, cx| s.focus(window, cx));
        window.render_frame(cx);
    });

    cx.simulate_keystrokes("escape a enter");
    // The tty echoes Esc as `^[`.
    wait_until(cx, "the keys, in the terminal", |cx| {
        terminal_rows(&session, "^[a", cx) > 0
    });
}

/// The shell exiting asks to go back to the chat; taking the terminal does not.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn an_exited_shell_asks_for_the_chat(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let asked = Rc::new(std::cell::Cell::new(0));
    let seen = asked.clone();
    cx.update(|_, cx| {
        cx.subscribe(&session, move |_, event: &ChatEvent, _| {
            if matches!(event, ChatEvent::ContinueInChat) {
                seen.set(seen.get() + 1);
            }
        })
        .detach()
    });

    session.update(cx, |s, cx| {
        s.open_terminal(Some("/bin/cat".into()), true, cx)
    });
    let terminal = session.read_with(cx, |s, _| s.terminal_view().cloned().unwrap());
    terminal.update(cx, |t, cx| t.type_text("\u{4}", cx)); // EOF ends `cat`
    wait_until(cx, "the ask", |_| asked.get() == 1);

    session.update(cx, |s, cx| {
        s.open_terminal(Some("/bin/cat".into()), true, cx)
    });
    assert!(session.update(cx, |s, cx| s.take_terminal(cx)));
    std::thread::sleep(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(asked.get(), 1);
    assert!(!session.read_with(cx, |s, _| s.in_terminal()));
}

const SNOOZED: Lifecycle = Lifecycle::Snoozed {
    until: i64::MAX / 2,
    at: 1,
};

fn lifecycle(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Lifecycle {
    session.read_with(cx, |s, _| s.model.lifecycle)
}

/// Sends a prompt and sets `l` while the agent still works (its steps are slow), so the
/// request it asks next, or the crash, reaches a session in `l`.
fn park_while_working(session: &Entity<ChatSession>, l: Lifecycle, cx: &mut VisualTestContext) {
    send("go", cx);
    assert_eq!(state(session, cx), TurnState::Working);
    session.update(cx, |s, cx| s.set_lifecycle(l, cx));
    assert_eq!(lifecycle(session, cx), l);
}

const SLOW: &str = "--steps 1 --chunk-delay-ms 400";

#[gpui_kit::test]
fn inbox_an_approval_wakes_a_snooze(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&format!("--ask-permission {SLOW}")));
    let session = start_session(&workspace, cx);
    park_while_working(&session, SNOOZED, cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert_eq!(lifecycle(&session, cx), Lifecycle::Active);
}

#[gpui_kit::test]
fn inbox_a_question_wakes_a_snooze(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&format!("--ask-question {SLOW}")));
    let session = start_session(&workspace, cx);
    park_while_working(&session, SNOOZED, cx);
    wait_until(cx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert_eq!(lifecycle(&session, cx), Lifecycle::Active);
}

#[gpui_kit::test]
fn inbox_an_error_wakes_a_snooze(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--crash-after 1 --chunk-delay-ms 400"));
    let session = start_session(&workspace, cx);
    park_while_working(&session, SNOOZED, cx);
    wait_until(cx, "the error", |cx| {
        matches!(state(&session, cx), TurnState::Error(_))
    });
    assert_eq!(lifecycle(&session, cx), Lifecycle::Active);
}

#[gpui_kit::test]
fn inbox_a_request_makes_done_active(
    cx: &mut TestAppContext,
    qx: &mut TestAppContext,
    ex: &mut TestAppContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&format!("--ask-permission {SLOW}")));
    let session = start_session(&workspace, cx);
    park_while_working(&session, Lifecycle::Done, cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert_eq!(lifecycle(&session, cx), Lifecycle::Active, "approval");

    let (workspace, qx) = open(qx, fake_settings(&format!("--ask-question {SLOW}")));
    let session = start_session(&workspace, qx);
    park_while_working(&session, Lifecycle::Done, qx);
    wait_until(qx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert_eq!(lifecycle(&session, qx), Lifecycle::Active, "question");

    let (workspace, ex) = open(ex, fake_settings("--crash-after 1 --chunk-delay-ms 400"));
    let session = start_session(&workspace, ex);
    park_while_working(&session, Lifecycle::Done, ex);
    wait_until(ex, "the error", |cx| {
        matches!(state(&session, cx), TurnState::Error(_))
    });
    assert_eq!(lifecycle(&session, ex), Lifecycle::Active, "error");
}

#[gpui_kit::test]
fn inbox_opening_keeps_the_snooze(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| s.set_lifecycle(SNOOZED, cx));
    cx.update(|window, cx| session.update(cx, |s, cx| s.load(false, window, cx)));
    assert_eq!(state(&session, cx), TurnState::Working, "the load replays");
    wait_until(cx, "the load", |cx| state(&session, cx) == TurnState::Idle);
    assert_eq!(lifecycle(&session, cx), SNOOZED);
}

#[gpui_kit::test]
fn inbox_a_lifecycle_change_is_emitted(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&format!("--ask-permission {SLOW}")));
    let session = start_session(&workspace, cx);
    let emitted = Rc::new(RefCell::new(0));
    cx.update(|_, cx| {
        let emitted = emitted.clone();
        cx.subscribe(&session, move |_, event: &ChatEvent, _| {
            if matches!(event, ChatEvent::LifecycleChanged) {
                *emitted.borrow_mut() += 1;
            }
        })
        .detach()
    });
    session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    assert_eq!(*emitted.borrow(), 1);
    // The message wakes it (2), the snooze follows (3), and a request wakes it again (4).
    park_while_working(&session, SNOOZED, cx);
    assert_eq!(*emitted.borrow(), 3);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert_eq!(*emitted.borrow(), 4);
}
