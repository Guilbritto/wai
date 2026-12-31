//! Permission, question and script cards, their keys, and the notifications of an answer.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Entity, TestAppContext, VisualTestContext, px, size};
use wai_agent::{
    ChoiceKind, PermissionChoice, PermissionRequest, SessionEvent, SubagentState, ToolCallView,
    ToolStatus,
};

use super::{
    THREE, agents_at, ask, click_edits, label, last_agent_text, patch, send, shows, start_session,
    state, turn, typed,
};
use crate::chat::model::{ChatItem, NoticeKind, TurnState, UNSUPPORTED_QUESTION};
use crate::chat::{ChatEvent, ChatSession};
use crate::notify;
use crate::workspace::tests::{fake_settings, history_settings, load_history, open, wait_until};

#[gpui_kit::test]
fn permission_card_buttons_answer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_session(&workspace, cx);

    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert!(session.read_with(cx, |s, _| {
        !s.model
            .items
            .iter()
            .any(|i| matches!(i, ChatItem::Permission { .. }))
    }));
    let id = top_request(&session, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .within("waiting")
                .try_find("perm-allow_once")
                .is_some(),
            "the card is pinned"
        );
        let bounds = |id: &'static str| window.find(id).bounds();
        let (waiting, list, status) = (
            bounds("waiting"),
            bounds("transcript"),
            bounds("turn-status"),
        );
        let card = window.find(("waiting-permission", id)).bounds();
        // O1: the stack lies over the list's bottom; the card is as far from the last row as
        // from the status line.
        assert!(
            list.top() < waiting.top(),
            "{waiting:?} is not over {list:?}"
        );
        assert_eq!(waiting.bottom(), list.bottom());
        assert_eq!(card.top() - waiting.top(), px(20.));
        assert_eq!(status.top() - card.bottom(), px(20.));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("perm-allow_once", cx);
    });

    wait_until(cx, "the answer", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let reply = last_agent_text(&session, cx).unwrap_or_default();
    assert!(reply.starts_with("chose:"), "{reply}");
    let items = session.read_with(cx, |s, _| s.model.items.clone());
    let card = items
        .iter()
        .position(|i| matches!(i, ChatItem::Permission { .. }))
        .unwrap();
    assert!(matches!(&items[card + 1], ChatItem::Agent { text } if text.starts_with("chose:")));
    assert!(shows(("permission", card), cx), "the closed line");
    assert!(!shows("waiting", cx));
    let answered = session.read_with(cx, |s, _| {
        s.model.items.iter().find_map(|item| match item {
            ChatItem::Permission { answered, .. } => answered.clone(),
            _ => None,
        })
    });
    assert_eq!(answered.as_deref(), Some("Yes"));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("perm-allow_once").is_none(), "buttons stay");
    });
}

/// The choice rows and the icon-only Stop are named for assistive tech: the rows' text is a
/// child, not a button label.
#[gpui_kit::test]
fn permission_choices_have_names(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_session(&workspace, cx);

    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let label = |id: &'static str| window.find(id).label().map(str::to_owned);
        assert_eq!(label("perm-allow_once").as_deref(), Some("Yes"));
        assert_eq!(label("perm-reject_once").as_deref(), Some("No"));
        assert_eq!(label("stop").as_deref(), Some("Stop"));
    });
}

/// The id of the oldest waiting request.
fn top_request(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> u64 {
    session.read_with(cx, |s, _| match s.model.waiting.first() {
        Some(ChatItem::Permission { request, .. }) => request.id,
        Some(ChatItem::Question { request, .. }) => request.id,
        other => panic!("no request: {other:?}"),
    })
}

/// The key each button of request `id` shows, in the agent's order; "" for none.
fn keys_shown(id: u64, cx: &mut VisualTestContext) -> [String; 3] {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let card = window.within(("waiting-permission", id));
        [1, 2, 3].map(|n| {
            let key = card.try_find(format!("perm-key-{n}"));
            key.and_then(|k| k.label().map(str::to_owned))
                .unwrap_or_default()
        })
    })
}

