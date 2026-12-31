//! The transcript: steps, edits, scrolling and copying, and the pane's header, banner and split.

use std::fs;
use std::path::PathBuf;

use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    ElementId, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
};
use wai_agent::{Location, SessionEvent, StopReason, ToolCallView, ToolStatus};
use wai_settings::{Change, Processing};

use super::super::diff_key;
use super::{
    click_edits, label, last_agent_text, leave, pill, processing_settings, send, shows, snooze_for,
    start_session, state, turn, typed,
};
use crate::chat::ChatSession;
use crate::chat::model::{ChatItem, EditedFile, TurnState};
use crate::lifecycle::Lifecycle;
use crate::sidebar::canonical;
use crate::workspace::tests::{
    click, fake_settings, history_settings, live, load_history, open, wait_until,
};
use crate::workspace::{Pane, Workspace};

#[gpui_kit::test]
fn sending_prompt_streams_reply(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);

    send("hi", cx);

    wait_until(cx, "the reply", |cx| {
        session.read_with(cx, |s, _| {
            s.model.state == TurnState::Idle
                && matches!(s.model.items.last(), Some(ChatItem::Agent { text }) if text == "Hello from fake agent")
        })
    });
    let first = session.read_with(cx, |s, _| s.model.items[0].clone());
    assert_eq!(first, ChatItem::User { text: "hi".into() });
    // Each chunk reached the markdown once: the deltas add up to the message.
    wait_until(cx, "the markdown", |cx| {
        session.read_with(cx, |s, cx| {
            let md = &s.texts[&1].state;
            md.read(cx).rendered_text().as_str().trim() == "Hello from fake agent"
        })
    });
}

/// A call that its turn left unfinished reads "Stopped": no spinner stands still.
#[gpui_kit::test]
fn unfinished_step_stops_with_its_turn(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, processing_settings("", Processing::Steps));
    let session = start_session(&workspace, cx);
    session.update(cx, |s, cx| {
        s.model.push_user("go");
        let call = ToolCallView {
            id: "1".into(),
            title: "Read a.txt".into(),
            kind: "read".into(),
            status: ToolStatus::InProgress,
            content: Vec::new(),
            locations: Vec::new(),
            subagent: None,
        };
        s.handle_event(&SessionEvent::ToolCall(call), cx);
    });
    // The call's own line, then the line of its group.
    let marks = |cx: &mut VisualTestContext| {
        let lines = [
            (Processing::Steps, "step-mark"),
            (Processing::Grouped, "group-mark"),
        ];
        lines.map(|(mode, id)| {
            session.update(cx, |s, cx| s.set_processing(mode, cx));
            label((id, 1usize), cx).unwrap_or_default()
        })
    };
    assert_eq!(marks(cx), ["Running", "Running"]);
    session.update(cx, |s, cx| {
        s.model.on_turn_ended(&StopReason::Cancelled);
        s.sync_rows(None, cx);
        cx.notify();
    });
    assert_eq!(marks(cx), ["Stopped", "Stopped"]);
    // The next turn is not theirs.
    session.update(cx, |s, cx| {
        s.model.push_user("again");
        s.sync_rows(None, cx);
        cx.notify();
    });
    assert_eq!(marks(cx), ["Stopped", "Stopped"]);
}

/// In a split each header has its title and its close button on one line, and says whether
/// its pane has the focus.
#[gpui_kit::test]
fn split_headers_say_which_pane_is_in_front(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for (row, side) in rows.iter().zip([false, true]) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
    }
    let panes = workspace.read_with(cx, |w, _| {
        [0, 1].map(|ix| ElementId::View(w.panes[ix].session().unwrap().entity_id()))
    });
    let in_front = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            panes.clone().map(|pane| {
                let pane = window.within(pane);
                let face = pane.find("header-face");
                let title = pane.find("session-title");
                let close = pane.find("session-close").bounds().center().y;
                let off = (title.bounds().center().y - close).abs();
                assert!(off <= px(0.5), "{off:?} apart");
                // The face starts 12 px in, in every split.
                let off = face.bounds().left() - pane.find("transcript").bounds().left() - px(12.);
                assert!(off.abs() <= px(0.5), "{off:?} in");
                title.selected()
            })
        })
    };
    let (left, right) = (in_front(cx), {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(0, window, cx)));
        in_front(cx)
    });
    assert_eq!(left, [Some(false), Some(true)]);
    assert_eq!(right, [Some(true), Some(false)]);
}

