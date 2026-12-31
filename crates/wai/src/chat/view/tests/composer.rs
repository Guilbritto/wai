//! The message box: its bar, chips, status line, queue, attachments, mentions and commands.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    ElementId, Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    TestAppContext, VisualTestContext, point, px, size,
};
use wai_agent::{
    ChoiceKind, Location, SessionEvent, StopReason, SubagentState, ToolCallView, ToolStatus,
};
use wai_settings::{AppState, OpenSession, ReviewComment, Settings};

use super::{
    THREE, ask, click_edits, last_agent_text, leave, patch, send, shows, slow_reply, snooze_for,
    start_session, state, typed, user_texts,
};
use crate::agents::AgentStatus;
use crate::chat::input::{Message, SessionFacts, insert_files};
use crate::chat::model::{ChatItem, NoticeKind, TurnState};
use crate::chat::{ChatEvent, ChatSession, PromptTyping};
use crate::git::tests::{git, repo_with, submodule_worktree};
use crate::lifecycle::Lifecycle;
use crate::workspace::tests::{
    ONE_MILLION, fake_live, fake_settings, launch, meta_reply, open, open_at, wait_until,
};
use crate::workspace::{Pane, Workspace};

/// All the agent's text, every message joined.
fn agent_texts(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
    session.read_with(cx, |s, _| {
        (s.model.items.iter())
            .filter_map(|item| match item {
                ChatItem::Agent { text } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    })
}

/// Where the session works and with whom, as its header says it.
fn facts(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> SessionFacts {
    session.read_with(cx, |s, _| s.session_facts())
}

#[gpui_kit::test]
fn sending_clears_the_typing_signal(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(1, 0)));
    let session = start_session(&workspace, cx);
    let owner = session.entity_id();
    cx.update(|_, cx| {
        cx.set_global(crate::chat::PromptSlots {
            owner: Some(owner),
            inside: None,
            side: None,
        })
    });
    let typing = |cx: &mut VisualTestContext| cx.read(|cx| cx.global::<PromptTyping>().0);
    cx.simulate_input("go");
    assert!(typing(cx));
    cx.simulate_keystrokes("enter");
    assert!(!typing(cx));
    session.update_in(cx, |s, window, cx| s.prefill("again", window, cx));
    assert!(typing(cx));
}

/// `/clear`, from the `/` menu, goes nowhere near the agent: a draft of the same agent and
/// folder takes the session's pane and the session leaves the open list.
#[gpui_kit::test]
fn clear_puts_a_new_draft_in_the_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);
    let (sent, cwd) = (
        user_texts(&session, cx),
        session.read_with(cx, |s, _| s.cwd.clone()),
    );

    cx.simulate_input("/cle");
    assert_eq!(menu(&session, cx).unwrap(), ["/clear", "/compact"]);
    cx.simulate_keystrokes("enter enter");

    assert_eq!(user_texts(&session, cx), sent, "/clear went to the agent");
    workspace.read_with(cx, |w, cx| {
        assert!(!w.sessions.contains(&session), "the session is still open");
        let Pane::Draft(draft) = &w.panes[0] else {
            panic!("no draft in the session's pane");
        };
        assert_eq!(draft.read(cx).folder, cwd);
    });
}

/// With an agent that steers, a message sent during a turn joins it: it shows as the user's
/// once the turn reads it, the turn's reply takes it in, and no second prompt goes out.
#[gpui_kit::test]
fn message_sent_during_a_turn_steers_it(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = format!("--steering {}", slow_reply(20, 50));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);

    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    send("also this", cx);
    let steered = ChatItem::Steered {
        text: "also this".into(),
    };
    wait_until(cx, "the steered message", |cx| {
        session.read_with(cx, |s, _| s.model.items.contains(&steered))
    });
    assert_eq!(typed(&session, cx), "");
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    assert_eq!(user_texts(&session, cx), ["go"], "a second prompt went out");
    let words: Vec<String> = (0..20).map(|i| format!("w{i}")).collect();
    let reply = format!("{} Steered: also this", words.join(" "));
    assert_eq!(agent_texts(&session, cx), reply);
}

/// `deliver` is the composer's send branch: idle gives a prompt, a turn the agent steers
/// takes the message in, a turn it cannot steer queues it.
#[gpui_kit::test]
fn rev_deliver_prompts_steers_or_queues(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = format!("--steering {}", slow_reply(40, 50));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);

    session.update(cx, |s, cx| s.deliver(Message::new("idle one"), cx));
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    assert_eq!(user_texts(&session, cx), ["idle one"], "a prompt went out");

    session.update(cx, |s, cx| s.deliver(Message::new("into the turn"), cx));
    let steered = ChatItem::Steered {
        text: "into the turn".into(),
    };
    wait_until(cx, "the steered message", |cx| {
        session.read_with(cx, |s, _| s.model.items.contains(&steered))
    });
    assert!(session.read_with(cx, |s, _| s.queued.is_empty()));
    assert_eq!(
        user_texts(&session, cx),
        ["idle one"],
        "a second prompt went out"
    );

    // The same agent, taken as one that cannot steer: the message waits for the turn's end.
    let (registry, agent) = (
        workspace.read_with(cx, |w, _| w.registry.clone()),
        session.read_with(cx, |s, _| s.agent.clone()),
    );
    registry.update(cx, |r, cx| {
        let Some(AgentStatus::Ready(caps)) = r.status(&agent).cloned() else {
            panic!("agent not ready");
        };
        let caps = wai_agent::AgentCaps {
            steering: false,
            ..caps
        };
        r.set_status(&agent, AgentStatus::Ready(caps), cx);
    });
    assert_eq!(state(&session, cx), TurnState::Working);
    session.update(cx, |s, cx| s.deliver(Message::new("wait for it"), cx));
    let queued = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            (s.queued.iter())
                .map(|m| m.text().to_string())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(queued(cx), ["wait for it"]);
    assert_eq!(
        user_texts(&session, cx),
        ["idle one"],
        "it went out at once"
    );
    wait_until(cx, "the queued prompt", |cx| {
        user_texts(&session, cx).len() == 2
    });
    assert_eq!(user_texts(&session, cx), ["idle one", "wait for it"]);
    assert!(queued(cx).is_empty());
}

fn note(path: &str, line: u32, text: &str) -> ReviewComment {
    ReviewComment {
        path: path.into(),
        start: line,
        end: line,
        text: text.into(),
    }
}

#[gpui_kit::test]
fn rev_set_comments_emits_comments_changed(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let emitted = Rc::new(RefCell::new(0));
    cx.update(|_, cx| {
        let emitted = emitted.clone();
        cx.subscribe(&session, move |_, event: &ChatEvent, _| {
            if matches!(event, ChatEvent::CommentsChanged) {
                *emitted.borrow_mut() += 1;
            }
        })
        .detach()
    });
    let list = vec![note("a.rs", 3, "one"), note("b.rs", 9, "two")];
    session.update(cx, |s, cx| s.set_comments(list.clone(), cx));
    assert_eq!(*emitted.borrow(), 1);
    assert_eq!(
        session.read_with(cx, |s, _| s.review_comments.clone()),
        list
    );
    session.update(cx, |s, cx| s.set_comments(Vec::new(), cx));
    assert_eq!(*emitted.borrow(), 2);
    assert!(session.read_with(cx, |s, _| s.review_comments.is_empty()));
}

/// Send is allowed when idle (and in a turn); refused while the session starts, waits on a
/// permission card or a question, is in error, or runs in the terminal.
#[gpui_kit::test]
fn rev_send_is_refused_while_the_session_cannot_take_it(
    cx: &mut TestAppContext,
    ax: &mut TestAppContext,
    qx: &mut TestAppContext,
    ex: &mut TestAppContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let can = |session: &Entity<ChatSession>, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.can_send_comments())
    };
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    assert!(can(&session, cx), "idle allows it");
    let id = session.update(cx, |s, _| std::mem::take(&mut s.id));
    assert!(!can(&session, cx), "starting");
    session.update(cx, |s, _| s.id = id);
    assert!(can(&session, cx));
    session.update(cx, |s, cx| {
        s.open_terminal(Some("/bin/cat".into()), true, cx)
    });
    assert!(!can(&session, cx), "in the terminal");

    let (workspace, ax) = open(ax, fake_settings("--ask-permission"));
    let session = start_session(&workspace, ax);
    send("edit", ax);
    wait_until(ax, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert!(!can(&session, ax), "an approval waits");

    let (workspace, qx) = open(qx, fake_settings("--ask-question"));
    let session = start_session(&workspace, qx);
    send("ask", qx);
    wait_until(qx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert!(!can(&session, qx), "a question waits");

    let (workspace, ex) = open(ex, fake_settings("--crash-after 1"));
    let session = start_session(&workspace, ex);
    send("hi", ex);
    wait_until(ex, "the error", |cx| {
        matches!(state(&session, cx), TurnState::Error(_))
    });
    assert!(!can(&session, ex), "in error");
}

const FIX_IT: &str = "File: src/a.rs\nLine: 3\nUser comment: \"fix it\"";

fn send_comments(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| session.update(cx, |s, cx| s.send_comments(window, cx)))
}