/// Each button of the top card shows its key, inside it at any width, and keeps its choice's
/// name; the cards under it show none.
#[gpui_kit::test]
fn permission_buttons_show_their_keys(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    ask(&session, 100, &THREE, cx);
    ask(&session, 101, &THREE, cx);
    assert_eq!(keys_shown(100, cx), ["1", "↩", "Esc"]);
    assert_eq!(keys_shown(101, cx), ["", "", ""]);
    for width in [1200., 760., 560.] {
        cx.simulate_resize(size(px(width), px(700.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let card = window.within(("waiting-permission", 100u64));
            for (n, id, name, tip) in [
                (1, "perm-allow_always", "Always Allow", "Press 1"),
                (2, "perm-allow_once", "Allow", "Press Return or 2"),
                (3, "perm-reject_once", "Reject", "Press Esc or 3"),
            ] {
                let button = card.find(id);
                let key = card.find(format!("perm-key-{n}")).bounds();
                assert_eq!(button.label(), Some(name));
                assert_eq!(button.description(), Some(tip));
                let button = button.bounds();
                assert!(
                    key.left() > button.left() && key.right() < button.right(),
                    "{width}, {id}: {key:?} {button:?}"
                );
            }
        });
    }
}

/// A key shows only while it works: with text in the box only Esc does; with a drawer open it
/// closes that; in a split only the pane in front has them.
#[gpui_kit::test]
fn permission_keys_show_only_while_they_work(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    ask(&session, 100, &THREE, cx);
    let (all, none) = (["1", "↩", "Esc"], ["", "", ""]);
    cx.simulate_input("a");
    assert_eq!(keys_shown(100, cx), ["", "", "Esc"], "the others type");
    cx.simulate_keystrokes("backspace");
    assert_eq!(keys_shown(100, cx), all);
    cx.simulate_input("/");
    assert_eq!(keys_shown(100, cx), none, "Esc closes the menu");
    cx.simulate_keystrokes("backspace");
    session.update(cx, |s, cx| {
        s.handle_event(&patch("a", SubagentState::Running), cx);
        s.open_drawer(Some("a".into()), cx);
    });
    assert_eq!(keys_shown(100, cx), none, "Esc closes the drawer");
    assert!(!shows("turn-status-time", cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(agents_at(&session, cx), (None, None));
    assert_eq!(keys_shown(100, cx), all);
    session.update_in(cx, |s, window, cx| s.start_header_rename(window, cx));
    assert_eq!(keys_shown(100, cx), none, "Esc leaves the title as it was");
    cx.simulate_keystrokes("escape");
    assert_eq!(keys_shown(100, cx), all);

    let other = start_session(&workspace, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(session.clone(), true, window, cx)));
    ask(&other, 200, &THREE, cx);
    for front in [session, other] {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                let at = (w.panes.iter()).position(|p| p.session() == Some(&front));
                w.focus_pane(at.expect("a pane"), window, cx)
            })
        });
        cx.run_until_parked();
        shows(("waiting-permission", 100u64), cx); // the panes learn which is in front as the window draws
        let shown = [100, 200].map(|id| keys_shown(id, cx));
        let first = front.read_with(cx, |s, _| match &s.model.waiting[0] {
            ChatItem::Permission { request, .. } => request.id == 100,
            _ => false,
        });
        let want = if first { [all, none] } else { [none, all] };
        assert_eq!(shown, want);
    }
}