/// O1: while a card waits, the list's last row scrolls clear of the stack (the list's bottom
/// inset follows the stack's height); once nothing waits, the inset goes.
#[gpui_kit::test]
fn list_scrolls_clear_of_the_pinned_stack(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let reply = dir.path().join("long.md");
    let lines: Vec<String> = (1..=80).map(|i| format!("line {i}")).collect();
    fs::write(&reply, lines.join("\n\n")).unwrap();
    // With --ask-permission the reply streams before the tool call: the list overflows.
    let flags = format!("--ask-permission --reply-file {}", wai_agent::quote(&reply));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    // The canvas reports the height in prepaint: the inset lands on the next frame.
    let frame = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
        });
    };
    frame(cx);
    let last = session.read_with(cx, |s, _| s.model.items.len() - 1); // the edit's tool row
    let clear = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let (row, stack) = (
                window.find(("tool", last)).bounds(),
                window.find("waiting").bounds(),
            );
            (row.bottom() <= stack.top() + px(0.5), stack.size.height)
        })
    };
    let height = session.read_with(cx, |s, _| s.waiting_height);
    let (is_clear, stack) = clear(cx);
    assert!(
        (height - stack).abs() < px(0.5),
        "inset {height:?} vs stack {stack:?}"
    );
    assert!(is_clear, "at the tail, the last row sits above the stack");
    // Scrolled up and back: the last row is still reachable, clear of the stack.
    cx.update(|window, cx| {
        let delta = gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(600.)));
        window.scroll("transcript", delta, cx);
    });
    session.update(cx, |s, cx| {
        s.scroller.update(cx, |list, cx| list.scroll_to_end(cx))
    });
    frame(cx);
    assert!(clear(cx).0, "the last row scrolls clear of the stack");
    // Nothing waits: no inset.
    click_edits(None, "perm-allow_once", cx);
    wait_until(cx, "the turn's end", |cx| {
        state(&session, cx) == TurnState::Idle
    });
    frame(cx);
    assert!(!shows("waiting", cx));
    assert_eq!(session.read_with(cx, |s, _| s.waiting_height), px(0.));
}

/// Each agent message copies its Markdown; each code block, its code.
#[gpui_kit::test]
fn copy_buttons_copy_the_message_and_its_code(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let reply = dir.path().join("reply.md");
    fs::write(&reply, "Run this:\n\n```sh\ncargo test\n```\n").unwrap();
    let flags = format!("--reply-file {}", wai_agent::quote(&reply));
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    wait_until(cx, "the markdown", |cx| {
        session.read_with(cx, |s, cx| {
            s.texts.get(&1).is_some_and(|md| {
                md.state
                    .read(cx)
                    .rendered_text()
                    .as_str()
                    .contains("cargo test")
            })
        })
    });
    let message = last_agent_text(&session, cx).unwrap();
    click_edits(None, ("copy-message", 1usize), cx);
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.unwrap(), message);
    click_edits(None, "copy-code", cx);
    let code = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(code.unwrap().trim_end(), "cargo test");
}

/// The copy button sits on its message's first line, beside the column, which the text fills.
#[gpui_kit::test]
fn copy_button_is_on_the_first_line(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--reply ok"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    cx.simulate_resize(size(px(1800.), px(900.)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        // One line: its middle is the message's.
        let message = window.find(("agent-message", 1usize)).bounds();
        let copy = window.find(("copy-message", 1usize)).bounds();
        assert!(message.size.height < px(40.), "{message:?}");
        let off = (copy.center().y - message.center().y).abs();
        assert!(off <= px(0.5), "{copy:?} in {message:?}");
        let pane = window.find("transcript").bounds();
        assert_eq!(message.size.width, px(700.));
        assert!(copy.left() >= message.right() && copy.right() <= pane.right() - px(12.));
    });
    // Beside a column as wide as its pane it would be under the scrollbar: it stays inside.
    cx.simulate_resize(size(px(900.), px(640.)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let pane = window.find("transcript").bounds();
        assert!(pane.size.width > px(384.) && pane.size.width < px(748.));
        let copy = window.find(("copy-message", 1usize)).bounds();
        assert_eq!(copy.right(), pane.right() - px(24.));
    });
    // So it does in a narrow pane.
    cx.simulate_resize(size(px(620.), px(640.)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let pane = window.find("transcript").bounds();
        assert!(pane.size.width < px(384.), "{pane:?} is not narrow");
        let copy = window.find(("copy-message", 1usize)).bounds();
        assert!(
            copy.right() <= pane.right() - px(12.),
            "{copy:?} in {pane:?}"
        );
    });
}

/// A message you sent selects by dragging, like the agent's, so ⌘C copies it.
#[gpui_kit::test]
fn your_message_is_selectable(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    let ix = session.read_with(cx, |s, _| {
        (s.model.items.iter())
            .position(|i| matches!(i, ChatItem::User { .. }))
            .unwrap()
    });
    let bubble = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("user-message", ix)).bounds()
    });
    let y = bubble.center().y;
    let none = Modifiers::none();
    cx.simulate_mouse_down(point(bubble.left() + px(16.), y), MouseButton::Left, none);
    let end = point(bubble.right() - px(2.), y);
    cx.simulate_mouse_move(end, Some(MouseButton::Left), none);
    cx.simulate_mouse_up(end, MouseButton::Left, none);
    let selected = cx.update(|window, cx| {
        window.render_frame(cx);
        gpui_kit::base::TextSelection::selected_text(window, cx)
    });
    assert_eq!(selected, "go");
}