fn comments(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Vec<ReviewComment> {
    session.read_with(cx, |s, _| s.review_comments.clone())
}

fn queued_texts(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Vec<String> {
    session.read_with(cx, |s, _| {
        (s.queued.iter()).map(|m| m.text().to_string()).collect()
    })
}

/// A launch whose session `def` is saved off screen: not loaded until something asks.
fn unloaded_session<'a>(
    cx: &'a mut TestAppContext,
    flags: &str,
    id: &str,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    &'a mut VisualTestContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let saved = |id: &str, pane| OpenSession {
        agent: "fake".into(),
        session_id: id.into(),
        cwd: std::env::temp_dir(),
        pane,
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
    };
    let state = AppState {
        open_sessions: vec![saved("abc", 0), saved(id, crate::workspace::MAX_PANES)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(flags), Some(path));
    launch(&workspace, cx);
    let session = workspace.read_with(cx, |w, cx| w.session("fake", id, cx).unwrap());
    assert!(session.read_with(cx, |s, _| s.unloaded && s.model.items.is_empty()));
    // The directory goes with the test process: the state file stays readable until then.
    std::mem::forget(dir);
    (workspace, session, cx)
}

#[gpui_kit::test]
fn rev_send_comments_prompts_one_message(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.set_comments(vec![note("src/a.rs", 3, "fix it")], cx)
    });

    assert!(send_comments(&session, cx));
    assert_eq!(user_texts(&session, cx), [FIX_IT]);
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    assert_eq!(user_texts(&session, cx), [FIX_IT], "one message");
}

#[gpui_kit::test]
fn rev_comments_leave_once_the_message_is_sent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let emitted = Rc::new(RefCell::new(0));
    cx.update(|_, cx| {
        let emitted = emitted.clone();
        cx.subscribe(&session, move |_, event: &ChatEvent, _| {
            if matches!(event, ChatEvent::CommentsChanged) {
                *emitted.borrow_mut() += 1;
            }
        })
        .detach()
    });
    let list = vec![
        note("src/a.rs", 3, "fix it"),
        note("src/b.rs", 1, "and this"),
    ];
    session.update(cx, |s, cx| s.set_comments(list.clone(), cx));
    assert_eq!(comments(&session, cx), list, "kept until sent");

    assert!(send_comments(&session, cx));
    assert!(comments(&session, cx).is_empty());
    assert_eq!(
        user_texts(&session, cx).len(),
        1,
        "the message is in the transcript"
    );
    assert_eq!(*emitted.borrow(), 2, "set, then taken");
}

#[gpui_kit::test]
fn rev_send_during_a_turn_steers_or_queues(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = format!("--steering {}", slow_reply(40, 50));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });

    session.update(cx, |s, cx| {
        s.set_comments(vec![note("src/a.rs", 3, "fix it")], cx)
    });
    assert!(send_comments(&session, cx));
    let steered = ChatItem::Steered {
        text: FIX_IT.into(),
    };
    wait_until(cx, "the steered message", |cx| {
        session.read_with(cx, |s, _| s.model.items.contains(&steered))
    });
    assert!(comments(&session, cx).is_empty());
    assert_eq!(user_texts(&session, cx), ["go"]);

    // The agent taken as one that cannot steer: the message waits for the turn's end.
    let (registry, agent) = (
        workspace.read_with(cx, |w, _| w.registry.clone()),
        session.read_with(cx, |s, _| s.agent.clone()),
    );
    registry.update(cx, |r, cx| {
        let Some(AgentStatus::Ready(caps)) = r.status(&agent).cloned() else {
            panic!("agent not ready");
        };
        let caps = wai_agent::AgentCaps {
            steering: false,
            ..caps
        };
        r.set_status(&agent, AgentStatus::Ready(caps), cx);
    });
    assert_eq!(state(&session, cx), TurnState::Working);
    let second = note("src/b.rs", 7, "later");
    session.update(cx, |s, cx| s.set_comments(vec![second], cx));
    assert!(send_comments(&session, cx));
    assert!(comments(&session, cx).is_empty());
    assert_eq!(
        queued_texts(&session, cx),
        ["File: src/b.rs\nLine: 7\nUser comment: \"later\""]
    );
    wait_until(cx, "the queued prompt", |cx| {
        user_texts(&session, cx).len() == 2
    });
}

#[gpui_kit::test]
fn rev_send_loads_an_unloaded_session_first(cx: &mut TestAppContext) {
    let (_workspace, session, cx) = unloaded_session(cx, "", "def");
    session.update(cx, |s, cx| {
        s.set_comments(vec![note("src/a.rs", 3, "fix it")], cx)
    });

    assert!(send_comments(&session, cx));
    assert!(session.read_with(cx, |s, _| s.loading));
    assert_eq!(comments(&session, cx).len(), 1, "kept while it loads");
    assert!(
        !send_comments(&session, cx),
        "no second send while it loads"
    );
    wait_until(cx, "the replay and the answer", |cx| {
        user_texts(&session, cx).len() == 2 && last_agent_text(&session, cx).is_some()
    });
    assert_eq!(user_texts(&session, cx), ["previous prompt", FIX_IT]);
    assert!(comments(&session, cx).is_empty());
}

#[gpui_kit::test]
fn rev_failed_load_keeps_the_comments(cx: &mut TestAppContext) {
    let (_workspace, session, cx) = unloaded_session(cx, "", "missing");
    let list = vec![note("src/a.rs", 3, "fix it"), note("src/b.rs", 2, "also")];
    session.update(cx, |s, cx| s.set_comments(list.clone(), cx));

    assert!(send_comments(&session, cx));
    assert_eq!(comments(&session, cx), list, "kept while loading");
    wait_until(cx, "the load to fail", |cx| {
        matches!(state(&session, cx), TurnState::Error(_))
    });
    assert_eq!(comments(&session, cx), list);
    assert!(user_texts(&session, cx).is_empty(), "nothing was sent");
}

#[gpui_kit::test]
fn rev_second_send_finds_no_comments(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.set_comments(vec![note("src/a.rs", 3, "fix it")], cx)
    });

    assert!(send_comments(&session, cx));
    assert!(!send_comments(&session, cx), "a second click finds none");
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    assert_eq!(user_texts(&session, cx), [FIX_IT]);
}

/// A message steered while a card waits stays pinned until the agent reads it, then joins
/// the chat after the answered card and before the reply to it.
#[gpui_kit::test]
fn steered_message_stays_pinned_until_read(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steering --ask-permission"));
    let session = start_session(&workspace, cx);
    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    send("also", cx);
    wait_until(cx, "the steer taken", |cx| {
        session.read_with(cx, |s, _| {
            s.model.steering.first().is_some_and(|s| s.injected)
        })
    });
    let also = ChatItem::Steered {
        text: "also".into(),
    };
    assert!(cx.update(|w, cx| {
        w.render_frame(cx);
        w.within("waiting").try_find(("steering", 0usize)).is_some()
    }));
    assert!(!session.read_with(cx, |s, _| s.model.items.contains(&also)));
    click_edits(None, "perm-allow_once", cx);
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let items = session.read_with(cx, |s, _| s.model.items.clone());
    let at = |f: &dyn Fn(&ChatItem) -> bool| items.iter().position(f).unwrap();
    let card = at(&|i| matches!(i, ChatItem::Permission { .. }));
    let steer = at(&|i| *i == also);
    let reply = at(&|i| matches!(i, ChatItem::Agent { .. }));
    assert!(card < steer && steer < reply, "{items:?}");
    assert_eq!(
        items[reply],
        ChatItem::Agent {
            text: "chose:allow-once Steered: also".into()
        }
    );
    assert!(!shows(("steering", 0usize), cx));
}

/// A steer that finds no turn running (it ended meanwhile) goes out as a prompt.
#[gpui_kit::test]
fn steer_without_a_turn_sends_a_prompt(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steering"));
    let session = start_session(&workspace, cx);

    let late = Message::new("late");
    session.update(cx, |s, cx| s.steer(late, cx));
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    let items = session.read_with(cx, |s, _| s.model.items.clone());
    assert_eq!(
        items,
        [
            ChatItem::User {
                text: "late".into()
            },
            ChatItem::Agent {
                text: "Hello from fake agent".into()
            },
        ]
    );
}