/// The key a button shows is the one that picks it, and a digit picks by the agent's order. Esc
/// rejects, and the turn runs on.
#[gpui_kit::test]
fn keys_answer_the_top_request(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_session(&workspace, cx);
    for (key, button, shown, chosen) in [
        ("enter", "perm-allow_once", "↩", "allow-once"),
        ("escape", "perm-reject_once", "Esc", "reject-once"),
        ("1", "perm-allow_once", "↩", "allow-once"),
        ("2", "perm-allow_always", "2", "allow-always"),
        ("3", "perm-reject_once", "Esc", "reject-once"),
    ] {
        send("edit", cx);
        wait_until(cx, "the permission card", |cx| {
            state(&session, cx) == TurnState::NeedsYou
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            let button = window.within(button);
            let mark = [1, 2, 3].map(|n| button.try_find(format!("perm-key-{n}")));
            let mark = mark.into_iter().flatten().next().expect("a key");
            assert_eq!(mark.label(), Some(shown));
        });
        cx.simulate_keystrokes(key);
        wait_until(cx, "the turn's end", |cx| {
            state(&session, cx) == TurnState::Idle
        });
        let reply = last_agent_text(&session, cx).unwrap_or_default();
        assert_eq!(reply, format!("chose:{chosen}"), "{key}");
        assert!(
            session.read_with(cx, |s, _| s.model.done),
            "{key} stopped it"
        );
    }
}

/// Esc cancels the question on top, and the turn runs on.
#[gpui_kit::test]
fn escape_cancels_the_top_question(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-question"));
    let session = start_session(&workspace, cx);
    send("ask", cx);
    wait_until(cx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert!(!shows("turn-status-time", cx));
    cx.update(|window, _| {
        let key = window.within("question-cancel").find("question-key");
        assert_eq!(key.label(), Some("Esc"));
        // The two ways out say how they differ.
        for (id, name, tip) in [
            (
                "question-cancel",
                "Cancel",
                "Close the question and stop the step that asked it",
            ),
            (
                "question-decline",
                "Decline",
                "Skip the question: the agent goes on without an answer",
            ),
        ] {
            let button = window.find(id);
            assert_eq!(button.label(), Some(name));
            assert_eq!(button.description(), Some(tip));
        }
    });
    cx.simulate_keystrokes("escape");
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let reply = last_agent_text(&session, cx);
    assert_eq!(reply.as_deref(), Some("answered:cancelled"));
    assert!(session.read_with(cx, |s, _| s.model.done));
}

/// A request reads as a question and, under it, what it is about: a command without its quotes, or
/// the agent's own words. A subagent asks under its own name.
#[gpui_kit::test]
fn a_request_says_who_asks_and_what_for(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.handle_event(&patch("Explore", SubagentState::Running), cx);
        let call = ToolCallView {
            id: "run".into(),
            title: "`cargo test`".into(),
            kind: "execute".into(),
            status: ToolStatus::Pending,
            content: Vec::new(),
            locations: Vec::new(),
            subagent: None,
        };
        s.handle_event(&SessionEvent::ToolCall(call), cx);
    });
    let agent = session.read_with(cx, |s, _| wai_settings::agent_label(&s.agent));
    for (call, title, subagent, question, about) in [
        (
            "run",
            "`cargo test`",
            None,
            format!("{agent} wants to run a command"),
            Some("cargo test"),
        ),
        (
            "other",
            "Fetch example.com",
            None,
            format!("{agent} wants your approval"),
            Some("Fetch example.com"),
        ),
        (
            "run",
            "`cargo test`",
            Some("Explore"),
            "Explore wants to run a command".into(),
            Some("cargo test"),
        ),
        (
            "other",
            "",
            None,
            format!("{agent} wants your approval"),
            None,
        ),
    ] {
        let request = PermissionRequest {
            id: 7,
            session: String::new(),
            tool_call_id: call.into(),
            title: title.into(),
            diff: None,
            subagent: subagent.map(str::to_string),
            options: Vec::new(),
        };
        session.update(cx, |s, cx| s.handle_permission(request, cx));
        let shown = label(format!("sheet-title-{question}"), cx);
        assert_eq!(shown.as_ref(), Some(&question));
        assert_eq!(label("card-about", cx).as_deref(), about);
        session.update(cx, |s, cx| s.handle_permission_resolved(7, cx));
    }
}