/// Sends `edit` and allows the fake agent's `n` edits, one permission card at a time (it
/// writes each file only then), until the turn ends with its Edits block: its row and files.
fn run_edits(
    session: &Entity<ChatSession>,
    n: usize,
    cx: &mut VisualTestContext,
) -> (usize, Vec<EditedFile>) {
    send("edit", cx);
    for _ in 0..n {
        wait_until(cx, "an edit's permission card", |cx| {
            state(session, cx) == TurnState::NeedsYou
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("perm-allow_once", cx);
        });
    }
    wait_until(cx, "the Edits block", |cx| {
        state(session, cx) == TurnState::Idle
            && session.read_with(cx, |s, _| {
                matches!(s.model.items.last(), Some(ChatItem::Edits { .. }))
            })
    });
    session.read_with(cx, |s, _| match s.model.items.last() {
        Some(ChatItem::Edits { files, .. }) => (s.model.items.len() - 1, files.clone()),
        _ => unreachable!(),
    })
}

/// The editor tab of `path` after Open: its path and the caret's (0-based) line.
fn opened(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (PathBuf, u32) {
    let tab = workspace.read_with(cx, |w, cx| {
        w.panes.iter().find_map(|pane| match pane {
            Pane::Editor(pane) => {
                let pane = pane.read(cx);
                pane.tabs.get(pane.active).cloned()
            }
            _ => None,
        })
    });
    let tab = tab.expect("an editor tab");
    tab.read_with(cx, |t, cx| {
        (t.path.clone(), t.editor.read(cx).cursor_position().line)
    })
}

fn failed(
    session: &Entity<ChatSession>,
    ix: usize,
    file: usize,
    cx: &mut VisualTestContext,
) -> Option<String> {
    session.read_with(cx, |s, _| match &s.model.items[ix] {
        ChatItem::Edits { files, .. } => files[file].failed.clone(),
        _ => None,
    })
}

/// Revert, confirmed in a dialog whose text says what happens: `revert-delete`,
/// `revert-whole` (the whole file goes back) or `revert-snippet` (only the edit's lines do).
fn revert(ix: usize, file: usize, says: &'static str, cx: &mut VisualTestContext) {
    click_edits(Some(ix), ("edit-revert", file), cx);
    assert!(
        cx.update(|window, cx| window.has_active_dialog(cx)),
        "no confirmation"
    );
    cx.update(|window, cx| window.render_frame(cx));
    assert!(
        cx.debug_bounds(says).is_some(),
        "the dialog does not say {says}"
    );
    click_edits(None, "revert-confirm", cx);
}

/// R38: a Revert that would refuse says why at once, without asking first.
fn refused(ix: usize, file: usize, cx: &mut VisualTestContext) {
    click_edits(Some(ix), ("edit-revert", file), cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

/// A finished turn lists the files it edited, each with Open and Revert; Revert asks first,
/// undoes a file's steps newest first and refuses a file changed since (Review Focus 2).
#[gpui_kit::test]
fn edits_block_lists_turn_files(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
    fs::write(&a, "x\n").unwrap();
    // The fake agent edits a, creates b, then edits a again.
    let (qa, qb) = (wai_agent::quote(&a), wai_agent::quote(&b));
    let flags = format!("--edit {qa} --edit {qb} --edit {qa}");
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    let edited = "edited by the fake agent\n";

    let (ix, files) = run_edits(&session, 3, cx);
    let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(paths, [a.clone(), b.clone()]);
    assert_eq!(files[0].steps, [0, 2]);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let block = window.within(("edits", ix));
        assert!(block.try_find(("edit-open", 1usize)).is_some());
        assert!(block.try_find(("edit-open", 2usize)).is_none());
    });

    // Open: at the first line the latest edit changed (the third).
    click_edits(Some(ix), ("edit-open", 0usize), cx);
    let tab = workspace.read_with(cx, |w, cx| {
        w.panes.iter().find_map(|pane| match pane {
            Pane::Editor(pane) => pane.read(cx).tabs.first().cloned(),
            _ => None,
        })
    });
    let tab = tab.expect("an editor tab");
    tab.read_with(cx, |t, cx| {
        assert_eq!(t.path, canonical(&a));
        assert_eq!(t.editor.read(cx).cursor_position().line, 2);
    });
    let text = |cx: &mut VisualTestContext| {
        tab.read_with(cx, |t, cx| t.editor.read(cx).text().to_string())
    };

    // Cancel writes nothing.
    click_edits(Some(ix), ("edit-revert", 0usize), cx);
    click_edits(None, "cancel", cx);
    assert_eq!(
        fs::read_to_string(&a).unwrap(),
        format!("x\n{edited}{edited}")
    );

    // Newest step first; the open tab follows.
    revert(ix, 0, "revert-whole", cx);
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("x\n{edited}"));
    assert_eq!(text(cx), format!("x\n{edited}"));
    revert(ix, 0, "revert-whole", cx);
    assert_eq!(fs::read_to_string(&a).unwrap(), "x\n");
    cx.update(|window, cx| {
        window.render_frame(cx);
        let block = window.within(("edits", ix));
        let revert = block.try_find(("edit-revert", 0usize));
        assert!(revert.is_none(), "all reverted");
    });

    // A file changed since the edit stays as it is, and the row says why.
    fs::write(&b, "mine\n").unwrap();
    refused(ix, 1, cx);
    assert_eq!(fs::read_to_string(&b).unwrap(), "mine\n");
    assert_eq!(
        failed(&session, ix, 1, cx).as_deref(),
        Some("File changed since this edit. Open it to compare.")
    );

    // A file the edit created is deleted.
    fs::write(&b, edited).unwrap();
    revert(ix, 1, "revert-delete", cx);
    assert!(!b.exists());
}

