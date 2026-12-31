//! Tests of History and of the words for dates and ages.

use std::time::Duration;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, TestAppContext, VisualTestContext, px, size};
use wai_agent::SessionSummary;
use wai_settings::Settings;

use super::menus::menu_names;
use super::{label, press};
use crate::sidebar::history::{relative_date, short_age};
use crate::workspace::Place;
use crate::workspace::tests::{fake_settings, history_settings, load_history, open, reveal};

#[test]
fn short_ages_round_down() {
    let s = Duration::from_secs;
    assert_eq!(
        [
            s(0),
            s(59),
            s(60),
            s(3599),
            s(3600),
            s(86_399),
            s(86_400),
            s(200_000)
        ]
        .map(short_age),
        ["0s", "59s", "1m", "59m", "1h", "23h", "1d", "2d"]
    );
}

#[test]
fn history_dates_are_relative() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-11-12T12:00:00Z").unwrap();
    let date = |at: &str| relative_date(at, now.to_utc());
    assert_eq!(date("2026-11-12T13:00:00+02:00").as_deref(), Some("1h"));
    assert_eq!(
        date("2026-11-11T09:30:00.123Z").as_deref(),
        Some("yesterday")
    );
    assert_eq!(date("2026-11-10T12:00:00Z").as_deref(), Some("2d"));
    assert_eq!(date("yesterday"), None);
}

/// History shows in the sheet, the list still at its left: its rows and the "All projects"
/// switch show only there. Its button in the top bar goes back to the project.
#[gpui_kit::test]
fn history_is_a_place(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(3));
    load_history(&workspace, 3, cx);
    let shown = |id: ElementId, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    };
    assert!(!shown(("history-side", 0usize).into(), cx));
    assert_eq!(label("place-history", cx).as_deref(), Some("History"));
    press("place-history", cx);
    assert!(shown("all-projects".into(), cx));
    assert!(shown(("history-side", 0usize).into(), cx));
    assert!(cx.debug_bounds("pane-0").is_none());
    for back in ["place-history", "secondary-shift-e"] {
        workspace.update(cx, |w, _| w.place = Place::History);
        assert!(shown("all-projects".into(), cx));
        match back {
            "place-history" => press(back, cx),
            // The keys of a tool of the project.
            keys => cx.simulate_keystrokes(keys),
        }
        assert!(!shown("all-projects".into(), cx), "{back}");
        assert!(cx.debug_bounds("pane-0").is_some(), "{back}");
    }
}

#[gpui_kit::test]
fn history_hint_without_default(cx: &mut TestAppContext) {
    let settings = Settings {
        default_agent: None,
        ..Default::default()
    };
    let (_workspace, cx) = open(cx, settings);
    press("place-history", cx);
    let hint = cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find("history-hint")
    });
    assert!(hint.is_some());
}

/// A History row spans the column: a short title's row reaches its right edge, and a title
/// wider than the column truncates, leaving Open to the side inside it.
#[gpui_kit::test]
fn history_rows_span_the_column(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, cx| {
        let summary = |id: &str, title: String| SessionSummary {
            id: id.into(),
            cwd: w.project.clone(),
            title: Some(title),
            updated_at: Some("2026-11-11T09:30:00Z".into()),
        };
        w.history = vec![
            (
                w.project.clone(),
                summary("long", "a very long title ".repeat(20)),
            ),
            (w.project.clone(), summary("short", "Short".into())),
        ];
        cx.notify();
    });
    press("place-history", cx);
    let column = cx.debug_bounds("place").unwrap();
    reveal(("history-side", 0usize), cx);
    let (side, short) = cx.update(|window, cx| {
        window.render_frame(cx);
        let side = window.find(("history-side", 0usize));
        assert!(side.visible(), "Open to the side is drawn");
        (side.bounds(), window.find(("history", 1usize)).bounds())
    });
    assert!(side.right() <= column.right(), "{side:?} in {column:?}");
    assert!(
        short.right() > column.right() - px(24.),
        "{short:?} in {column:?}"
    );
}