/// Every card is on the transcript's column, its words and buttons on one left edge, the filled
/// button last.
#[gpui_kit::test]
fn cards_are_on_the_column_and_their_buttons_at_the_left(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--reply ok"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    cx.simulate_resize(size(px(1800.), px(900.)));
    let four = [
        (ChoiceKind::AllowOnce, "Allow"),
        (ChoiceKind::RejectAlways, "Never"),
        (ChoiceKind::AllowAlways, "Always"),
        (ChoiceKind::RejectOnce, "Reject"),
    ];
    ask(&session, 100, &four, cx);
    let (tx, _rx) = smol::channel::bounded(1);
    session.update(cx, |s, cx| s.ask_script(setup_ask(), tx, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let bounds = |id: ElementId| window.find(id).bounds();
        let column = bounds(("row", 0usize).into());
        assert_eq!(column.size.width, px(700.));
        let request = bounds(("waiting-permission", 100u64).into());
        let script = bounds(("waiting-script", 1usize).into());
        for (card, title, buttons) in [
            (
                request,
                "card-about".into(),
                &[
                    "perm-reject_always",
                    "perm-reject_once",
                    "perm-allow_always",
                    "perm-allow_once",
                ][..],
            ),
            (
                script,
                format!("sheet-title-{}", setup_ask().kind.title()),
                &["script-dont-run", "script-always", "script-run-once"],
            ),
        ] {
            assert_eq!(
                (card.left(), card.size.width),
                (column.left(), column.size.width)
            );
            let words = bounds(title.into());
            let row: Vec<_> = (buttons.iter()).map(|&id| bounds(id.into())).collect();
            assert_eq!(row[0].left(), words.left(), "{buttons:?}");
            for two in row.windows(2) {
                assert_eq!(two[1].left() - two[0].right(), px(8.), "{buttons:?}");
                assert_eq!(two[1].top(), two[0].top(), "{buttons:?}");
            }
        }
    });
}

/// In a pane narrower than its button, a request's long choice is cut inside the card.
#[gpui_kit::test]
fn long_choices_stay_inside_the_card(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.simulate_resize(size(px(760.), px(640.)));
    let long = "Yes, and don't ask again for commands that start with cargo test in this folder";
    ask(
        &session,
        100,
        &[(ChoiceKind::AllowAlways, long), THREE[1]],
        cx,
    );
    cx.update(|window, _| {
        let card = window.find(("waiting-permission", 100u64)).bounds();
        for id in ["perm-allow_always", "perm-allow_once"] {
            let button = window.find(id).bounds();
            assert!(
                button.left() >= card.left() && button.right() <= card.right(),
                "{id}: {button:?} leaves {card:?}"
            );
        }
    });
}