/// In a narrow pane a row of the block still names its file: the folder gives way, not the
/// name. A reverted row keeps the place of what is on it.
#[gpui_kit::test]
fn edits_rows_keep_the_files_name(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp
        .path()
        .join("a-folder-with-a-long-name/and-another-long-one-in-it");
    fs::create_dir_all(&dir).unwrap();
    let [a, b] = ["catalog.txt", "colors.txt"].map(|name| wai_agent::quote(dir.join(name)));
    let flags = format!("--edit {a} --edit {b}");
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);
    let (ix, _) = run_edits(&session, 2, cx);
    let bounds = |id: &'static str, k: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.within(("edits", ix)).find((id, k)).bounds()
        })
    };
    cx.simulate_resize(size(px(1800.), px(900.)));
    let wide = [0, 1].map(|k| bounds("edit-name", k, cx).size.width);
    let folder = bounds("edit-folder", 0, cx).size.width;
    cx.simulate_resize(size(px(744.), px(900.)));
    for (k, wide) in wide.into_iter().enumerate() {
        let name = bounds("edit-name", k, cx);
        assert!(
            (name.size.width - wide).abs() <= px(0.5),
            "{name:?}, {wide:?}"
        );
        assert!(bounds("edit-folder", k, cx).left() >= name.right());
    }
    assert!(bounds("edit-folder", 0, cx).size.width < folder);

    let open = bounds("edit-open", 0, cx);
    assert_eq!(open.size.height, px(28.));
    assert_eq!(bounds("edit-revert", 0, cx).size.height, px(28.));
    revert(ix, 0, "revert-delete", cx);
    assert_eq!(bounds("edit-open", 0, cx), open);

    // In a narrow pane the buttons are icons that say what they do, and the names stay whole.
    let narrow = [660., 620.].map(|w| {
        cx.simulate_resize(size(px(w), px(900.)));
        cx.run_until_parked();
        let pane = cx.update(|window, _| window.find("transcript").bounds().size.width);
        assert!(pane < px(384.), "{pane:?} is not narrow");
        for (k, wide) in wide.into_iter().enumerate() {
            let name = bounds("edit-name", k, cx).size.width;
            assert!((name - wide).abs() <= px(0.5), "{name:?}, {wide:?} at {w}");
            assert_eq!(bounds("edit-open", k, cx).size, size(px(28.), px(28.)));
        }
        assert_eq!(bounds("edit-revert", 1, cx).size, size(px(28.), px(28.)));
        pane
    });
    assert!(narrow[1] < narrow[0], "{narrow:?}");
    assert_eq!(
        label(("edit-reverted", 0usize), cx).as_deref(),
        Some("Reverted")
    );
    assert_eq!(
        label(("edit-open", 1usize), cx).as_deref(),
        Some("Open colors.txt")
    );
    assert_eq!(
        label(("edit-revert", 1usize), cx).as_deref(),
        Some("Revert colors.txt")
    );
}

