//! Subagents: the strip under the box, the drawer, and their rows and cards.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Entity, TestAppContext, VisualTestContext, point, px, size};
use wai_agent::{SessionEvent, StopReason, SubagentPatch, SubagentState, ToolCallView, ToolStatus};
use wai_settings::Processing;

use super::{
    THREE, agents_at, ask, click_edits, label, last_agent_text, patch, processing_settings, send,
    shows, slow_reply, start_session, state, turn, typed, user_texts,
};
#[cfg(unix)]
use crate::chat::ChatEvent;
use crate::chat::ChatSession;
use crate::chat::model::{ChatItem, NoticeKind, Subagent, TurnState};
use crate::workspace::tests::{fake_settings, open, reveal_card, wait_until};

/// A subagent shows as one card (kind, task, pill); its tool call leaves the transcript and
/// shows, with the answer, in its drawer; its plan does not replace the session's.
#[gpui_kit::test]
fn subagent_shows_in_the_chat(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--subagent --plan"));
    let session = start_session(&workspace, cx);
    let sub = session.read_with(cx, |s, _| format!("{}-sub", s.id));

    send("hi", cx);
    wait_until(cx, "the subagent to finish", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle
                && s.model
                    .subagents
                    .iter()
                    .any(|a| a.id == sub && a.state == SubagentState::Done)
        })
    });
    let row = |id: &str, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            s.model
                .items
                .iter()
                .enumerate()
                .find_map(|(ix, item)| match item {
                    ChatItem::Tool(t) if t.id == id => Some((ix, t.clone())),
                    _ => None,
                })
        })
    };
    let (card_ix, card) = row(&sub, cx).expect("the subagent's card");
    assert_eq!(card.status, ToolStatus::Completed);
    assert_eq!(card.title, "Explore the code");
    assert_eq!(card.text, "found it");
    let (read_ix, read) = row("sub-read", cx).expect("the subagent's call");
    assert_eq!(read.subagent.as_deref(), Some(sub.as_str()));
    assert_eq!(session.read_with(cx, |s, _| s.model.plan.len()), 3);
    assert_eq!(
        last_agent_text(&session, cx).as_deref(),
        Some("Hello from fake agent")
    );

    assert!(shows(("subagent-card", card_ix), cx));
    assert!(
        !shows(("tool", read_ix), cx),
        "the call left the transcript"
    );
    assert!(!shows("subagent-drawer", cx));
    click_edits(None, ("subagent-card", card_ix), cx);
    assert_eq!(agents_at(&session, cx), (None, Some(sub)));
    assert!(shows("subagent-drawer", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let drawer = window.within("subagent-drawer");
        assert!(
            drawer.try_find(("tool", read_ix)).is_some(),
            "the call's line"
        );
        assert!(drawer.try_find("subagent-plan").is_some(), "its checklist");
        assert!(
            drawer.try_find(("subagent-thought", 1usize)).is_some(),
            "its thinking"
        );
        assert!(
            drawer.try_find(("subagent-text", 2usize)).is_some(),
            "its text"
        );
        assert!(
            drawer.try_find("subagent-answer").is_none(),
            "it spoke: its text holds the answer"
        );
    });
}

fn silent_subagent(session: &Entity<ChatSession>, reply: bool, cx: &mut VisualTestContext) {
    session.update(cx, |s, cx| {
        let patch = SubagentPatch {
            id: "c".into(),
            title: Some("Task".into()),
            state: Some(SubagentState::Running),
            ..Default::default()
        };
        s.handle_event(&SessionEvent::Subagent(patch), cx);
        if reply {
            let text = "found it".to_string();
            s.handle_event(
                &SessionEvent::SubagentReply {
                    id: "c".into(),
                    text,
                },
                cx,
            );
        }
    });
}

fn said(text: &str) -> SessionEvent {
    SessionEvent::SubagentSaid {
        id: "c".into(),
        thought: false,
        text: text.into(),
    }
}

/// R-15: counts the `SubagentsChanged` events a session sends.
#[cfg(unix)]
fn subagent_changes(
    session: &Entity<ChatSession>,
    cx: &mut VisualTestContext,
) -> Rc<std::cell::Cell<usize>> {
    let count = Rc::new(std::cell::Cell::new(0));
    let seen = count.clone();
    cx.update(|_, cx| {
        cx.subscribe(session, move |_, event: &ChatEvent, _| {
            if matches!(event, ChatEvent::SubagentsChanged) {
                seen.set(seen.get() + 1);
            }
        })
        .detach()
    });
    count
}