/// However short or narrow its pane, a waiting card is as wide as the message box and all its
/// buttons are in view: what they answer scrolls over them.
#[gpui_kit::test]
fn a_waiting_card_never_hides_its_buttons(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--reply ok --ask-question"));
    let session = start_session(&workspace, cx);
    let whole =
        |card: (&'static str, u64), buttons: &[&'static str], cx: &mut VisualTestContext| {
            for (w, h) in [(1512., 982.), (760., 640.), (620., 520.), (760., 400.)] {
                cx.simulate_resize(size(px(w), px(h)));
                cx.run_until_parked();
                cx.update(|window, cx| {
                    // The heights count from the next frames.
                    for _ in 0..3 {
                        window.render_frame(cx);
                    }
                    let stack = window.find("waiting").bounds();
                    let pane = window.find("transcript").bounds();
                    assert!(stack.top() >= pane.top() && stack.bottom() <= pane.bottom());
                    let bounds = match card.0 {
                        "waiting-script" => window.find((card.0, card.1 as usize)).bounds(),
                        _ => window.find(card).bounds(),
                    };
                    let composer = window.find("prompt-box").bounds();
                    assert_eq!(
                        (bounds.left(), bounds.size.width),
                        (composer.left(), composer.size.width)
                    );
                    for &id in buttons {
                        let button = window.find(id).bounds();
                        assert!(
                            button.top() >= stack.top() && button.bottom() <= stack.bottom(),
                            "{w}x{h}, {id}: {button:?} is not in {stack:?}"
                        );
                    }
                });
            }
            // In the last one the words do not fit: they scroll.
            assert!(session.read_with(cx, |s, _| s.card_scroll[0].max_offset().y > px(0.)));
        };
    let four = [
        (ChoiceKind::AllowOnce, "Allow Once"),
        (ChoiceKind::RejectAlways, "Reject Always"),
        (ChoiceKind::AllowAlways, "Allow Always"),
        (ChoiceKind::RejectOnce, "Reject"),
    ];
    let id = 100;
    ask(&session, id, &four, cx);
    session.update(cx, |s, cx| {
        if let Some(ChatItem::Permission { request, .. }) = s.model.waiting.first_mut() {
            request.title = "cargo test --workspace\n".repeat(20);
        }
        cx.notify();
    });
    let buttons = [
        "perm-reject_always",
        "perm-reject_once",
        "perm-allow_always",
        "perm-allow_once",
    ];
    whole(("waiting-permission", id), &buttons, cx);
    click_edits(None, "perm-allow_once", cx);
    assert!(!shows("waiting", cx));

    let (tx, _rx) = smol::channel::bounded(1);
    session.update(cx, |s, cx| s.ask_script(setup_ask(), tx, cx));
    let buttons = ["script-dont-run", "script-always", "script-run-once"];
    whole(("waiting-script", 0), &buttons, cx);
    click_edits(None, "script-dont-run", cx);
    assert!(!shows("waiting", cx));

    send("ask", cx);
    wait_until(cx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    let id = top_request(&session, cx);
    let buttons = ["question-cancel", "question-decline", "question-submit"];
    whole(("waiting-question", id), &buttons, cx);
}

/// Submit waits for the required choice; then the answer reaches the agent.
#[gpui_kit::test]
fn question_card_submits_choice(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-question"));
    let session = start_session(&workspace, cx);

    send("ask", cx);
    wait_until(cx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert!(cx.update(|w, cx| {
        w.render_frame(cx);
        w.within("waiting").try_find("question-submit").is_some()
    }));
    let id = top_request(&session, cx);
    cx.update(|window, _| {
        let bounds = |id: ElementId| window.find(id).bounds();
        let card = bounds(("waiting-question", id).into());
        let button = |name: &str| bounds(format!("question-{name}").into());
        let row = ["cancel", "decline", "submit"].map(button);
        // As the permission card's: under its words, 28 px high, the main one last.
        assert!(
            row[0].right() < row[1].left() && row[1].right() < row[2].left(),
            "{row:?}"
        );
        assert!(
            row.iter().all(|b| b.size.height == px(crate::campo::H)),
            "{row:?}"
        );
        let field = bounds(("field-title", 0usize).into());
        assert_eq!(row[0].left(), field.left());
        assert_eq!(field.left() - card.left(), px(18.));
    });
    cx.update(|window, cx| window.click("question-submit", cx));
    assert_eq!(
        state(&session, cx),
        TurnState::NeedsYou,
        "submitted unanswered"
    );
    cx.update(|window, cx| window.within("field-color").click(1usize, cx)); // blue
    cx.update(|window, cx| window.click("question-submit", cx));

    wait_until(cx, "the answer", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    let reply = last_agent_text(&session, cx).unwrap_or_default();
    assert!(
        reply.starts_with("answered:") && reply.contains(r#""color":"blue""#),
        "{reply}"
    );
    let answered = session.read_with(cx, |s, _| {
        s.model.items.iter().find_map(|item| match item {
            ChatItem::Question { answered, .. } => answered.clone(),
            _ => None,
        })
    });
    assert_eq!(answered.as_deref(), Some("Answered: Blue"));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("question-submit").is_none(), "form stays");
    });
}

/// R23: a form with a field wai cannot show is declined, and the chat says so.
#[gpui_kit::test]
fn unsupported_question_is_declined_with_notice(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-unsupported-question"));
    let session = start_session(&workspace, cx);

    send("ask", cx);
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    assert_eq!(
        last_agent_text(&session, cx).as_deref(),
        Some("answered:declined")
    );
    let items = session.read_with(cx, |s, _| s.model.items.clone());
    let notice = ChatItem::Notice {
        text: UNSUPPORTED_QUESTION.into(),
        kind: NoticeKind::Info,
    };
    assert!(items.contains(&notice), "{items:?}");
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, ChatItem::Question { .. })),
        "{items:?}"
    );
}