/// R32, R33, R35, R34 end to end, with edits shaped like claude-agent-acp's: an Edit reported
/// as a hunk with its location opens at the changed line and reverts just that hunk; Revert
/// waits while a turn runs; a Write over an existing file (no old text) is never reverted.
#[gpui_kit::test]
fn snippet_reverts_and_write_over_existing_refuses(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (lib, keep) = (dir.path().join("lib.rs"), dir.path().join("keep.txt"));
    let original: String = (1..=9).map(|i| format!("fn f{i}() {{}}\n")).collect();
    fs::write(&lib, &original).unwrap();
    fs::write(&keep, "mine\n").unwrap();
    let flags = format!(
        "--edit-hunk {} --write {}",
        wai_agent::quote(&lib),
        wai_agent::quote(&keep)
    );
    let (workspace, cx) = open(cx, fake_settings(&flags));
    let session = start_session(&workspace, cx);

    let (ix, files) = run_edits(&session, 2, cx);
    let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(paths, [lib.clone(), keep.clone()]);
    let edited = original.replace("fn f5() {}", "fn f5() {} // edited");
    assert_eq!(fs::read_to_string(&lib).unwrap(), edited);

    // The hunk starts at line 2 (its location); its change is on its 4th line: line 5.
    click_edits(Some(ix), ("edit-open", 0usize), cx);
    assert_eq!(opened(&workspace, cx), (canonical(&lib), 4));

    // R35: no Revert while a turn runs.
    let set_state = |state: TurnState, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| s.update_model(cx, |m| m.state = state));
    };
    set_state(TurnState::Working, cx);
    click_edits(Some(ix), ("edit-revert", 0usize), cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    set_state(TurnState::Idle, cx);

    // Only the hunk goes back: a change elsewhere in the file stays.
    let mine = edited.replace("fn f1() {}", "fn f1() { mine() }");
    fs::write(&lib, &mine).unwrap();
    revert(ix, 0, "revert-snippet", cx);
    assert_eq!(
        fs::read_to_string(&lib).unwrap(),
        original.replace("fn f1() {}", "fn f1() { mine() }")
    );
    assert_eq!(failed(&session, ix, 0, cx), None);

    // R34: the Write had no old text and keep.txt was there before it: it stays.
    refused(ix, 1, cx);
    assert_eq!(
        fs::read_to_string(&keep).unwrap(),
        "written by the fake agent\n"
    );
    assert_eq!(
        failed(&session, ix, 1, cx).as_deref(),
        Some("Can't revert: the file existed before this edit.")
    );
}

/// A status-only update keeps a row's diff views; new text or a moved location rebuilds them.
#[test]
fn diff_key_changes_with_what_the_views_show() {
    let diff = |new: &str| wai_agent::FileDiff {
        path: "a.rs".into(),
        old_text: Some("a\n".into()),
        new_text: new.into(),
    };
    let at = |line| Location {
        path: "a.rs".into(),
        line: Some(line),
    };
    let key = diff_key(&[diff("b\n")], &[at(1)]);
    assert_eq!(key, diff_key(&[diff("b\n")], &[at(1)]));
    assert_ne!(key, diff_key(&[diff("c\n")], &[at(1)]));
    assert_ne!(key, diff_key(&[diff("b\n")], &[at(2)]));
}

fn row_bounds(ix: usize, cx: &mut VisualTestContext) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("row", ix)).bounds()
    })
}

/// The room between each row of `rows` and the next.
fn gaps(rows: &[usize], cx: &mut VisualTestContext) -> Vec<f32> {
    let rows: Vec<_> = rows.iter().map(|&ix| row_bounds(ix, cx)).collect();
    (rows.windows(2))
        .map(|two| (f32::from(two[1].top() - two[0].bottom()) * 2.).round() / 2.)
        .collect()
}

/// A turn reads as one column: your message, 28 px under the top; a log whose lines touch; then
/// the reply. Each reply says which agent speaks.
#[gpui_kit::test]
fn a_turn_is_a_message_a_log_and_a_reply(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steps 2"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    // The message, a thought, two calls, the reply.
    assert_eq!(gaps(&[0, 1, 2, 3, 4], cx), [12., 0., 0., 12.]);
    let top = cx.update(|window, _| window.find("transcript").bounds().top());
    assert_eq!(row_bounds(0, cx).top() - top, px(28.));
    let agent = session.read_with(cx, |s, _| wai_settings::agent_label(&s.agent));
    assert_eq!(label(("agent-message", 4usize), cx), Some(agent));
}

/// Hidden, the steps leave no gap of their own: the reply stands under your message.
#[gpui_kit::test]
fn hidden_steps_leave_no_gap(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = processing_settings("--steps 2", Processing::Hidden);
    let (workspace, cx) = open(cx, settings);
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    let last = session.read_with(cx, |s, _| s.model.items.len() - 1);
    assert!(!shows(("row", 2usize), cx));
    assert_eq!(gaps(&[0, last], cx), [20.]);
}

/// Grouped, the run's one line stands where the log does; open, its lines touch.
#[gpui_kit::test]
fn an_open_group_is_one_log(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = processing_settings("--steps 2", Processing::Grouped);
    let (workspace, cx) = open(cx, settings);
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    let last = session.read_with(cx, |s, _| s.model.items.len() - 1);
    assert!(!shows(("row", 2usize), cx), "folded: only the head");
    assert_eq!(gaps(&[0, 1, last], cx), [12., 12.]);
    click_edits(None, ("group", 1usize), cx);
    assert_eq!(gaps(&[0, 1, 2, 3, last], cx), [12., 0., 0., 12.]);
}