fn advance(secs: u64, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(secs));
    cx.run_until_parked();
}

/// The list, the drawer and the transcript's card show a subagent's state with a mark and
/// its word; in the list the words stand beside the hand of one that needs you. The strip only
/// shows while the subagent lives (`Running` or `NeedsYou`).
#[gpui_kit::test]
fn subagent_marks_say_their_state(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    for (state, word, live) in [
        (SubagentState::Unknown, "Starting", false),
        (SubagentState::Running, "Running", true),
        (SubagentState::NeedsYou, "Needs you", true),
        (SubagentState::Done, "Done", false),
    ] {
        session.update(cx, |s, cx| {
            s.handle_event(&patch("a", state), cx);
            s.open_drawer(Some("a".into()), cx);
        });
        let places: [ElementId; 3] = [
            "subagent-glyph".into(),
            ("subagent-glyph", 0usize).into(),
            ("subagent-tag", 0usize).into(),
        ];
        for id in places {
            assert_eq!(label(id.clone(), cx).as_deref(), Some(word), "{id:?}");
        }
        if live {
            assert_eq!(label(("agent-glyph", 0usize), cx).as_deref(), Some(word));
            let in_words = cx.update(|window, _| {
                let row = window.within(("agent-row", 0usize));
                row.try_find("sub-needs").is_some()
            });
            assert_eq!(in_words, state == SubagentState::NeedsYou, "{word}");
        } else {
            assert!(!shows("agent-list", cx), "{word}");
        }
    }
}

/// A subagent silent for a minute reads "Idle" in the list, as in the sidebar.
#[gpui_kit::test]
fn silent_subagent_reads_idle(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx)
    });
    assert_eq!(
        label(("agent-glyph", 0usize), cx).as_deref(),
        Some("Running")
    );
    advance(60, cx);
    assert_eq!(label(("agent-glyph", 0usize), cx).as_deref(), Some("Idle"));
}

/// The times of the list are in one column, whether their row has a Stop or not.
#[gpui_kit::test]
fn agent_times_share_a_column(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        let SessionEvent::Subagent(mut a) = patch("a", SubagentState::Running) else {
            unreachable!()
        };
        a.can_stop = Some(true);
        s.handle_event(&SessionEvent::Subagent(a), cx);
        s.handle_event(&patch("b", SubagentState::Running), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("agent-stop", 0usize)).is_some());
        assert!(window.try_find(("agent-stop", 1usize)).is_none());
        let [a, b] = [0usize, 1].map(|ix| {
            let row = window.within(("agent-row", ix));
            row.find("sub-stat").bounds().right()
        });
        assert!((a - b).abs() <= px(0.5), "{a:?} {b:?}");
    });
}

/// An open drawer ends above the cards that wait, and stays inside the pane.
#[gpui_kit::test]
fn drawer_stays_off_the_waiting_card(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx);
        s.open_drawer(Some("a".into()), cx);
    });
    ask(&session, 100, &THREE, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let drawer = window.find("subagent-drawer").bounds();
        let card = window.find(("waiting-permission", 100u64)).bounds();
        assert!(
            card.top() - drawer.bottom() >= px(16.),
            "{drawer:?} {card:?}"
        );
        assert!(drawer.top() >= window.find("transcript").bounds().top());
    });
}

/// Two subagents' cards in a row sit 4 px apart.
#[gpui_kit::test]
fn subagent_cards_do_not_touch(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx);
        s.handle_event(&patch("b", SubagentState::Running), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let [a, b] = [0usize, 1].map(|ix| window.find(("subagent-card", ix)).bounds());
        let gap = b.top() - a.bottom();
        assert!((gap - px(4.)).abs() < px(0.5), "{a:?} {b:?}");
    });
}