/// Review focus 1: with the prompt box empty, 1–9 answer the top card, the oldest; a click
/// answers the card it is on; with text in the box, a digit types.
#[gpui_kit::test]
fn number_keys_answer_the_top_permission_card(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let request = |id: u64, session: String| PermissionRequest {
        id,
        session,
        tool_call_id: "t".into(),
        title: format!("Run {id}"),
        diff: None,
        subagent: None,
        options: vec![
            PermissionChoice {
                id: "y".into(),
                name: "Yes".into(),
                kind: ChoiceKind::AllowOnce,
            },
            PermissionChoice {
                id: "n".into(),
                name: "No".into(),
                kind: ChoiceKind::RejectOnce,
            },
        ],
    };
    // The broker never asked these: an answer fails, and the card closes as Cancelled.
    let closed = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            (s.model.items.iter())
                .filter_map(|i| match i {
                    ChatItem::Permission { request, .. } => Some(request.id),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    session.update(cx, |s, cx| {
        let id = s.id.clone();
        s.handle_permission(request(100, id.clone()), cx);
        s.handle_permission(request(101, id), cx);
    });
    // Return still down from sending the message allows nothing.
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    assert!(closed(cx).is_empty());
    cx.simulate_keystrokes("2");
    assert_eq!(closed(cx), [100]);
    assert_eq!(typed(&session, cx), "");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .within(("waiting-permission", 101u64))
            .click("perm-allow_once", cx);
    });
    assert_eq!(closed(cx), [100, 101]);
    session.update(cx, |s, cx| {
        let id = s.id.clone();
        s.handle_permission(request(102, id), cx)
    });
    cx.simulate_input("a");
    cx.simulate_keystrokes("1");
    assert_eq!(typed(&session, cx), "a1");
    assert_eq!(closed(cx), [100, 101]);
}

/// Puts the window in the background, as when the user switched to another app.
fn deactivate(cx: &mut VisualTestContext) {
    cx.deactivate_window();
    assert!(!cx.update(|window, _| window.is_window_active()));
}

/// R13: a turn that finishes (`EndTurn`) in the background says so.
#[gpui_kit::test]
fn finished_turn_notifies_in_background(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    deactivate(cx);

    send("hi", cx);
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    let sent = notify::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].0.ends_with(" finished"), "{sent:?}");
    assert_eq!(sent[0].1, "Hello from fake agent");
}