/// The column is 700 px at most and stands in the middle; a narrower pane leaves it 24 px at each
/// side. What you send is at its right, in at most 84 % of it.
#[gpui_kit::test]
fn the_transcript_is_a_centred_column(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--reply ok"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    let long = "a long message that has to wrap in the column ".repeat(12);
    session.update(cx, |s, cx| {
        let ix = s.update_model(cx, |m| m.push_user(&long));
        s.sync_rows(Some(ix), cx);
        cx.notify();
    });
    let mut measured = |window: f32| {
        cx.simulate_resize(size(px(window), px(900.)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let bounds = |id: ElementId| window.find(id).bounds();
            (
                bounds("transcript".into()),
                bounds(("row", 2usize).into()),
                bounds(("user-message", 2usize).into()),
            )
        })
    };
    let (pane, column, message) = measured(1800.);
    assert_eq!(column.size.width, px(700.));
    assert!((column.center().x - pane.center().x).abs() <= px(0.5));
    assert_eq!(message.right(), column.right());
    assert!(
        (message.size.width - px(588.)).abs() <= px(1.),
        "{message:?}"
    );
    let (pane, column, _) = measured(900.);
    assert!(
        pane.size.width < px(748.),
        "{pane:?} is not narrower than the column"
    );
    assert_eq!(column.left() - pane.left(), px(24.));
    assert_eq!(pane.right() - column.right(), px(24.));
}

/// A step is one compact line of its own, touching the next; unfolded, its output sits in a
/// box under the line; a Thought opens the same way.
#[gpui_kit::test]
fn step_lines_are_compact_and_open_below(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steps 2"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    let bounds = |id: (&'static str, usize), cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds()
        })
    };
    let (tool, line, next) = (
        bounds(("tool", 2), cx),
        bounds(("step", 2), cx),
        bounds(("step", 3), cx),
    );
    assert_eq!(line.top(), tool.top(), "the line is the step's own box");
    assert_eq!(line.size.height, px(29.));
    assert!(
        (next.top() - line.bottom()).abs() < px(0.5),
        "{line:?} {next:?}"
    );
    click_edits(None, ("step", 2usize), cx);
    let (line, output) = (bounds(("step", 2), cx), bounds(("step-output", 2), cx));
    let gap = cx.update(|window, _| window.rem_size() * 0.25); // `gap_1`
    assert!(
        (output.top() - line.bottom() - gap).abs() < px(0.5),
        "{output:?} is not {gap:?} under {line:?}"
    );
    click_edits(None, ("thought", 1usize), cx);
    let (line, output) = (
        bounds(("thought", 1), cx),
        bounds(("thought-output", 1), cx),
    );
    assert!(
        (output.top() - line.bottom() - gap).abs() < px(0.5),
        "{output:?} {line:?}"
    );
}

/// `--steps 2` is a thought (row 1) and two Read calls (rows 2 and 3). Step by step, each is
/// one folded line; a click unfolds a call's output.
#[gpui_kit::test]
fn steps_are_folded_lines_that_unfold(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steps 2"));
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    session.read_with(cx, |s, _| {
        assert!(matches!(s.model.items[1], ChatItem::Thought { .. }));
        assert!(matches!(s.model.items[2], ChatItem::Tool(_)));
        assert!(matches!(s.model.items[3], ChatItem::Tool(_)));
    });

    assert!(shows(("thought", 1usize), cx));
    assert!(shows(("step", 2usize), cx) && shows(("step", 3usize), cx));
    assert!(!shows(("step-output", 2usize), cx), "starts folded");
    click_edits(None, ("step", 2usize), cx);
    assert!(shows(("step-output", 2usize), cx));
    assert!(!shows(("step-output", 3usize), cx));
    click_edits(None, ("step", 2usize), cx);
    assert!(!shows(("step-output", 2usize), cx));
}

/// Grouped: the run of steps between two messages is one folded block that says how many;
/// unfolded, it lists the step lines, each still folded.
#[gpui_kit::test]
fn grouped_mode_folds_a_run_of_steps_into_one_block(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = processing_settings("--steps 2", Processing::Grouped);
    let (workspace, cx) = open(cx, settings);
    let session = start_session(&workspace, cx);
    turn(&session, cx);

    assert!(shows(("group", 1usize), cx));
    assert!(!shows(("group", 2usize), cx), "one block for the run");
    for hidden in [("thought", 1usize), ("step", 2), ("step", 3)] {
        assert!(!shows(hidden, cx), "{hidden:?}");
    }
    let label = session.read_with(cx, |s, _| s.model.run_label(1..4));
    assert_eq!(label, "3 steps: Read README.md");
    assert!(last_agent_text(&session, cx).is_some());

    click_edits(None, ("group", 1usize), cx);
    for listed in [("thought", 1usize), ("step", 2), ("step", 3)] {
        assert!(shows(listed, cx), "{listed:?}");
    }
    assert!(!shows(("step-output", 2usize), cx), "each still folded");
    click_edits(None, ("step", 2usize), cx);
    assert!(shows(("step-output", 2usize), cx));
}