/// A background subagent outlives its turn: its card's group and its calls read "Running"
/// until it ends, with the spinner that needs no turn's clock.
#[gpui_kit::test]
fn background_subagent_marks_run_past_the_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, processing_settings("", Processing::Grouped));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.update_model(cx, |m| m.push_user("go"));
        s.handle_event(&patch("bg", SubagentState::Unknown), cx);
        let call = ToolCallView {
            id: "1".into(),
            title: "Read a.txt".into(),
            kind: "read".into(),
            status: ToolStatus::InProgress,
            content: Vec::new(),
            locations: Vec::new(),
            subagent: Some("bg".into()),
        };
        s.handle_event(&SessionEvent::ToolCall(call), cx);
        s.update_model(cx, |m| m.on_turn_ended(&StopReason::EndTurn));
        s.open_drawer(Some("bg".into()), cx);
        s.sync_rows(None, cx);
    });
    for (state, word) in [
        (SubagentState::Unknown, "Running"),
        (SubagentState::Running, "Running"),
        (SubagentState::Stopped, "Stopped"),
    ] {
        session.update(cx, |s, cx| s.handle_event(&patch("bg", state), cx));
        let call = ElementId::from(("step-mark", 2usize));
        assert_eq!(label(call.clone(), cx).as_deref(), Some(word), "{state:?}");
        let turns = cx.update(|window, _| window.within(call).try_find("step-spinner").is_some());
        assert_eq!(turns, word == "Running", "{state:?}");
        if state != SubagentState::Stopped {
            let group = label(("group-mark", 1usize), cx);
            assert_eq!(group.as_deref(), Some(word), "{state:?}");
        }
    }
}

/// Between turns, the time of a subagent left in the background goes on; without one nothing
/// repaints.
#[gpui_kit::test]
fn background_subagent_time_goes_on_between_turns(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.run_until_parked();
    let count = Rc::new(std::cell::Cell::new(0));
    let seen = count.clone();
    cx.update(|_, cx| {
        cx.observe(&session, move |_, _| seen.set(seen.get() + 1))
            .detach()
    });
    let repaints = |cx: &mut VisualTestContext| {
        count.set(0);
        for _ in 0..3 {
            advance(1, cx);
        }
        count.get()
    };
    assert_eq!(repaints(cx), 0);
    for (state, ticks) in [(SubagentState::Running, true), (SubagentState::Done, false)] {
        session.update(cx, |s, cx| s.handle_event(&patch("bg", state), cx));
        cx.run_until_parked();
        assert_eq!(repaints(cx) >= 2, ticks, "{state:?}: {}", count.get());
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_open_flags_start_hidden(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let flags =
        |cx: &mut VisualTestContext| session.read_with(cx, |s, _| (s.subagents_open, s.idle_open));
    assert_eq!(flags(cx), (false, false));
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx)
    });
    assert_eq!(flags(cx), (false, false), "a new subagent opens nothing");
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_one_timer_per_running_subagent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let changes = subagent_changes(&session, cx);
    let timers = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.sub_timers.len());
    session.update(cx, |s, cx| {
        for (id, state) in [
            ("a", SubagentState::Running),
            ("b", SubagentState::Running),
            ("c", SubagentState::NeedsYou),
            ("d", SubagentState::Done),
        ] {
            s.handle_event(&patch(id, state), cx);
        }
    });
    assert_eq!(timers(cx), 2, "Running only");
    session.update(cx, |s, cx| {
        let words = SessionEvent::SubagentSaid {
            id: "a".into(),
            thought: false,
            text: "words".into(),
        };
        s.handle_event(&words, cx)
    });
    assert_eq!(timers(cx), 2, "an event re-arms, it adds none");
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Done), cx)
    });
    assert_eq!(timers(cx), 1, "ended: dropped");

    // No polling: b goes idle once, and nothing wakes after that.
    let before = changes.get();
    advance(60, cx);
    assert_eq!(changes.get(), before + 1);
    advance(3_600, cx);
    assert_eq!(changes.get(), before + 1);

    session.update(cx, |s, cx| s.handle_agent_exited("gone", cx));
    assert_eq!(timers(cx), 0, "the agent exited");
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_idle_transition_sends_one_event(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let changes = subagent_changes(&session, cx);
    let base = |cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| {
            s.handle_event(&patch("c", SubagentState::Running), cx)
        });
        changes.get()
    };
    let announced = base(cx);
    assert_eq!(announced, 1, "added: one event");
    advance(59, cx);
    assert_eq!(changes.get(), announced, "not idle yet");
    advance(1, cx);
    assert_eq!(changes.get(), announced + 1, "idle: one event");
    advance(150, cx);
    assert_eq!(changes.get(), announced + 1, "and only one");

    // A chunk that wakes it from idle moves its row out of the fold: one event. The chunks
    // after that are no structure change and send none; 60 s of silence is one more event.
    session.update(cx, |s, cx| s.handle_event(&said("hi"), cx));
    assert_eq!(changes.get(), announced + 2, "waking it is a state change");
    session.update(cx, |s, cx| s.handle_event(&said("again"), cx));
    assert_eq!(changes.get(), announced + 2, "a chunk sends none");
    advance(59, cx);
    assert_eq!(changes.get(), announced + 2);
    advance(1, cx);
    assert_eq!(changes.get(), announced + 3, "idle again");
}