/// An agent that cannot steer: messages sent during a turn wait above the prompt box, × drops
/// one, and at the turn's end the rest go out as one prompt.
#[gpui_kit::test]
fn messages_sent_during_a_turn_queue_until_it_ends(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(40, 50)));
    let session = start_session(&workspace, cx);

    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    for message in ["first", "second", "third"] {
        send(message, cx);
    }
    assert_eq!(typed(&session, cx), "");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("waiting").is_none());
        let (bar, input) = (
            window.within("prompt-box").find("queued-bar").bounds(),
            window.within("prompt-box").find("input-state").bounds(),
        );
        assert!(bar.bottom() <= input.top());
    });
    // Clicking the bar opens the list of all queued messages.
    click_edits(None, "queued-bar", cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .within("queued-list")
                .try_find(("queued", 2usize))
                .is_some()
        );
    });
    click_edits(None, ("queued-remove", 1usize), cx);
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(typed(&session, cx), "second", "back in the prompt box");
    assert!(!shows(("queued", 2usize), cx));
    assert!(shows(("queued", 1usize), cx));
    // A long message shows at most 3 lines in the list.
    let long: Vec<String> = (1..=10).map(|i| format!("line {i}")).collect();
    session.update(cx, |s, cx| {
        s.queued.push(Message::new(long.join("\n")));
        cx.notify()
    });
    let height = |ix: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("queued", ix)).bounds().size.height
        })
    };
    assert!(
        height(2, cx) < height(0, cx) * 3.,
        "the long queued row is not clamped"
    );
    session.update(cx, |s, cx| {
        s.queued.pop();
        cx.notify()
    });

    wait_until(cx, "the queued prompt's reply", |cx| {
        state(&session, cx) == TurnState::Idle && user_texts(&session, cx).len() == 2
    });
    assert_eq!(user_texts(&session, cx), ["go", "first\n\nthird"]);
    assert!(!shows("queued-bar", cx));
    assert_eq!(typed(&session, cx), "second");
}

/// Stop with messages queued: nothing goes out; they go back into the prompt box, their files
/// with them, ahead of what was typed since.
#[gpui_kit::test]
fn stop_puts_queued_messages_back_in_the_prompt_box(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(200, 20)));
    let session = start_session(&workspace, cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.md");
    fs::write(&file, "x").unwrap();

    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    cx.update(|window, cx| {
        let s = session.read(cx);
        let (input, cwd) = (s.input.clone(), s.cwd.clone());
        insert_files(&input, std::slice::from_ref(&file), &cwd, window, cx);
    });
    send("held", cx);
    assert_eq!(typed(&session, cx), "");
    cx.simulate_input("draft");
    cx.simulate_keystrokes("escape");

    let cancelled = ChatItem::Notice {
        text: "Cancelled".into(),
        kind: NoticeKind::Info,
    };
    wait_until(cx, "Cancelled", |cx| {
        session.read_with(cx, |s, _| s.model.items.last() == Some(&cancelled))
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(typed(&session, cx), "@notes.md held\n\ndraft");
    let tokens = session.read_with(cx, |s, cx| s.input.read(cx).tokens().to_vec());
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].range(), 0..9);
    assert_eq!(tokens[0].token().id().as_ref(), file.to_string_lossy());
    assert!(!shows("queued-bar", cx));
    assert_eq!(user_texts(&session, cx), ["go"]);
}

/// Resting on the line of several queued messages opens their list and leaves the caret in the
/// box; a click keeps the list, another closes it, and Esc closes it before it stops the turn.
#[gpui_kit::test]
fn the_queued_list_never_takes_the_caret(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(400, 20)));
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    for message in ["first", "second", "third"] {
        send(message, cx);
    }
    cx.run_until_parked();
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("queued-bar").bounds().center()
    });
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    assert!(shows("queued-list", cx));
    cx.simulate_input("typed");
    assert_eq!(typed(&session, cx), "typed", "the caret stays");

    cx.simulate_click(at, Modifiers::none());
    assert!(shows("queued-list", cx), "the click keeps it");
    cx.simulate_click(at, Modifiers::none());
    assert!(!shows("queued-list", cx), "another closes it");
    cx.simulate_click(at, Modifiers::none());
    assert!(shows("queued-list", cx));
    cx.simulate_keystrokes("escape");
    assert!(!shows("queued-list", cx));
    assert!(session.read_with(cx, |s, _| s.model.in_turn), "still at it");

    cx.simulate_click(at, Modifiers::none());
    click_edits(None, ("queued-remove", 1usize), cx);
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(typed(&session, cx), "second\n\ntyped");
    cx.simulate_input("!");
    assert_eq!(typed(&session, cx), "second\n\ntyped!");
}

/// The panel of the model pill works from the keyboard: the arrows walk over every list, Return
/// picks, and Esc closes it with the turn left alone and the caret back in the box.
#[gpui_kit::test]
fn the_choices_answer_to_the_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    // `--models` answers with the model at once: steps keep the turn going.
    let flags = "--models --steps 20 --chunk-delay-ms 500";
    let (workspace, cx) = open(cx, fake_settings(flags));
    let session = start_session(&workspace, cx);
    let current = |ix: usize, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.model_choices()[ix].clone())
    };
    let (model, effort) = (current(0, cx), current(1, cx));
    let last = model.values.last().unwrap().0.clone();
    assert_ne!(model.current.as_ref(), Some(&last));
    send("go", cx);
    wait_until(cx, "the turn", |cx| {
        state(&session, cx) == TurnState::Working
    });
    click_edits(None, "bar-model", cx);
    let steps = model.values.len() - 1;
    for _ in 0..steps {
        cx.simulate_keystrokes("down");
    }
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the model", |cx| {
        current(0, cx).current.as_ref() == Some(&last)
    });
    cx.simulate_keystrokes("down down enter");
    let second = effort.values[1].0.clone();
    wait_until(cx, "the effort", |cx| {
        current(1, cx).current.as_ref() == Some(&second)
    });
    assert!(shows("choices", cx), "open for the next");
    cx.simulate_keystrokes("escape");
    assert!(!shows("choices", cx));
    assert!(session.read_with(cx, |s, _| s.model.in_turn), "still at it");
    cx.simulate_input("typed");
    assert_eq!(typed(&session, cx), "typed");
}

/// The box has one button: Send, off with nothing to send; Stop while a turn runs and the box is
/// empty; Queue once it has text. The caret stays in the box, and the second click of a double
/// click on Send does not stop the turn it started.
#[gpui_kit::test]
fn one_button_sends_queues_and_stops(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(200, 20)));
    let session = start_session(&workspace, cx);
    // Its id, its name and whether it is off.
    let button = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let found = ["send", "stop"].map(|id| window.try_find(id));
            let on: Vec<_> = (found.iter().flatten())
                .map(|b| (b.label().unwrap().to_string(), b.disabled() == Some(true)))
                .collect();
            assert_eq!(on.len(), 1, "one at a time");
            on[0].clone()
        })
    };
    assert_eq!(button(cx), ("Send".into(), true));
    cx.simulate_input("go");
    assert_eq!(button(cx), ("Send".into(), false));

    let at = cx.update(|window, _| window.find("send").bounds().center());
    cx.simulate_click(at, Modifiers::none());
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    assert_eq!(button(cx), ("Stop".into(), false));
    cx.update(|window, cx| {
        let none = Modifiers::none();
        for event in [
            MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: none,
                click_count: 2,
                first_mouse: false,
            }
            .to_platform_input(),
            MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: none,
                click_count: 2,
            }
            .to_platform_input(),
        ] {
            window.dispatch_event(event, cx);
        }
    });
    assert!(session.read_with(cx, |s, _| s.model.in_turn), "still at it");

    cx.simulate_input("more");
    assert_eq!(button(cx), ("Queue".into(), false));
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(session.read_with(cx, |s, _| s.queued.len()), 1);
    assert_eq!(button(cx), ("Stop".into(), false));

    cx.simulate_click(at, Modifiers::none());
    wait_until(cx, "the end", |cx| state(&session, cx) == TurnState::Idle);
    assert_eq!(typed(&session, cx), "more", "back from the queue");
    cx.simulate_input("!");
    assert_eq!(typed(&session, cx), "more!", "the caret is in the box");
    assert_eq!(button(cx), ("Send".into(), false));
}

/// An agent that steers takes the message into the turn: the button says Send, not Queue. While
/// the session starts nothing typed can go out, so it stays Stop.
#[gpui_kit::test]
fn the_button_says_what_becomes_of_the_message(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = format!("--steering {}", slow_reply(200, 20));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    cx.simulate_input("more");
    let label = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            (window.try_find(id)).and_then(|b| b.label().map(str::to_owned))
        })
    };
    assert_eq!(label("send", cx).as_deref(), Some("Send"));

    session.update(cx, |s, cx| {
        s.id = "".into();
        cx.notify()
    });
    assert_eq!(label("send", cx), None);
    assert_eq!(label("stop", cx).as_deref(), Some("Stop"));
}