/// A long history draws only the rows that fit.
#[gpui_kit::test]
fn long_history_draws_only_rows_in_view(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1000.), px(600.)));
    workspace.update(cx, |w, cx| {
        let row = |ix: usize| SessionSummary {
            id: format!("h{ix}"),
            cwd: w.project.clone(),
            title: Some(format!("History {ix}")),
            updated_at: None,
        };
        w.history = (0..80).map(|ix| (w.project.clone(), row(ix))).collect();
        cx.notify();
    });
    press("place-history", cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("history-side", 0usize)).is_some());
        assert!(
            window.try_find(("history-side", 79usize)).is_none(),
            "the last history row is not drawn until scrolled to"
        );
    });
}

/// Tab reaches a History row: Shift+F10 opens the menu of a right click, which gives the focus
/// back, and Return opens the session.
#[gpui_kit::test]
fn a_history_row_works_from_the_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(3));
    load_history(&workspace, 3, cx);
    press("place-history", cx);
    cx.simulate_keystrokes("secondary-shift-k");
    let opens = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("shift-f10");
        menu_names(cx)
    };
    let names = (0..6).find_map(|_| {
        cx.simulate_keystrokes("tab");
        Some(opens(cx)).filter(|names| !names.is_empty())
    });
    let names = names.expect("Tab reaches a row");
    assert_eq!(names[..2], ["Open", "Open to the side"], "{names:?}");
    cx.simulate_keystrokes("escape");
    assert!(menu_names(cx).is_empty());
    assert_eq!(opens(cx), names, "the row has the focus again");
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.press("enter", cx));
    crate::workspace::tests::wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.panes.iter().any(|p| p.session().is_some()))
    });
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.place, Place::Project);
        assert!(w.history_menu.is_none());
    });
}

/// ⌘⇧K puts the caret in the search wherever the window is: History's own, the project's list from
/// any other place, and History's again when no project is open.
#[gpui_kit::test]
fn the_search_keys_work_in_every_place(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    let types = |lands: Place, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("secondary-shift-k");
        cx.simulate_input("abc");
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.shown_place(), lands);
            assert!(!w.extensions_open && w.settings_view().is_none());
            assert_eq!(w.sessions_filter.read(cx).value(), "abc");
        });
        cx.simulate_keystrokes("escape");
        workspace.read_with(cx, |w, cx| {
            assert_eq!(w.sessions_filter.read(cx).value(), "", "Esc clears it")
        });
    };
    for (place, lands) in [
        (Place::Project, Place::Project),
        (Place::Home, Place::Project),
        (Place::Room, Place::Project),
        (Place::History, Place::History),
    ] {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_place(place, window, cx)));
        types(lands, cx);
    }
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.show_place(Place::Project, window, cx);
            w.show_extensions(window, cx)
        })
    });
    types(Place::Project, cx);
    cx.simulate_keystrokes("secondary-shift-w");
    assert_eq!(workspace.read_with(cx, |w, _| w.shown_place()), Place::Home);
    types(Place::History, cx);
}

/// The dates of a long history are read once, not at each frame: the cells stay until the
/// workspace notifies or the filter changes.
#[gpui_kit::test]
fn a_frame_reads_no_history_again(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    workspace.update(cx, |w, cx| {
        let row = |ix: usize| SessionSummary {
            id: format!("h{ix}"),
            cwd: w.project.clone(),
            title: Some(format!("History {ix}")),
            updated_at: Some("2026-11-11T09:30:00Z".into()),
        };
        w.history = (0..3000).map(|ix| (w.project.clone(), row(ix))).collect();
        cx.notify();
    });
    press("place-history", cx);
    let made = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let w = workspace.read(cx);
            let days = w.lines.days.borrow();
            let (_, cells) = days.as_ref().expect("the cells");
            (std::rc::Rc::as_ptr(cells) as *const (), cells.len())
        })
    };
    let first = made(cx);
    assert_eq!(first.1, 3001);
    assert_eq!(made(cx), first, "a frame makes none");
    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("History 2999");
    assert_eq!(made(cx).1, 2, "its day and it");
}