#[gpui_kit::test]
fn drawer_shows_the_answer_only_for_a_silent_subagent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    silent_subagent(&session, true, cx);
    session.update(cx, |s, cx| s.open_drawer(Some("c".into()), cx));
    assert!(shows("subagent-answer", cx));

    session.update(cx, |s, cx| s.handle_event(&said("found it"), cx));
    wait_until(cx, "its text", |cx| shows(("subagent-text", 0usize), cx));
    assert!(!shows("subagent-answer", cx));
}

#[gpui_kit::test]
fn subagent_words_wake_only_an_open_drawer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    silent_subagent(&session, false, cx);
    session.update(cx, |s, cx| s.handle_event(&said("hi"), cx));
    assert!(session.read_with(cx, |s, _| s.flush.is_none()));

    session.update(cx, |s, cx| {
        s.open_drawer(Some("c".into()), cx);
        s.handle_event(&said(" there"), cx);
    });
    assert!(session.read_with(cx, |s, _| s.flush.is_some()));
    wait_until(cx, "its words", |cx| {
        cx.update(|window, cx| window.render_frame(cx));
        session.read_with(cx, |s, cx| {
            s.sub_texts
                .get(&("c".to_string(), 0))
                .is_some_and(|md| md.state.read(cx).rendered_text().as_str().trim() == "hi there")
        })
    });
}

/// With the drawer open, Esc closes it and the turn runs on; the next Esc stops the turn.
#[gpui_kit::test]
fn esc_closes_the_drawer_not_the_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(
        cx,
        fake_settings("--subagent --background --chunk-delay-ms 300"),
    );
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the subagent", |cx| {
        session.read_with(cx, |s, _| !s.model.subagents.is_empty())
    });
    click_edits(None, ("agent-row", 0usize), cx);
    assert!(shows("subagent-drawer", cx));
    assert_eq!(state(&session, cx), TurnState::Working);

    cx.simulate_keystrokes("escape");
    assert!(!shows("subagent-drawer", cx));
    assert_eq!(state(&session, cx), TurnState::Working);

    cx.simulate_keystrokes("escape");
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
}

/// Review focus 2: Stop on an agent-list row stops that subagent and opens no drawer.
#[gpui_kit::test]
fn a_subagent_stops_from_the_agent_list(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(
        cx,
        fake_settings("--subagent --background --ask-permission"),
    );
    let session = start_session(&workspace, cx);
    send("edit", cx);
    let sub = session.read_with(cx, |s, _| format!("{}-sub", s.id));
    wait_until(cx, "a stoppable subagent", |cx| {
        session.read_with(cx, |s, _| s.model.done && s.model.stoppable(&sub))
    });
    click_edits(None, ("agent-stop", 0usize), cx);
    wait_until(cx, "the subagent stopped", |cx| {
        session.read_with(cx, |s, _| {
            s.model
                .subagents
                .iter()
                .any(|x| x.id == sub && x.state == SubagentState::Stopped)
        })
    });
    session.read_with(cx, |s, _| {
        assert!(s.model.waiting.is_empty());
        assert!(s.drawer.is_none());
    });
    assert_eq!(state(&session, cx), TurnState::Idle);
    assert!(!shows(("agent-stop", 0usize), cx));
}

/// Stop in the drawer's header stops the subagent; the drawer follows its state.
#[gpui_kit::test]
fn a_subagent_stops_from_its_drawer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(
        cx,
        fake_settings("--subagent --background --ask-permission"),
    );
    let session = start_session(&workspace, cx);
    send("edit", cx);
    let sub = session.read_with(cx, |s, _| format!("{}-sub", s.id));
    wait_until(cx, "a stoppable subagent", |cx| {
        session.read_with(cx, |s, _| s.model.done && s.model.stoppable(&sub))
    });
    click_edits(None, ("agent-row", 0usize), cx);
    click_edits(None, "subagent-stop", cx);
    wait_until(cx, "the subagent stopped", |cx| {
        session.read_with(cx, |s, _| {
            s.model
                .subagents
                .iter()
                .any(|x| x.id == sub && x.state == SubagentState::Stopped)
        })
    });
    session.read_with(cx, |s, _| {
        assert_eq!(s.drawer.as_deref(), Some(sub.as_str()));
    });
    assert!(!shows("subagent-stop", cx));
}