/// Grouped, a run that starts with a subagent's call (shown only in its drawer) is headed by
/// main's first step, and its label counts and names main's steps only.
#[gpui_kit::test]
fn grouped_run_led_by_a_subagent_call_heads_on_main(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, processing_settings("", Processing::Grouped));
    let session = start_session(&workspace, cx);
    let call = |id: &str, title: &str, subagent: Option<&str>| {
        SessionEvent::ToolCall(ToolCallView {
            id: id.into(),
            title: title.into(),
            kind: "read".into(),
            status: ToolStatus::Completed,
            content: vec![],
            locations: vec![],
            subagent: subagent.map(str::to_string),
        })
    };
    session.update(cx, |s, cx| {
        s.handle_event(&call("sub-read", "Read notes.md", Some("bg")), cx);
        s.handle_event(&call("main-read", "Read README.md", None), cx);
    });
    assert!(shows(("group", 0usize), cx), "main's step heads the run");
    let label = session.read_with(cx, |s, _| s.model.run_label(0..2));
    assert_eq!(label, "1 step: Read README.md");
    assert!(!shows(("step", 1usize), cx));
    click_edits(None, ("group", 0usize), cx);
    assert!(shows(("step", 1usize), cx));
    assert!(
        !shows(("step", 0usize), cx),
        "the subagent's call stays out"
    );
}

/// Hidden: no step shows, but what needs the user and what changed their files does: the
/// permission card, the edit's own line, and the Edits block, whose Revert still works.
#[gpui_kit::test]
fn hidden_mode_keeps_cards_and_edits(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let flags = format!("--steps 1 --edit {}", wai_agent::quote(&file));
    let settings = processing_settings(&flags, Processing::Hidden);
    let (workspace, cx) = open(cx, settings);
    let session = start_session(&workspace, cx);

    send("edit", cx);
    wait_until(cx, "the permission card", |cx| {
        state(&session, cx) == TurnState::NeedsYou
    });
    assert!(shows("perm-allow_once", cx), "the card shows");
    // Rows: the prompt, the thought, the Read call, the edit
    // (its card waits above the prompt box).
    assert!(!shows(("edited", 3usize), cx), "not written yet");
    click_edits(None, "perm-allow_once", cx);
    wait_until(cx, "the Edits block", |cx| {
        state(&session, cx) == TurnState::Idle
            && session.read_with(cx, |s, _| {
                matches!(s.model.items.last(), Some(ChatItem::Edits { .. }))
            })
    });
    let ix = session.read_with(cx, |s, _| s.model.items.len() - 1);

    for hidden in [("thought", 1usize), ("step", 2), ("step", 3), ("group", 1)] {
        assert!(!shows(hidden, cx), "{hidden:?}");
    }
    let edited = label(("edited-files", 3usize), cx).unwrap();
    assert_eq!(
        edited,
        format!("Edited {}, 1 lines added, 0 removed", file.display())
    );
    assert!(last_agent_text(&session, cx).is_some());
    assert!(file.exists());
    revert(ix, 0, "revert-delete", cx);
    assert!(!file.exists());
}

/// A change of the mode, from the screen or in the file, reaches the sessions already open.
#[gpui_kit::test]
fn processing_change_applies_to_open_sessions(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = live(cx, fake_settings("--steps 1"), None);
    let session = start_session(&workspace, cx);
    turn(&session, cx);
    assert!(shows(("step", 2usize), cx));

    workspace.update_in(cx, |w, window, cx| {
        w.change_setting(Change::Processing(Processing::Grouped), window, cx)
    });
    wait_until(cx, "the grouped mode", |cx| {
        session.read_with(cx, |s, _| s.processing == Processing::Grouped)
    });
    assert!(shows(("group", 1usize), cx));
    assert!(!shows(("step", 2usize), cx));

    let file = "[conversation]\nprocessing = \"hidden\"\n";
    fs::write(dir.path().join("settings.toml"), file).unwrap();
    wait_until(cx, "the hidden mode", |cx| {
        session.read_with(cx, |s, _| s.processing == Processing::Hidden)
    });
    assert!(!shows(("group", 1usize), cx));
    assert!(!shows(("step", 2usize), cx));
    assert!(last_agent_text(&session, cx).is_some());
}

/// Clicking into a pane moves the caret there, so typing and ⌘W/⌘N act on the same pane.
#[gpui_kit::test]
fn click_moves_focus_to_pane(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    for row in load_history(&workspace, 2, cx) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&row, true, window, cx)));
    }
    let pane = |ix: usize, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.panes[ix].session().cloned().unwrap())
    };
    let (left, right) = (pane(0, cx), pane(1, cx));
    assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 1);

    cx.run_until_parked();
    let bounds = cx.debug_bounds("pane-0").expect("pane 0 drawn");
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.simulate_input("typed");

    assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 0);
    assert_eq!(typed(&left, cx), "typed");
    assert_eq!(typed(&right, cx), "");
}