/// R13: a cancelled turn is not "done".
#[gpui_kit::test]
fn cancelled_turn_does_not_notify(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let reply: Vec<String> = (0..200).map(|i| format!("w{i}")).collect();
    let flags = format!("--reply '{}' --chunk-delay-ms 20", reply.join(" "));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    deactivate(cx);

    send("go", cx);
    wait_until(cx, "the first chunk", |cx| {
        last_agent_text(&session, cx).is_some()
    });
    cx.simulate_keystrokes("escape");
    wait_until(cx, "the cancel", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    assert_eq!(notify::sent(), []);
}

/// R13: loading a session (a history row now, a restore at launch in 1.9) replays it; that
/// is not a finished turn.
#[gpui_kit::test]
fn loaded_session_does_not_notify(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(1));
    let rows = load_history(&workspace, 1, cx);
    deactivate(cx);

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let session = workspace.read_with(cx, |w, _| w.panes[0].session().cloned().unwrap());
    wait_until(cx, "the replay", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle && s.model.items.len() == 2
        })
    });
    assert_eq!(notify::sent(), []);
}

/// With a card waiting, a digit typed while a bar picker (not the prompt) has focus does
/// not answer it.
#[gpui_kit::test]
fn digits_do_not_answer_a_card_from_outside_the_prompt(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--models"));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        let id = s.id.clone();
        let request = PermissionRequest {
            id: 100,
            session: id,
            tool_call_id: "t".into(),
            title: "Run".into(),
            diff: None,
            subagent: None,
            options: vec![PermissionChoice {
                id: "y".into(),
                name: "Yes".into(),
                kind: ChoiceKind::AllowOnce,
            }],
        };
        s.handle_permission(request, cx);
    });
    let waiting =
        |cx: &mut VisualTestContext| session.read_with(cx, |s, _| !s.model.waiting.is_empty());
    cx.update(|window, cx| window.blur(cx));
    cx.simulate_keystrokes("1");
    assert!(waiting(cx), "a digit outside the prompt answered the card");
}

/// What a session reported for extensions: its card events as `(event, id, detail)`, and the
/// transcript rows it said changed.
#[derive(Default)]
struct Reported {
    cards: Vec<(&'static str, u64, Option<String>)>,
    rows: Vec<usize>,
}

fn reported(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Rc<RefCell<Reported>> {
    let seen = Rc::new(RefCell::new(Reported::default()));
    let log = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(session, move |_, event: &ChatEvent, _| {
            let mut log = log.borrow_mut();
            let card = match event {
                ChatEvent::ItemsChanged(ix) => return log.rows.push(*ix),
                ChatEvent::PermissionAsked(id) => ("permission_asked", *id, None),
                ChatEvent::PermissionAnswered { id, option } => {
                    ("permission_answered", *id, option.clone())
                }
                ChatEvent::QuestionAsked(id) => ("question_asked", *id, None),
                ChatEvent::QuestionAnswered { id, answer } => {
                    ("question_answered", *id, Some(answer.to_string()))
                }
                _ => return,
            };
            log.cards.push(card);
        })
        .detach()
    });
    seen
}