/// Review focus 3: a restart clears the subagents, since the agent re-announces its own.
#[gpui_kit::test]
fn restart_clears_the_subagents(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--subagent"));
    let session = start_session(&workspace, cx);
    send("hi", cx);
    wait_until(cx, "the subagent", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && !s.model.subagents.is_empty()
        })
    });
    let sub = session.read_with(cx, |s, _| s.model.subagents[0].id.clone());
    session.update(cx, |s, cx| {
        s.open_drawer(Some(sub), cx);
        super::super::sync_markdown(&mut s.sub_texts, ("stale".to_string(), 0), "x", cx);
    });
    cx.update(|window, cx| session.update(cx, |s, cx| s.load(false, window, cx)));
    wait_until(cx, "the restart", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && s.model.subagents.is_empty()
        })
    });
    session.read_with(cx, |s, _| {
        assert!(s.drawer.is_none());
        assert!(s.sub_texts.is_empty());
    });
}

/// Review focus 1: the drawer closes with its subject: another session shown in the pane,
/// the subagent gone from the model, the session ended.
#[gpui_kit::test]
fn drawer_closes_when_its_subject_goes(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--subagent"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    let sub = session.read_with(cx, |s, _| format!("{}-sub", s.id));
    let open_it = |cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| s.open_drawer(Some(sub.clone()), cx));
        assert!(shows("subagent-drawer", cx));
    };

    open_it(cx);
    let other = start_session(&workspace, cx);
    assert_eq!(agents_at(&session, cx), (None, None), "(a) another session");
    assert!(!other.read_with(cx, |s, _| s.drawer.is_some()));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.show(session.clone(), false, window, cx))
    });

    open_it(cx);
    session.update(cx, |s, _| s.model.subagents.clear());
    assert!(!shows("subagent-drawer", cx), "(b) no subagent");
    assert_eq!(agents_at(&session, cx), (None, None));

    let ix = workspace.read_with(cx, |w, _| w.sessions.iter().position(|s| s == &session));
    reveal_card(ix.unwrap(), cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("open-close", ix.unwrap()), cx);
    });
    cx.run_until_parked();
    assert!(
        workspace.read_with(cx, |w, _| !w.sessions.contains(&session)),
        "(c) ended"
    );
}

/// A draft shown over a session closes that session's drawer, as another session does.
#[gpui_kit::test]
fn a_draft_shown_over_a_session_closes_its_drawer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.simulate_keystrokes("secondary-n");
    let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.show(session.clone(), false, window, cx))
    });
    session.update(cx, |s, cx| {
        let started = Instant::now();
        s.model.subagents.push(Subagent {
            id: "old".into(),
            title: "Earlier task".into(),
            kind: None,
            state: SubagentState::Done,
            used: None,
            started,
            ended: Some(started),
            turn: s.model.turn,
            said: Vec::new(),
            plan: Vec::new(),
            last_event: std::time::Instant::now(),
            can_stop: false,
        });
        s.open_drawer(Some("old".into()), cx);
    });
    assert!(shows("subagent-drawer", cx));

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_draft(draft, window, cx)));
    assert_eq!(agents_at(&session, cx), (None, None));
}

/// The agent's exit parks a live subagent: its clock stops and it shows stopped, not running.
/// A Restart starts over with no subagent, drawer or list cursor.
#[gpui_kit::test]
fn exit_parks_subagents_and_restart_clears_them(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        let patch = SubagentPatch {
            id: "bg".into(),
            title: Some("Background task".into()),
            state: Some(SubagentState::Running),
            ..Default::default()
        };
        s.handle_event(&SessionEvent::Subagent(patch), cx);
        s.open_drawer(Some("bg".into()), cx);
        s.agent_cursor = Some(1);
    });
    session.update(cx, |s, cx| s.handle_agent_exited("gone", cx));
    let ended = session.read_with(cx, |s, _| s.model.subagents[0].ended.is_some());
    assert!(ended, "the clock stops");
    assert!(
        !shows("agent-list", cx),
        "stopped subagent leaves the strip"
    );
    assert_eq!(label("subagent-glyph", cx).as_deref(), Some("Stopped"));

    cx.update(|window, cx| session.update(cx, |s, cx| s.load(false, window, cx)));
    assert!(session.read_with(cx, |s, _| s.model.subagents.is_empty()));
    assert_eq!(agents_at(&session, cx), (None, None));
}