/// Clicking blank space in the pane that already is the focused one gives its prompt the
/// caret back when the focus went elsewhere (the terminal here).
#[gpui_kit::test]
fn click_in_focused_pane_refocuses_its_prompt(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    cx.simulate_keystrokes("ctrl-`");
    assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 0);

    cx.run_until_parked();
    let bounds = cx.debug_bounds("pane-0").expect("pane 0 drawn");
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.simulate_input("typed");

    assert_eq!(typed(&session, cx), "typed");
}

/// R21: past 20,000 lines, "Open full output in editor" writes the whole output to
/// `<config dir>/scratch/<session>-<tool>.txt` and opens it read-only.
#[gpui_kit::test]
fn full_output_opens_read_only_in_editor(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let config = tempfile::tempdir().unwrap();
    // 25,000 lines of `x`.
    let (workspace, cx) = open(cx, fake_settings("--flood 50000"));
    workspace.update(cx, |w, _| w.user_dir = config.path().to_path_buf());
    let session = start_session(&workspace, cx);
    send("go", cx);
    wait_until(cx, "the reply", |cx| {
        state(&session, cx) == TurnState::Idle && last_agent_text(&session, cx).is_some()
    });
    let ix = session.read_with(cx, |s, _| {
        s.model
            .items
            .iter()
            .position(|i| matches!(i, ChatItem::Tool(_)))
    });
    let ix = ix.expect("the flood's tool call");

    click_edits(None, ("step", ix), cx);
    click_edits(None, ("show-all", ix), cx);
    click_edits(None, ("open-output", ix), cx);

    wait_until(cx, "the output's tab", |cx| {
        workspace.read_with(cx, |w, _| {
            w.panes.iter().any(|p| matches!(p, Pane::Editor(_)))
        })
    });
    let tab = workspace.read_with(cx, |w, cx| {
        w.panes.iter().find_map(|pane| match pane {
            Pane::Editor(pane) => pane.read(cx).tabs.first().cloned(),
            _ => None,
        })
    });
    let path = canonical(config.path()).join("scratch/fake-1-flood.txt");
    tab.expect("a tab").read_with(cx, |t, cx| {
        assert_eq!(t.path, path);
        assert!(t.read_only);
        assert_eq!(t.editor.read(cx).text().len(), 50_000);
    });
}

fn banner_text(cx: &mut VisualTestContext) -> Option<String> {
    pill("snooze-banner-text", cx)
}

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

#[gpui_kit::test]
fn inbox_snoozed_session_shows_the_banner(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    assert_eq!(banner_text(cx), None);
    let until = snooze_for(&session, 86_400, cx);
    let said = crate::lifecycle::banner(until, chrono::Local::now());
    assert_eq!(
        banner_text(cx),
        Some(format!(
            "{said} Wakes early on an approval, a question or an error."
        ))
    );
    cx.update(|window, _| {
        assert!(window.try_find("snooze-change").is_some());
        assert!(window.try_find("snooze-wake").is_some());
    });
    leave(&workspace, cx);
}

/// The banner has as much room above it as at its sides, and its words wrap in a narrow pane.
#[gpui_kit::test]
fn snooze_banner_keeps_off_the_panes_edges(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    let bounds = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds()
        })
    };
    // The banner sits under the header, clear of the transcript and the pane's sides.
    let header = bounds("session-header", cx);
    snooze_for(&session, 3600, cx);
    let banner = bounds("snooze-banner", cx);
    let pane = bounds("transcript", cx);
    assert!(banner.top() >= header.bottom() && banner.bottom() <= pane.top());
    assert_eq!(banner.left() - pane.left(), pane.right() - banner.right());
    let line = bounds("snooze-banner-text", cx).size.height;
    cx.simulate_resize(size(px(560.), px(640.)));
    cx.run_until_parked();
    let (words, banner) = (
        bounds("snooze-banner-text", cx),
        bounds("snooze-banner", cx),
    );
    assert!(words.size.height >= line * 4., "{words:?} cut");
    assert!(words.right() < banner.right() && words.bottom() < banner.bottom());
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn inbox_wake_now_closes_the_banner(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    snooze_for(&session, 3600, cx);
    click("snooze-wake", cx);
    assert_eq!(
        session.read_with(cx, |s, _| s.model.lifecycle),
        Lifecycle::Active
    );
    assert_eq!(banner_text(cx), None);
    leave(&workspace, cx);
}

#[gpui_kit::test]
fn inbox_change_replaces_the_wake_time(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_session(&workspace, cx);
    snooze_for(&session, 86_400, cx);
    click("snooze-change", cx);
    click_entry("For 1 hour", cx);
    let Lifecycle::Snoozed { until, at } = session.read_with(cx, |s, _| s.model.lifecycle) else {
        panic!("not snoozed");
    };
    assert_eq!(until - at, 3600);
    leave(&workspace, cx);
}