/// The index of the first permission or question card among the closed rows.
fn closed_card(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> usize {
    session.read_with(cx, |s, _| {
        (s.model.items.iter())
            .position(|i| matches!(i, ChatItem::Permission { .. } | ChatItem::Question { .. }))
            .expect("a closed card")
    })
}

/// HOST-04/06, QST-01/03: a card opening and a click closing it are reported with the chosen
/// option (or the answer's kind), and the rows they touched with them.
#[gpui_kit::test]
fn remote_card_events_follow_clicks(cx: &mut TestAppContext, qx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_session(&workspace, cx);
    let seen = reported(&session, cx);
    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    // The waiting card follows the closed rows.
    let waiting = session.read_with(cx, |s, _| s.model.items.len());
    assert_eq!(seen.borrow().cards, [("permission_asked", 1, None)]);
    assert!(
        seen.borrow().rows.contains(&waiting),
        "{:?}",
        seen.borrow().rows
    );
    seen.borrow_mut().rows.clear();

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("perm-allow_once", cx);
    });
    wait_until(cx, "the answer", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        seen.borrow().cards,
        [
            ("permission_asked", 1, None),
            ("permission_answered", 1, Some("allow-once".into())),
        ]
    );
    let (card, last) = (
        closed_card(&session, cx),
        session.read_with(cx, |s, _| s.model.items.len() - 1),
    );
    let rows = &seen.borrow().rows;
    assert!(rows.contains(&card), "the closed card's row: {rows:?}");
    assert!(rows.contains(&last), "the reply's row: {rows:?}");

    qx.executor().allow_parking();
    let (workspace, cx) = open(qx, fake_settings("--ask-question"));
    let session = start_session(&workspace, cx);
    let seen = reported(&session, cx);
    send("ask", cx);
    wait_until(cx, "the question card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    let waiting = session.read_with(cx, |s, _| s.model.items.len());
    assert_eq!(seen.borrow().cards, [("question_asked", 1, None)]);
    assert!(seen.borrow().rows.contains(&waiting));
    seen.borrow_mut().rows.clear();

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("field-color").click(1usize, cx);
    });
    cx.update(|window, cx| window.click("question-submit", cx));
    wait_until(cx, "the answer", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        seen.borrow().cards,
        [
            ("question_asked", 1, None),
            ("question_answered", 1, Some("accept".into())),
        ]
    );
    let card = closed_card(&session, cx);
    assert!(seen.borrow().rows.contains(&card));
}

/// HOST-06: a card the agent resolves itself (the turn was stopped) closes with no option.
#[gpui_kit::test]
fn remote_agent_resolution_has_no_option(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_session(&workspace, cx);
    let seen = reported(&session, cx);
    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    session.read_with(cx, |s, _| s.stop());
    wait_until(cx, "the cancelled turn", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    assert_eq!(
        seen.borrow().cards,
        [
            ("permission_asked", 1, None),
            ("permission_answered", 1, None),
        ]
    );
    let card = closed_card(&session, cx);
    assert!(seen.borrow().rows.contains(&card));
}

fn setup_ask() -> crate::chat::model::ScriptAsk {
    crate::chat::model::ScriptAsk {
        kind: crate::chat::model::ScriptKind::Setup,
        agent: "Claude".into(),
        command: "npm ci".into(),
        block: "[worktree]\nsetup = \"npm ci\"".into(),
        answered: None,
    }
}

/// The card's answer reaches the waiting task, and the card closes into a line.
#[gpui_kit::test]
fn wt_answer_script_sends_the_choice(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let (tx, rx) = smol::channel::bounded(1);
    session.update(cx, |s, cx| s.ask_script(setup_ask(), tx, cx));
    assert_eq!(state(&session, cx), TurnState::NeedsYou);
    session.update(cx, |s, cx| {
        s.answer_script(crate::chat::model::ScriptChoice::Always, cx)
    });
    assert_eq!(
        rx.try_recv().ok(),
        Some(crate::chat::model::ScriptChoice::Always)
    );
    assert_eq!(state(&session, cx), TurnState::Idle);
    assert!(session.read_with(cx, |s, _| {
        s.model.waiting.is_empty()
            && matches!(s.model.items.last(), Some(ChatItem::ScriptAsk(a))
                if a.answered.as_deref() == Some("Always run this command"))
    }));
}

/// Esc while the session starts drops the question: the waiting task sees a closed channel.
#[gpui_kit::test]
fn wt_stop_drops_the_question(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, _| s.id.clear());
    let (tx, rx) = smol::channel::bounded(1);
    session.update(cx, |s, cx| s.ask_script(setup_ask(), tx, cx));
    let stopped = Rc::new(RefCell::new(false));
    cx.update(|_, cx| {
        let stopped = stopped.clone();
        cx.subscribe(&session, move |_, event: &ChatEvent, _| {
            *stopped.borrow_mut() |= matches!(event, ChatEvent::StopStart);
        })
        .detach()
    });
    cx.simulate_keystrokes("escape");
    assert!(*stopped.borrow());
    assert!(rx.is_closed());
}