/// A permission card stays above the drawer and answerable.
#[gpui_kit::test]
fn waiting_cards_stay_above_the_drawer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--subagent --ask-permission"));
    let session = start_session(&workspace, cx);
    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
            && session.read_with(cx, |s, _| !s.model.subagents.is_empty())
    });
    click_edits(None, ("agent-row", 0usize), cx);
    assert!(shows("subagent-drawer", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let (waiting, drawer) = (
            window.find("waiting").bounds(),
            window.find("subagent-drawer").bounds(),
        );
        assert!(
            drawer.bottom() <= waiting.top() + px(1.),
            "{drawer:?} {waiting:?}"
        );
        window.click("perm-allow_once", cx);
    });
    wait_until(cx, "the answer", |cx| {
        state(&session, cx) != TurnState::NeedsYou
    });
}

/// In a short pane a tall waiting card leaves the drawer only the room above it: the drawer
/// never rises over the pane's header.
#[gpui_kit::test]
fn drawer_fits_above_a_tall_waiting_card(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--subagent --ask-permission"));
    let session = start_session(&workspace, cx);
    cx.simulate_resize(size(px(900.), px(500.)));
    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
            && session.read_with(cx, |s, _| !s.model.subagents.is_empty())
    });
    // The list gave its place to the card: the subagent's card in the transcript opens it.
    session.update(cx, |s, cx| {
        let id = s.model.subagents[0].id.clone();
        s.open_drawer(Some(id), cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let (transcript, waiting, drawer) = (
            window.find("transcript").bounds(),
            window.find("waiting").bounds(),
            window.find("subagent-drawer").bounds(),
        );
        assert!(
            drawer.top() >= transcript.top(),
            "{drawer:?} {transcript:?} {waiting:?}"
        );
        assert!(drawer.bottom() <= waiting.top() + px(1.));
        assert!(
            drawer.size.height > px(0.),
            "the drawer still shows: {drawer:?}"
        );
        // The rule under its head goes with the body, and never crosses the round corners.
        let rule = window.find("subagent-rule");
        let (line, r) = (rule.bounds(), px(crate::aurora::SHEET_RADIUS));
        assert!(!rule.visible() || line.bottom() <= drawer.bottom());
        assert!(line.left() >= drawer.left() + r && line.right() <= drawer.right() - r);
    });
}

/// The strip over the prompt shows only while a subagent lives, and the transcript shows one
/// line saying how many work; both disappear once the subagent finishes.
#[gpui_kit::test]
fn agent_list_shows_main_and_subagents(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    assert!(!shows("agent-list", cx));
    assert!(!shows("subagents-working", cx));

    session.update(cx, |s, cx| {
        s.handle_event(&patch("sub", SubagentState::Running), cx);
        if let Some(sub) = s.model.subagents.iter_mut().find(|x| x.id == "sub") {
            sub.title = "Explore the code".into();
            sub.kind = Some("Explore".into());
        }
        cx.notify();
    });
    let main = label("agent-main", cx).unwrap_or_default();
    assert!(main.starts_with("fake, "), "named after the agent: {main}");
    assert!(!shows("agent-hint", cx));
    assert_eq!(
        label("subagents-working", cx).as_deref(),
        Some("1 subagent working. Open summary")
    );
    let row_label = cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .find(("agent-row", 0usize))
            .label()
            .map(str::to_owned)
    });
    let row_label = row_label.unwrap_or_default();
    assert!(
        row_label.starts_with("Explore") && row_label.contains("Explore the code"),
        "{row_label}"
    );

    session.update(cx, |s, cx| {
        s.handle_event(&patch("sub", SubagentState::Done), cx);
    });
    assert!(!shows("agent-list", cx), "done subagent hides the strip");
    assert!(
        !shows("subagents-working", cx),
        "done subagent hides the line"
    );
}

/// In a pane too short for both, the strip gives its place to a card that waits, and comes back
/// once it is answered.
#[gpui_kit::test]
fn the_strip_gives_way_to_a_card_in_a_short_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    session.update(cx, |s, cx| {
        for id in ["a", "b", "c", "d"] {
            s.handle_event(&patch(id, SubagentState::Running), cx);
        }
    });
    ask(&session, 100, &THREE, cx);
    assert!(shows("agent-list", cx), "there is room for both");
    cx.simulate_resize(size(px(1440.), px(520.)));
    cx.run_until_parked();
    shows("agent-list", cx); // the height counts from the next frame
    assert!(!shows("agent-list", cx));
    assert!(
        shows("subagents-working", cx),
        "the transcript says it still"
    );
    click_edits(None, "perm-allow_once", cx);
    assert!(shows("agent-list", cx));
}