/// ⌘V of an image or of files copied in Finder puts them at the caret; text pastes as text.
#[gpui_kit::test]
fn paste_puts_images_and_files_in_the_text(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let names = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, cx| {
            (s.input.read(cx).tokens().iter())
                .map(|t| t.token().label().to_string())
                .collect::<Vec<_>>()
        })
    };
    let paste = |item: gpui_kit::ClipboardItem, cx: &mut VisualTestContext| {
        cx.write_to_clipboard(item);
        cx.simulate_keystrokes("secondary-v");
        cx.run_until_parked();
    };

    let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, vec![0x89, 1]);
    paste(
        gpui_kit::ClipboardItem {
            entries: vec![gpui_kit::ClipboardEntry::Image(image)],
        },
        cx,
    );
    assert_eq!(names(cx), ["Image #1"]);
    assert_eq!(session.read_with(cx, |s, cx| s.draft(cx)), "[Image #1] ");

    paste(gpui_kit::ClipboardItem::new_string("some text".into()), cx);
    assert_eq!(
        session.read_with(cx, |s, cx| s.draft(cx)),
        "[Image #1] some text"
    );
    assert_eq!(names(cx).len(), 1);

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.pdf");
    fs::write(&file, "x").unwrap();
    paste(
        gpui_kit::ClipboardItem {
            entries: vec![
                gpui_kit::ClipboardEntry::ExternalPaths(gpui_kit::ExternalPaths(
                    vec![file.clone()].into(),
                )),
                gpui_kit::ClipboardEntry::String(gpui_kit::ClipboardString::new(
                    file.display().to_string(),
                )),
            ],
        },
        cx,
    );
    assert_eq!(names(cx), ["Image #1", "notes.pdf"]);
    assert_eq!(
        session.read_with(cx, |s, cx| s.draft(cx)),
        "[Image #1] some text @notes.pdf "
    );

    cx.simulate_keystrokes("enter");
    wait_until(cx, "the prompt", |cx| {
        session.read_with(cx, |s, _| !s.model.items.is_empty())
    });
    let first = session.read_with(cx, |s, _| s.model.items[0].clone());
    assert_eq!(
        first,
        ChatItem::User {
            text: "[Image #1] some text @notes.pdf".into()
        }
    );
}

/// ↑ from an empty prompt recalls the messages sent, newest first, caret at the end (a
/// multi-line one is walked up first); ↓ walks back to an empty box; once the recalled text is
/// edited, ↑ is the caret's again.
#[gpui_kit::test]
fn arrow_up_recalls_the_messages_sent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        for text in ["one", "two\nlines", "", "three"] {
            s.model.items.push(ChatItem::User { text: text.into() });
        }
        s.sync_rows(None, cx);
    });

    cx.simulate_keystrokes("up");
    assert_eq!(typed(&session, cx), "three");
    cx.simulate_keystrokes("up");
    assert_eq!(typed(&session, cx), "two\nlines");
    cx.simulate_keystrokes("up");
    assert_eq!(
        typed(&session, cx),
        "two\nlines",
        "the caret went up a line"
    );
    cx.simulate_keystrokes("up up");
    assert_eq!(typed(&session, cx), "one", "the oldest stays");
    cx.simulate_keystrokes("down");
    assert_eq!(typed(&session, cx), "two\nlines");
    cx.simulate_keystrokes("down down");
    assert_eq!(typed(&session, cx), "");

    cx.simulate_keystrokes("up");
    cx.simulate_input("!");
    cx.simulate_keystrokes("up");
    assert_eq!(typed(&session, cx), "three!");
}

/// While Esc rejects the request on top, the status line does not say it stops the turn; with
/// one that cannot be rejected just once it does, and says so.
#[gpui_kit::test]
fn status_line_says_when_escape_stops_the_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| s.update_model(cx, |m| m.push_user("go")));
    ask(&session, 100, &THREE, cx);
    assert!(shows("turn-status", cx));
    assert!(!shows("turn-status-time", cx));
    cx.simulate_keystrokes("escape");
    assert!(session.read_with(cx, |s, _| s.model.waiting.is_empty()));
    let options = [THREE[1], (ChoiceKind::RejectAlways, "Never")];
    ask(&session, 101, &options, cx);
    assert!(shows("turn-status-time", cx));
    // A background subagent asks after the turn: there is none to stop.
    session.update(cx, |s, cx| {
        s.update_model(cx, |m| m.on_turn_ended(&StopReason::EndTurn))
    });
    ask(&session, 102, &options, cx);
    assert!(shows("turn-status", cx) && !shows("turn-status-time", cx));
}

/// Every chip of the bar and its value sit on the button's centre line, at any interface size.
#[gpui_kit::test]
fn bar_chips_sit_on_one_centre_line(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(None));
    let session = start_session(&workspace, cx);
    ask(&session, 100, &THREE, cx); // Stop shows
    for size in [12., 16., 24.] {
        let mut settings = models_settings(None);
        settings.interface.font_size = Some(size);
        cx.update(|window, cx| {
            crate::appearance::apply(&settings, None, &[], Some(window), cx);
            window.render_frame(cx);
            window.render_frame(cx);
            let line = window.find("stop").bounds().center().y;
            for id in ["plus", "bar-mode", "bar-model"] {
                let chip = window.find(id).bounds().center().y;
                assert!(
                    (chip - line).abs() <= px(0.5),
                    "{size}, {id}: {chip:?} {line:?}"
                );
            }
        });
    }
}

/// In a narrow pane the button stays inside the box, at its right, the rest of the bar at its
/// left, and the status line and the agent list keep their words: the time, the hints and the
/// tasks go first.
#[gpui_kit::test]
fn narrow_pane_keeps_what_matters(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(None));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("Explore", SubagentState::Running), cx)
    });
    ask(&session, 100, &THREE, cx);
    for width in [1200., 760., 560.] {
        cx.simulate_resize(size(px(width), px(640.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let field = window.find("prompt-box").bounds();
            let plus = window.find("plus").bounds();
            assert!(plus.left() - field.left() < px(16.), "{width}: {plus:?}");
            let stop = window.find("stop").bounds();
            assert!(stop.left() >= field.left() && stop.right() <= field.right());
            assert!(field.right() - stop.right() < px(16.), "{width}: {stop:?}");
            let mode = window.find("bar-mode").bounds();
            assert!(mode.size.width >= px(30.), "{width}: {mode:?}");
            let under = (mode.left() - plus.left()).abs() <= px(0.5);
            assert!(under || mode.left() > plus.right(), "{width}: {mode:?}");
            assert!(window.find("turn-status-words").visible(), "{width}");
            let row = window.within(("agent-row", 0usize));
            assert!(row.find("sub-name").visible(), "{width}");
            assert!(window.within("agent-main").find("sub-name").visible());
        });
    }
}

#[gpui_kit::test]
fn escape_cancels_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let words: Vec<String> = (0..200).map(|i| format!("w{i}")).collect();
    let reply = words.join(" ");
    let flags = format!("--reply '{reply}' --chunk-delay-ms 20");
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);

    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    cx.simulate_keystrokes("escape");

    let cancelled = ChatItem::Notice {
        text: "Cancelled".into(),
        kind: NoticeKind::Info,
    };
    wait_until(cx, "Cancelled", |cx| {
        session.read_with(cx, |s, _| s.model.items.last() == Some(&cancelled))
    });
    assert_eq!(state(&session, cx), TurnState::Idle);
    assert!(last_agent_text(&session, cx).unwrap().len() < reply.len());
}

/// D9: an × drawn before the queue changed does nothing (two clicks in one frame).
#[gpui_kit::test]
fn stale_queue_clicks_do_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(200, 20)));
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    for message in ["first", "second", "third"] {
        send(message, cx);
    }
    // Open the queued list first so both remove buttons are mounted in one frame.
    click_edits(None, "queued-bar", cx);
    // Both clicks land in one frame: `window.click` redraws between them, so send raw events.
    cx.update(|window, cx| {
        window.render_frame(cx);
        let centres: Vec<_> = (0usize..2)
            .map(|i| window.find(("queued-remove", i)).bounds().center())
            .collect();
        for position in centres {
            let none = Modifiers::none();
            for event in [
                MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: none,
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: none,
                    click_count: 1,
                }
                .to_platform_input(),
            ] {
                window.dispatch_event(event, cx);
            }
        }
    });
    cx.update(|window, cx| window.render_frame(cx));
    let queued = session.read_with(cx, |s, _| {
        s.queued
            .iter()
            .map(|m| m.text().to_string())
            .collect::<Vec<_>>()
    });
    assert_eq!(queued, ["second", "third"]);
    assert_eq!(typed(&session, cx), "first");
}