/// The strip hides while Summary is on screen, while the transcript's working line and an open
/// drawer stay. Clicking the working line emits `ChatEvent::Tool(Tool::Summary)`.
#[gpui_kit::test]
fn strip_hides_when_summary_is_open_and_drawer_stays(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx);
        s.handle_event(&patch("b", SubagentState::Running), cx);
        s.open_drawer(Some("a".into()), cx);
    });
    assert!(shows("agent-list", cx));
    assert!(shows("subagent-drawer", cx));
    assert_eq!(
        label("subagents-working", cx).as_deref(),
        Some("2 subagents working. Open summary")
    );

    let tools = Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = tools.clone();
    cx.update(|_, cx| {
        cx.subscribe(&session, move |_, event: &ChatEvent, _| {
            if let ChatEvent::Tool(tool) = event {
                seen.borrow_mut().push(*tool);
            }
        })
        .detach()
    });
    click_edits(None, "subagents-working", cx);
    assert_eq!(*tools.borrow(), [crate::tools::Tool::Summary]);

    // Clicking the working line opened Summary: the strip hides while the line and drawer stay.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
    });
    assert!(workspace.read_with(cx, |w, cx| w.inspector_shown(cx)));
    assert!(!shows("agent-list", cx), "Summary open hides the strip");
    assert!(shows("subagents-working", cx), "working line stays");
    assert!(shows("subagent-drawer", cx), "drawer stays open");
}

/// The line that says how many work ends the transcript: against a log, 12 px under words, and it
/// takes no room once none works.
#[gpui_kit::test]
fn the_working_line_ends_the_transcript(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--reply ok"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx);
    });
    let gap = |cx: &mut VisualTestContext| {
        let last = session.read_with(cx, |s, _| s.model.items.len() - 1);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let row = window.find(("row", last)).bounds();
            let line = window.find("subagents-working").bounds();
            assert_eq!(line.left(), row.left() - px(9.), "its icon is on the edge");
            line.top() - row.bottom()
        })
    };
    assert_eq!(gap(cx), px(0.), "against the subagent's own line");
    session.update(cx, |s, cx| {
        let ix = s.update_model(cx, |m| m.push_user("and now"));
        s.sync_rows(Some(ix), cx);
        cx.notify();
    });
    assert_eq!(gap(cx), px(12.));
    // The cursor in the strip goes back to the prompt when Summary takes the strip's place.
    cx.simulate_keystrokes("down");
    assert_eq!(agents_at(&session, cx).0, Some(0));
    session.update(cx, |s, cx| {
        s.summary_open = true;
        s.prune_agents();
        cx.notify();
    });
    assert_eq!(agents_at(&session, cx).0, None);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Done), cx);
    });
    assert!(!shows("subagents-working", cx));
}

/// Review focus 2: past six rows the list keeps six rows' height and scrolls.
#[gpui_kit::test]
fn agent_list_caps_at_six_rows(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        for i in 0..8 {
            s.model.subagents.push(Subagent {
                id: format!("s{i}"),
                title: format!("Task {i}"),
                kind: Some("Explore".into()),
                state: SubagentState::Running,
                used: None,
                started: Instant::now(),
                ended: None,
                turn: 0,
                said: Vec::new(),
                plan: Vec::new(),
                last_event: std::time::Instant::now(),
                can_stop: false,
            });
        }
        cx.notify();
    });
    let bounds = |id: ElementId, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds()
        })
    };
    let list = bounds("agent-list".into(), cx);
    let (first, sixth) = (
        bounds("agent-main".into(), cx),
        bounds(("agent-row", 4usize).into(), cx),
    );
    assert!(
        (list.top() - first.top()).abs() < px(0.5),
        "{list:?} {first:?}"
    );
    assert!(
        (list.bottom() - sixth.bottom()).abs() < px(0.5),
        "{list:?} {sixth:?}"
    );
    let last = ElementId::from(("agent-row", 7usize));
    assert!(bounds(last.clone(), cx).top() >= list.bottom());
    cx.update(|window, cx| {
        let delta = gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-400.)));
        window.scroll("agent-list", delta, cx);
    });
    let row = bounds(last, cx);
    assert!(
        row.bottom() <= list.bottom() + px(0.5) && row.top() >= list.top(),
        "the list did not scroll: {row:?} {list:?}"
    );
}