/// While a turn runs, a line above the prompt says what the agent does and for how long; it
/// goes with the turn, and so does its tick.
#[gpui_kit::test]
fn status_line_follows_the_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steps 1 --chunk-delay-ms 300"));
    let session = start_session(&workspace, cx);
    assert!(!shows("turn-status", cx));
    assert!(session.read_with(cx, |s, _| s.turn.is_none()));

    send("go", cx);
    wait_until(cx, "the Read call", |cx| {
        session.read_with(cx, |s, _| {
            s.model.activity().as_deref() == Some("Reading README.md…")
        })
    });
    assert!(shows("turn-status", cx));
    let (line, time) = cx.update(|window, _| {
        (
            window.find("turn-status").bounds(),
            window.find("turn-status-time").bounds(),
        )
    });
    assert!(
        line.right() - time.right() <= px(13.),
        "\"Esc to stop\" sits at the line's end"
    );
    assert!(session.read_with(cx, |s, _| s.turn.is_some()));
    wait_until(cx, "the reply's first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    let activity = session.read_with(cx, |s, _| s.model.activity());
    assert_eq!(activity.as_deref(), Some("Thinking…"));
    assert!(shows("turn-status", cx));

    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    assert!(!shows("turn-status", cx));
    assert!(session.read_with(cx, |s, _| s.turn.is_none()), "no tick");
}

/// ⌘N, then the session once its agent's commands arrived.
fn commands_session(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Entity<ChatSession> {
    let session = start_session(workspace, cx);
    wait_until(cx, "the agent's commands", |cx| {
        session.read_with(cx, |s, _| !s.model.commands.is_empty())
    });
    session
}

/// The `/` menu's rows as `/name`; `None` while it is closed.
fn menu(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<Vec<String>> {
    session.read_with(cx, |s, cx| {
        let rows = s.menu(cx)?;
        Some(rows.iter().map(|c| format!("/{}", c.name)).collect())
    })
}

/// `/` first in the prompt box opens the agent's commands above it, filtered by what follows;
/// a space after the name closes it.
#[gpui_kit::test]
fn slash_opens_the_command_menu(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);
    assert!(!shows("commands", cx));

    cx.simulate_input("/");
    let all = ["/init", "/review", "/compact", "/pr-review", "/clear"];
    assert_eq!(menu(&session, cx).unwrap(), all);
    assert!(shows("commands", cx) && shows(("command", 3usize), cx));
    let (list, input) = cx.update(|window, _| {
        let input = window.within("prompt-box").find("input-state").bounds();
        (window.find("commands").bounds(), input)
    });
    assert!(
        list.bottom() < input.top(),
        "{list:?} is not above {input:?}"
    );
    // The input hint shows on its command's row.
    assert!(shows(("command-hint", 2usize), cx));
    assert!(!shows(("command-hint", 0usize), cx));

    cx.simulate_input("re");
    assert_eq!(menu(&session, cx).unwrap(), ["/review", "/pr-review"]);
    assert!(!shows(("command", 2usize), cx));
    cx.simulate_input("view ");
    assert_eq!(menu(&session, cx), None);
    assert!(!shows("commands", cx));
}

/// ↓/↑ move the selection and Enter puts `/name ` in the box, caret at its end, sending
/// nothing; Tab completes too.
#[gpui_kit::test]
fn keys_complete_a_command(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);

    cx.simulate_input("/");
    cx.simulate_keystrokes("down down up enter");
    assert_eq!(typed(&session, cx), "/review ");
    assert_eq!(menu(&session, cx), None);
    cx.simulate_input("x");
    assert_eq!(typed(&session, cx), "/review x");
    assert!(
        session.read_with(cx, |s, _| s.model.items.is_empty()),
        "sent"
    );

    session.update_in(cx, |s, window, cx| s.prefill("", window, cx));
    cx.simulate_input("/co");
    cx.simulate_keystrokes("tab");
    assert_eq!(typed(&session, cx), "/compact ");
}

/// A click on a row completes its command.
#[gpui_kit::test]
fn click_completes_a_command(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);

    cx.simulate_input("/");
    click_edits(None, ("command", 2usize), cx);
    assert_eq!(typed(&session, cx), "/compact ");
    cx.simulate_input("x");
    assert_eq!(typed(&session, cx), "/compact x");
}

/// Esc closes the menu and keeps the text; typing opens it again. With it closed, Enter
/// sends.
#[gpui_kit::test]
fn escape_closes_the_command_menu(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);

    cx.simulate_input("/in");
    cx.simulate_keystrokes("escape");
    assert_eq!(menu(&session, cx), None);
    assert_eq!(typed(&session, cx), "/in");
    cx.simulate_input("i");
    assert_eq!(menu(&session, cx).unwrap(), ["/init"]);
    cx.simulate_keystrokes("escape enter");
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    assert_eq!(user_texts(&session, cx), ["/ini"]);
}

/// `@` and some letters list the session's matching files above the prompt box; Enter puts the
/// picked one in as a token, sending nothing. Esc closes the menu and keeps the text.
#[gpui_kit::test]
fn at_mentions_a_file(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.rs"), "").unwrap();
    std::fs::write(dir.path().join("README.md"), "").unwrap();
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, _| s.cwd = dir.path().to_path_buf());

    cx.simulate_input("see @");
    wait_until(cx, "the menu", |cx| shows("mentions", cx));
    cx.simulate_input("ma");
    cx.simulate_keystrokes("enter");
    assert_eq!(typed(&session, cx), "see @src/main.rs ");
    assert!(!shows("mentions", cx));
    assert!(
        session.read_with(cx, |s, _| s.model.items.is_empty()),
        "sent"
    );
    let tokens = session.read_with(cx, |s, cx| s.input.read(cx).tokens().to_vec());
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].range(), 4..16);

    cx.simulate_input("@READ");
    assert!(shows("mentions", cx));
    cx.simulate_keystrokes("escape");
    assert!(!shows("mentions", cx));
    assert_eq!(typed(&session, cx), "see @src/main.rs @READ");
}

/// Before the agent sent its commands, the menu says so in a single row.
#[gpui_kit::test]
fn command_menu_without_commands_says_so(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);
    session.update(cx, |s, _| s.model.commands.clear());

    cx.simulate_input("/");
    assert_eq!(menu(&session, cx), Some(vec![]));
    let label = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("commands-empty").label().map(str::to_owned)
    });
    assert_eq!(label.as_deref(), Some("No commands from fake yet"));
}

/// R83: a press anywhere on the prompt box, its padding included, puts the caret in it, even
/// from another field of the same pane (the question card's note here).
#[gpui_kit::test]
fn press_on_the_prompt_box_focuses_input(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-question"));
    let session = start_session(&workspace, cx);
    send("ask", cx);
    wait_until(cx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });

    cx.run_until_parked();
    let (inputs, stop) = cx.update(|window, cx| {
        window.render_frame(cx);
        let pane = window.within(ElementId::View(session.entity_id()));
        let inputs: Vec<_> = (pane.find_all("input-state").iter())
            .map(|input| input.bounds())
            .collect();
        (inputs, window.find("stop").bounds())
    });
    assert_eq!(inputs.len(), 2, "the note and the prompt");
    cx.simulate_click(inputs[0].center(), Modifiers::none());
    cx.simulate_input("n");
    assert_eq!(typed(&session, cx), "", "the note has the caret");

    // The box's right padding, past its button.
    let padding = point(stop.right() + px(3.), stop.center().y);
    cx.simulate_click(padding, Modifiers::none());
    cx.simulate_input("typed");

    assert_eq!(typed(&session, cx), "typed");
}

fn models_settings(default: Option<&str>) -> wai_settings::Settings {
    let mut settings = fake_settings("--models");
    if let Some(model) = default {
        settings.models.insert("fake".into(), model.into());
    }
    settings
}

fn reply(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
    send("which?", cx);
    wait_until(cx, "the reply", |cx| {
        state(session, cx) == TurnState::Idle
            && last_agent_text(session, cx).is_some_and(|t| t.starts_with("model:"))
    });
    last_agent_text(session, cx).unwrap()
}

#[gpui_kit::test]
fn bar_shows_model_effort_and_mode_pickers(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(None));
    let session = start_session(&workspace, cx);
    let models = session.read_with(cx, |s, _| {
        s.model_choices()
            .into_iter()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(models, ["model", "effort"]);
    let modes = session.read_with(cx, |s, _| {
        s.mode_choice()
            .into_iter()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(modes, ["mode"]);
    let ids = cx.update(|window, cx| {
        window.render_frame(cx);
        ["bar-model", "bar-effort", "bar-mode"].map(|id| window.try_find(id).is_some())
    });
    assert_eq!(ids, [true, false, true]);
    click_edits(None, "bar-model", cx);
    let choices = cx.update(|window, cx| {
        window.render_frame(cx);
        ["model-choice", "effort-choice"].map(|id| window.try_find(id).is_some())
    });
    assert_eq!(choices, [true, true]);
}

#[gpui_kit::test]
fn switching_model_applies_to_this_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(None));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| s.set_option("model", "fake-large".into(), cx));
    assert_eq!(reply(&session, cx), "model:fake-large");

    workspace.update_in(cx, |w, window, cx| {
        w.start_session("fake".into(), None, false, None, window, cx)
    });
    wait_until(cx, "a second session", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() == 2)
    });
    let second = workspace.read_with(cx, |w, _| w.sessions.last().cloned().unwrap());
    assert_eq!(reply(&second, cx), "model:fake-small");
}

#[gpui_kit::test]
fn extension_prompt_waits_for_the_default_model(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(Some("fake-large")));
    workspace.update_in(cx, |w, window, cx| {
        w.start_session("fake".into(), Some("hi".into()), true, None, window, cx)
    });
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() == 1)
    });
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    wait_until(cx, "the reply", |cx| {
        last_agent_text(&session, cx).as_deref() == Some("model:fake-large")
    });
}

#[gpui_kit::test]
fn default_model_applies_to_new_sessions_only(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(Some("fake-large")));
    let session = start_session(&workspace, cx);
    assert_eq!(reply(&session, cx), "model:fake-large");
}

#[gpui_kit::test]
fn missing_default_model_shows_a_notice(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, models_settings(Some("gone")));
    let session = start_session(&workspace, cx);
    let notice = ChatItem::Notice {
        text: "fake no longer offers the model gone; using Fake Small.".into(),
        kind: NoticeKind::Info,
    };
    assert!(session.read_with(cx, |s, _| s.model.items.contains(&notice)));
}

#[gpui_kit::test]
fn mode_option_replaces_the_legacy_picker(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--models --config-mode"));
    let session = start_session(&workspace, cx);
    let models = session.read_with(cx, |s, _| {
        s.model_choices()
            .into_iter()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(models, ["model", "effort"]);
    let mode = session.read_with(cx, |s, _| {
        let choice = s.mode_choice();
        (choice.len(), choice[0].current.clone())
    });
    assert_eq!(mode, (1, Some("ask".into())));
    session.update(cx, |s, cx| s.choose_mode("code".into(), cx));
    wait_until(cx, "the mode option", |cx| {
        session.read_with(cx, |s, _| {
            s.mode_choice()[0].current.as_deref() == Some("code")
        })
    });
    // The config option won, not the legacy mode list.
    assert!(session.read_with(cx, |s, _| s.model.current_mode.as_deref() != Some("code")));
}

#[gpui_kit::test]
fn failed_switch_reverts_and_says_so(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--models --reject-config"));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| s.set_option("model", "fake-large".into(), cx));
    wait_until(cx, "the notice", |cx| {
        session.read_with(cx, |s, _| {
            s.model.items.iter().any(|i| {
                matches!(i, ChatItem::Notice { text, kind: NoticeKind::Error }
                    if text.starts_with("Could not switch Model: "))
            })
        })
    });
    cx.run_until_parked();
    let current = session.read_with(cx, |s, _| s.model.config[0].current.clone());
    assert_eq!(current, "fake-small");
    let picked = session.read_with(cx, |s, _| s.model_choices()[0].current.clone());
    assert_eq!(picked.as_deref(), Some("fake-small"));
}

#[gpui_kit::test]
fn long_model_list_filters_and_scrolls(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--models"));
    let session = start_session(&workspace, cx);
    let values: Vec<_> = (1..=14)
        .map(|i| wai_agent::ConfigValue {
            id: format!("m-{i}"),
            name: if i == 12 {
                "Special Twelve".into()
            } else {
                format!("Model {i}")
            },
        })
        .collect();
    session.update(cx, |s, cx| {
        if let Some(opt) = s.model.config.iter_mut().find(|o| o.id == "model") {
            opt.values = values;
            opt.current = "m-1".into();
        }
        cx.notify();
    });
    click_edits(None, "bar-model", cx);
    assert!(shows("choices-list", cx));
    assert!(shows("model-m-1", cx));
    cx.simulate_input("twelve");
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!shows("model-m-1", cx));
    assert!(shows("model-m-12", cx));
}

fn composer_placeholder(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let input = window.within("prompt-box").find("input-state");
        input.placeholder().map(str::to_owned)
    })
}

#[gpui_kit::test]
fn inbox_snoozed_composer_placeholder(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    // Wide, then too narrow for a sentence; at 688 the longest would lose its last letters.
    let placeholders = |cx: &mut VisualTestContext| {
        [1200., 688., 560.].map(|width| {
            cx.simulate_resize(size(px(width), px(640.)));
            // The pane's width counts from the next frame.
            composer_placeholder(cx);
            composer_placeholder(cx).unwrap_or_default()
        })
    };
    snooze_for(&session, 3600, cx);
    assert_eq!(
        placeholders(cx),
        [
            "A new message wakes this session",
            "A new message wakes this session",
            "Send to wake"
        ]
    );
    session.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Active, cx));
    cx.run_until_parked();
    assert_eq!(
        placeholders(cx),
        [
            "Steer fake, or type / for commands and @ for files",
            "Steer fake",
            "Steer fake"
        ]
    );
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn facts_name_the_folder_branch_and_agent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let root = repo_with(&dir.path().join("r"), &["feature"]);
    let (workspace, cx, _user) = fake_live(cx, "--models");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(root.clone(), window, cx)));
    let session = start_session(&workspace, cx);
    wait_until(cx, "the branch", |cx| {
        session.read_with(cx, |s, _| s.head.is_some())
    });
    let name = root.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(facts(&session, cx).folder, name);
    assert_eq!(facts(&session, cx).branch.as_deref(), Some("feature"));
    assert_eq!(facts(&session, cx).agent, "fake");
    let placeholder = cx.update(|window, _| {
        let input = window.within("prompt-box").find("input-state");
        input.placeholder().map(str::to_owned)
    });
    assert_eq!(
        placeholder.as_deref(),
        Some("Steer fake, or type / for commands and @ for files")
    );
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn restored_session_knows_its_branch(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let root = repo_with(&dir.path().join("r"), &[]);
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![OpenSession {
            agent: "fake".into(),
            session_id: "abc".into(),
            cwd: root.clone(),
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
        }],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
    cx.deactivate_window();

    launch(&workspace, cx);
    // The state names no project, so the session waits in its repository's tab.
    cx.simulate_keystrokes("ctrl-tab");

    wait_until(cx, "the branch", |cx| {
        workspace.read_with(cx, |w, cx| {
            w.sessions
                .first()
                .is_some_and(|s| s.read(cx).head.is_some())
        })
    });
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    assert_eq!(facts(&session, cx).branch.as_deref(), Some("main"));
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn no_branch_outside_a_repository(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    // Let the (empty) read land before looking.
    cx.run_until_parked();
    assert!(session.read_with(cx, |s, _| s.head.is_none()));
    let facts = facts(&session, cx);
    assert!(!facts.folder.is_empty());
    assert_eq!((facts.branch, facts.worktree), (None, false));
}

/// A superproject opened in a workspace whose fake agent reads `reads` (paths) each turn.
fn follow_setup(
    cx: &mut TestAppContext,
    reads: impl FnOnce(&std::path::Path, &std::path::Path) -> String,
) -> (
    Entity<Workspace>,
    &mut VisualTestContext,
    (tempfile::TempDir, tempfile::TempDir),
    (PathBuf, PathBuf),
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (sup, wt) = submodule_worktree(dir.path());
    let (workspace, cx, user) = fake_live(cx, &reads(&sup, &wt));
    let root = sup.clone();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(root, window, cx)));
    (workspace, cx, (dir, user), (sup, wt))
}

fn head_landed(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
    wait_until(cx, "the branch", |cx| {
        session.read_with(cx, |s, _| s.head.is_some())
    });
}