/// From an empty prompt ↓ enters the list at `main`, ↓/↑ move, Enter opens the row's drawer
/// without sending, ↑ from `main` goes back to the prompt and Esc leaves the list; with text
/// in the prompt ↓ stays in it.
#[gpui_kit::test]
fn arrow_down_enters_the_list(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let sub = "live-sub".to_string();
    session.update(cx, |s, cx| {
        s.handle_event(&patch(&sub, SubagentState::Running), cx);
    });

    cx.simulate_keystrokes("down");
    assert_eq!(agents_at(&session, cx), (Some(0), None));
    assert!(shows("agent-hint", cx));
    cx.simulate_keystrokes("down down");
    assert_eq!(
        agents_at(&session, cx),
        (Some(1), None),
        "past the last row"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(agents_at(&session, cx), (Some(1), Some(sub.clone())));
    assert!(user_texts(&session, cx).is_empty(), "Enter sent a prompt");
    cx.simulate_keystrokes("up up");
    assert_eq!(agents_at(&session, cx), (None, Some(sub)));
    assert!(!shows("agent-hint", cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(agents_at(&session, cx), (None, None));

    cx.simulate_input("x");
    cx.simulate_keystrokes("down");
    assert_eq!(agents_at(&session, cx), (None, None));
    assert_eq!(typed(&session, cx), "x");
}

/// A click on a subagent's row opens its drawer, a second click closes it, and so does a
/// click on `main`.
#[gpui_kit::test]
fn clicks_open_and_close_the_drawer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let sub = "live-sub".to_string();
    session.update(cx, |s, cx| {
        s.handle_event(&patch(&sub, SubagentState::Running), cx);
    });
    let row = ("agent-row", 0usize);

    click_edits(None, row, cx);
    assert_eq!(agents_at(&session, cx), (None, Some(sub.clone())));
    click_edits(None, row, cx);
    assert_eq!(agents_at(&session, cx), (None, None));
    click_edits(None, row, cx);
    assert_eq!(agents_at(&session, cx), (None, Some(sub)));
    click_edits(None, "agent-main", cx);
    assert_eq!(agents_at(&session, cx), (None, None));
}

/// A drawer still showing (its subagent is in the model, though from an earlier turn) is closed by
/// the first Esc, which keeps the turn; the second stops it.
#[gpui_kit::test]
fn escape_closes_a_visible_drawer_then_stops_the_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(&slow_reply(200, 20)));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        let started = Instant::now();
        s.model.subagents.push(Subagent {
            id: "old".into(),
            title: "Earlier task".into(),
            kind: Some("Explore".into()),
            state: SubagentState::Done,
            used: None,
            started,
            ended: Some(started),
            turn: s.model.turn,
            said: Vec::new(),
            plan: Vec::new(),
            last_event: std::time::Instant::now(),
            can_stop: false,
        });
        s.open_drawer(Some("old".into()), cx);
    });

    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(agents_at(&session, cx), (None, None));
    assert_eq!(
        state(&session, cx),
        TurnState::Working,
        "the first Esc kept the turn"
    );
    cx.simulate_keystrokes("escape");
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let cancelled = ChatItem::Notice {
        text: "Cancelled".into(),
        kind: NoticeKind::Info,
    };
    let last = session.read_with(cx, |s, _| s.model.items.last().cloned());
    assert_eq!(last, Some(cancelled), "the second Esc stops the turn");
    assert_eq!(agents_at(&session, cx), (None, None));
}

/// Esc in the agent list only leaves it: the turn runs on to its end.
#[gpui_kit::test]
fn escape_leaves_the_agent_list_before_stopping(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flags = format!("--subagent {}", slow_reply(20, 50));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);

    session.update(cx, |s, cx| {
        s.handle_event(&patch("live", SubagentState::Running), cx);
    });
    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    cx.simulate_keystrokes("down");
    assert_eq!(agents_at(&session, cx), (Some(0), None));
    cx.simulate_keystrokes("escape");
    assert_eq!(agents_at(&session, cx), (None, None));
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let words: Vec<String> = (0..20).map(|i| format!("w{i}")).collect();
    assert_eq!(last_agent_text(&session, cx), Some(words.join(" ")));
}