#[gpui_kit::test]
fn facts_follow_the_agent_into_a_submodule_worktree(cx: &mut TestAppContext) {
    let (workspace, cx, _dir, (_sup, wt)) = follow_setup(cx, |_, wt| {
        format!("--read {}", wai_agent::quote(wt.join("a.txt")))
    });
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    send("go", cx);
    wait_until(cx, "the place", |cx| {
        session.read_with(cx, |s, _| s.place.is_some())
    });
    assert_eq!(facts(&session, cx).folder, "inventories");
    assert_eq!(facts(&session, cx).branch.as_deref(), Some("feat-x"));
    assert!(session.read_with(cx, |s, _| s.place.as_ref().unwrap().worktree));
    assert_eq!(wt.file_name().unwrap(), "x");
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn facts_come_back_with_the_agent(cx: &mut TestAppContext) {
    let (workspace, cx, _dir, _) = follow_setup(cx, |sup, wt| {
        format!(
            "--read {} --read {}",
            wai_agent::quote(wt.join("a.txt")),
            wai_agent::quote(sup.join("b.txt"))
        )
    });
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    send("go", cx);
    wait_until(cx, "both reads", |cx| {
        session.read_with(cx, |s, _| {
            s.roots.len() == 2 && s.model.state == TurnState::Idle
        })
    });
    assert!(session.read_with(cx, |s, _| s.place.is_none()));
    assert_eq!(facts(&session, cx).folder, "super");
    assert_eq!(facts(&session, cx).branch.as_deref(), Some("main"));
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn a_cached_read_back_home_drops_an_earlier_read_in_flight(cx: &mut TestAppContext) {
    let (workspace, cx, _dir, (sup, _)) = follow_setup(cx, |sup, wt| {
        format!(
            "--read {} --read {}",
            wai_agent::quote(wt.join("a.txt")),
            wai_agent::quote(sup.join("b.txt"))
        )
    });
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    session.update(cx, |s, _| {
        let root = s.head.as_ref().unwrap().root.clone();
        s.roots.insert(sup, Some(root));
    });
    send("go", cx);
    wait_until(cx, "the turn", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::Idle)
    });
    cx.run_until_parked();
    assert!(session.read_with(cx, |s, _| s.place.is_none()));
    assert_eq!(facts(&session, cx).folder, "super");
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn outside_a_repository_the_facts_stay(cx: &mut TestAppContext) {
    let plain = tempfile::tempdir().unwrap();
    std::fs::create_dir(plain.path().join("plain")).unwrap();
    let read = plain.path().join("plain/n.txt");
    let (workspace, cx, _dir, _) =
        follow_setup(cx, |_, _| format!("--read {}", wai_agent::quote(&read)));
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    let before = facts(&session, cx);
    send("go", cx);
    wait_until(cx, "the read", |cx| {
        session.read_with(cx, |s, _| s.roots.len() == 1)
    });
    assert!(session.read_with(cx, |s, _| s.place.is_none()));
    assert_eq!(facts(&session, cx), before);
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn subagent_locations_do_not_move_the_facts(cx: &mut TestAppContext) {
    let (workspace, cx, _dir, (_sup, wt)) = follow_setup(cx, |_, _| String::new());
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    let call = SessionEvent::ToolCall(ToolCallView {
        id: "c".into(),
        title: "Read a.txt".into(),
        kind: "read".into(),
        status: ToolStatus::Completed,
        content: Vec::new(),
        locations: vec![Location {
            path: wt.join("a.txt"),
            line: None,
        }],
        subagent: Some("child".into()),
    });
    session.update(cx, |s, cx| s.handle_event(&call, cx));
    cx.run_until_parked();
    assert!(session.read_with(cx, |s, _| s.roots.is_empty() && s.place.is_none()));
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn detached_submodule_has_no_branch(cx: &mut TestAppContext) {
    let (workspace, cx, _dir, (sup, _wt)) = follow_setup(cx, |sup, _| {
        format!("--read {}", wai_agent::quote(sup.join("inventories/a.txt")))
    });
    git(&sup.join("inventories"), &["checkout", "--detach"]);
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    send("go", cx);
    wait_until(cx, "the place", |cx| {
        session.read_with(cx, |s, _| s.place.is_some())
    });
    assert_eq!(facts(&session, cx).folder, "inventories");
    assert_eq!(facts(&session, cx).branch, None);
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn resumed_session_shows_where_the_agent_worked(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (sup, wt) = submodule_worktree(dir.path());
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![OpenSession {
            agent: "fake".into(),
            session_id: "abc".into(),
            cwd: sup.clone(),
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
        }],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let flag = format!("--read {}", wai_agent::quote(wt.join("a.txt")));
    let (workspace, cx) = open_at(cx, fake_settings(&flag), Some(path));
    cx.deactivate_window();

    launch(&workspace, cx);
    // The state names no project, so the session waits in its repository's tab.
    cx.simulate_keystrokes("ctrl-tab");

    wait_until(cx, "the place", |cx| {
        workspace.read_with(cx, |w, cx| {
            w.sessions
                .first()
                .is_some_and(|s| s.read(cx).place.is_some())
        })
    });
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    assert_eq!(facts(&session, cx).folder, "inventories");
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn facts_read_the_branch_again_after_a_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let root = repo_with(&dir.path().join("r"), &["feature"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(root.clone(), window, cx)));
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    git(&root, &["checkout", "-b", "other"]);
    send("go", cx);
    wait_until(cx, "the new branch", |cx| {
        session.read_with(cx, |s, _| {
            s.head.as_ref().and_then(|h| h.branch.as_deref()) == Some("other")
        })
    });
    assert_eq!(facts(&session, cx).branch.as_deref(), Some("other"));
    leave(&workspace, cx);
}

/// A branch switched in a terminal, the inspector closed: the strip names it before the next
/// turn.
#[gpui_kit::test]
fn facts_name_a_branch_switched_outside(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let root = repo_with(&dir.path().join("r"), &["feature"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(root.clone(), window, cx)));
    let session = start_session(&workspace, cx);
    head_landed(&session, cx);
    assert_eq!(facts(&session, cx).branch.as_deref(), Some("feature"));
    git(&root, &["checkout", "-b", "other"]);
    wait_until(cx, "the new branch", |cx| {
        facts(&session, cx).branch.as_deref() == Some("other")
    });
    leave(&workspace, cx);
}

/// The box is at most 700 px wide, centred, 24 px from the sides of its pane (12 in a narrow
/// one); the status line is in line with it; its text is 24 px a line, 168 at most.
#[gpui_kit::test]
fn box_keeps_to_its_column(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    ask(&session, 100, &THREE, cx); // the status line shows
    let mut margins = Vec::new();
    for width in [1600., 1000., 760., 380.] {
        cx.simulate_resize(size(px(width), px(700.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let (pane, field, status) = (
                window.find("transcript").bounds(),
                window.find("prompt-box").bounds(),
                window.find("turn-status").bounds(),
            );
            let (left, right) = (field.left() - pane.left(), pane.right() - field.right());
            assert!(
                (left - right).abs() <= px(1.),
                "{width}: {left:?} {right:?}"
            );
            let margin = left.min(px(24.));
            assert_eq!(
                field.size.width,
                (pane.size.width - margin * 2.).min(px(700.))
            );
            assert_eq!(status.left(), field.left(), "{width}");
            assert_eq!(status.right(), field.right(), "{width}");
            margins.push(margin);
        });
    }
    assert_eq!(margins, [px(24.), px(24.), px(24.), px(12.)]);

    cx.simulate_resize(size(px(1000.), px(700.)));
    let height = |text: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            session.update(cx, |s, cx| s.prefill(text, window, cx));
            window.render_frame(cx);
            window.render_frame(cx);
            let field = window.find("prompt-box").bounds();
            let text = window.within("prompt-box").find("input-state").bounds();
            assert_eq!(text.left() - field.left(), px(14.)); // and 4 px of its own
            text.size.height
        })
    };
    assert_eq!(height("", cx), px(24.));
    assert_eq!(height("one\ntwo", cx), px(48.));
    assert_eq!(height(&"line\n".repeat(40), cx), px(168.));
}

/// An agent with no modes and no model options: the bar holds only attach and send.
#[gpui_kit::test]
fn bar_has_no_empty_chips_without_pickers(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.run_until_parked();
    assert!(session.read_with(cx, |s, _| s.model_choices().is_empty()));
    // The fake agent always reports modes, so its mode pill is the only one.
    let has_mode = session.read_with(cx, |s, _| !s.mode_choice().is_empty());
    let found = cx.update(|window, cx| {
        window.render_frame(cx);
        ["bar-model", "bar-effort", "bar-mode"].map(|id| window.try_find(id).is_some())
    });
    assert_eq!(found, [false, false, has_mode]);
}

/// The fake agent registered as `claude`: its sessions get the Context chip.
fn claude_settings(flags: &str) -> Settings {
    let mut settings = fake_settings(flags);
    let fake = settings.agents.remove("fake").unwrap();
    settings.agents.insert("claude".into(), fake);
    settings.default_agent = Some("claude".into());
    settings
}

fn switch(session: &Entity<ChatSession>, long: bool, cx: &mut VisualTestContext) {
    cx.update(|window, cx| session.update(cx, |s, cx| s.set_long_context(long, window, cx)));
    wait_until(cx, "the reload", |cx| state(session, cx) == TurnState::Idle);
}

fn model_current(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
    session.read_with(cx, |s, _| {
        let model = s.model.config.iter().find(|o| o.id == "model").unwrap();
        model.current.clone()
    })
}

fn is_long(
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    cx: &mut VisualTestContext,
) -> bool {
    let id = session.read_with(cx, |s, _| s.id.clone());
    workspace.read_with(cx, |w, _| w.long_context.contains(&id))
}

/// The switch reloads the same session with the meta; the draft in the box stays.
#[gpui_kit::test]
fn switch_to_one_million_keeps_the_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, claude_settings("--models --echo-meta"));
    let session = start_session(&workspace, cx);
    let id = session.read_with(cx, |s, _| s.id.clone());
    cx.simulate_input("draft");
    switch(&session, true, cx);
    assert_eq!(session.read_with(cx, |s, _| s.id.clone()), id);
    assert!(session.read_with(cx, |s, _| s.long_context));
    assert!(is_long(&workspace, &session, cx));
    assert_eq!(typed(&session, cx), "draft");
    assert!(meta_reply(&session, cx).contains(ONE_MILLION));
}

#[gpui_kit::test]
fn switch_back_to_200k(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, claude_settings("--models --echo-meta"));
    let session = start_session(&workspace, cx);
    switch(&session, true, cx);
    switch(&session, false, cx);
    assert!(!session.read_with(cx, |s, _| s.long_context));
    assert!(!is_long(&workspace, &session, cx));
    assert_eq!(meta_reply(&session, cx), "meta:");
}

/// The reload starts the agent's session over: the pane shows the model it reports, not the
/// one it showed before.
#[gpui_kit::test]
fn switch_shows_the_agents_model(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, claude_settings("--models"));
    let session = start_session(&workspace, cx);
    wait_until(cx, "the options", |cx| {
        session.read_with(cx, |s, _| !s.model.config.is_empty())
    });
    session.update(cx, |s, _| {
        let model = s.model.config.iter_mut().find(|o| o.id == "model").unwrap();
        model.current = "fake-large".into();
    });
    switch(&session, true, cx);
    assert_eq!(model_current(&session, cx), "fake-small");
}

#[gpui_kit::test]
fn same_value_does_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, claude_settings("--echo-meta"));
    let session = start_session(&workspace, cx);
    let bound = session.read_with(cx, |s, _| s.bound);
    cx.update(|window, cx| session.update(cx, |s, cx| s.set_long_context(false, window, cx)));
    assert_eq!(state(&session, cx), TurnState::Idle);
    assert_eq!(session.read_with(cx, |s, _| s.bound), bound);
}

#[gpui_kit::test]
fn context_chip_only_for_claude(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, claude_settings("--models"));
    let session = start_session(&workspace, cx);
    wait_until(cx, "the options", |cx| {
        session.read_with(cx, |s, _| !s.model.config.is_empty())
    });
    assert!(shows("bar-model", cx));
    click_edits(None, "bar-model", cx);
    assert!(shows("context-choice", cx));
    click_edits(None, "context-1M", cx);
    wait_until(cx, "the 1M reload", |cx| {
        session.read_with(cx, |s, _| s.long_context) && state(&session, cx) == TurnState::Idle
    });
    // The keys go on in the panel, and Esc puts them back in the box.
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    if shows("choices", cx) {
        cx.simulate_keystrokes("escape");
    }
    assert!(!shows("choices", cx));
    cx.simulate_input("typed");
    assert_eq!(typed(&session, cx), "typed");
}

#[gpui_kit::test]
fn no_context_chip_for_other_agents(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--models"));
    let session = start_session(&workspace, cx);
    wait_until(cx, "the options", |cx| {
        session.read_with(cx, |s, _| !s.model.config.is_empty())
    });
    click_edits(None, "bar-model", cx);
    assert!(!shows("context-choice", cx));
}

#[gpui_kit::test]
fn plus_menu_opens_actions(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = commands_session(&workspace, cx);
    click_edits(None, "plus", cx);
    for id in ["attach", "plus-mention", "plus-command"] {
        assert!(shows(id, cx), "missing {id}");
    }
    click_edits(None, "plus-mention", cx);
    assert_eq!(typed(&session, cx), "@");
    session.update_in(cx, |s, window, cx| s.prefill("", window, cx));
    click_edits(None, "plus", cx);
    click_edits(None, "plus-command", cx);
    assert_eq!(typed(&session, cx), "/");
    // Off the word before it; a command is a whole message, so it is off now.
    session.update_in(cx, |s, window, cx| s.prefill("", window, cx));
    cx.simulate_input("fix");
    click_edits(None, "plus", cx);
    click_edits(None, "plus-command", cx);
    assert_eq!(typed(&session, cx), "fix");
    if !shows("plus-mention", cx) {
        click_edits(None, "plus", cx);
    }
    click_edits(None, "plus-mention", cx);
    assert_eq!(typed(&session, cx), "fix @");
}

/// Files picked from "+" land in the box, and what is typed next goes after them.
#[gpui_kit::test]
fn picked_files_leave_the_caret_after_them(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.md");
    fs::write(&file, "x").unwrap();
    cx.update(|window, cx| window.blur(cx));
    click_edits(None, "plus", cx);
    click_edits(None, "attach", cx);
    cx.simulate_path_prompt_response(move |_| Some(vec![file]));
    cx.run_until_parked();
    cx.simulate_input("sum it up");
    assert_eq!(typed(&session, cx), "@notes.md sum it up");
}

/// During a turn the chip is off and a switch does nothing.
#[gpui_kit::test]
fn context_chip_disabled_during_a_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = "--models --steps 20 --chunk-delay-ms 500";
    let (workspace, cx) = open(cx, claude_settings(flags));
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the turn", |cx| {
        state(&session, cx) == TurnState::Working
    });
    assert!(session.read_with(cx, |s, _| s.context_locked()));
    click_edits(None, "bar-model", cx);
    assert!(shows("context-choice", cx));
    let context = session.read_with(cx, |s, _| s.model_choices().pop().unwrap());
    assert_eq!(context.locked, Some("Not during a turn"), "it says why");
    click_edits(None, "context-1M", cx);
    assert!(!session.read_with(cx, |s, _| s.long_context), "locked");
    cx.update(|window, cx| session.update(cx, |s, cx| s.set_long_context(true, window, cx)));
    assert!(!session.read_with(cx, |s, _| s.long_context));
    assert!(!is_long(&workspace, &session, cx));
}

/// Extension mentions come before the files in the `@` menu; Enter puts one in as a token.
#[gpui_kit::test]
fn at_lists_extension_mentions_first(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("bolo.txt"), "").unwrap();
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, _| s.cwd = dir.path().to_path_buf());
    let bolota = crate::ext_host::ExtMention {
        ext: wai_ext::ExtId::new("wai-bichinho").unwrap(),
        id: "pet".into(),
        name: "Bolota".into(),
        ext_name: "Bichinho".into(),
        icon: None,
    };
    cx.update(|_, cx| cx.set_global(crate::chat::ExtMentions(vec![bolota])));

    cx.simulate_input("@bo");
    wait_until(cx, "mentions", |cx| shows(("mention", 1usize), cx));
    assert!(!shows(("mention", 2usize), cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(typed(&session, cx), "@Bolota ");
    let tokens = session.read_with(cx, |s, cx| s.input.read(cx).tokens().to_vec());
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].range(), 0..7);
    assert_eq!(tokens[0].token().id(), "wai-mention:wai-bichinho:pet");

    cx.simulate_input("@bo");
    cx.simulate_keystrokes("down enter");
    assert_eq!(typed(&session, cx), "@Bolota @bolo.txt ");
}

fn live_bolota(cx: &mut VisualTestContext) {
    let bolota = crate::ext_host::ExtMention {
        ext: wai_ext::ExtId::new("wai-bichinho").unwrap(),
        id: "pet".into(),
        name: "Bolota".into(),
        ext_name: "Bichinho".into(),
        icon: None,
    };
    cx.update(|_, cx| cx.set_global(crate::chat::ExtMentions(vec![bolota])));
}

fn mentioned(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Vec<(wai_ext::ExtId, String, String)> {
    workspace.read_with(cx, |w, cx| w.ext_host.read(cx).mentioned.borrow().clone())
}

fn bichinho(id: &str, text: &str) -> (wai_ext::ExtId, String, String) {
    (
        wai_ext::ExtId::new("wai-bichinho").unwrap(),
        id.into(),
        text.into(),
    )
}

/// A prompt that starts with a mention goes to its extension, not to the agent.
#[gpui_kit::test]
fn mention_message_goes_to_the_extension(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    live_bolota(cx);

    send("@Bolota quais PRs?", cx);
    assert_eq!(typed(&session, cx), "");
    session.read_with(cx, |s, _| assert!(s.model.items.is_empty()));
    assert_eq!(mentioned(&workspace, cx), [bichinho("pet", "quais PRs?")]);

    cx.simulate_input("@Bolota");
    cx.simulate_keystrokes("escape enter");
    assert_eq!(typed(&session, cx), "@Bolota");
    assert_eq!(mentioned(&workspace, cx).len(), 1);
}

/// A mention does not wait for the turn: it is not queued or steered.
#[gpui_kit::test]
fn mention_skips_a_running_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    live_bolota(cx);
    session.update(cx, |s, _| s.model.in_turn = true);

    send("@Bolota oi", cx);
    assert_eq!(mentioned(&workspace, cx), [bichinho("pet", "oi")]);
    session.read_with(cx, |s, _| {
        assert!(s.queued.is_empty());
        assert!(s.model.items.is_empty());
    });
}

/// ↑ walks the mention messages sent here with the agent's, in send order.
#[gpui_kit::test]
fn recall_brings_back_a_mention_message(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    live_bolota(cx);

    send("first", cx);
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    send("@Bolota oi", cx);
    cx.simulate_keystrokes("up");
    assert_eq!(typed(&session, cx), "@Bolota oi");
    cx.simulate_keystrokes("up");
    assert_eq!(typed(&session, cx), "first");
}
