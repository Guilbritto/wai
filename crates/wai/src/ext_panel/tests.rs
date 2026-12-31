//! The panel's tests: every node drawn and clicked, then a sample extension in the workspace.

use std::cell::RefCell;
#[cfg(unix)]
use std::path::Path;
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, ElementId, Entity, ScrollDelta, ScrollEvent, SharedString, TestAppContext,
    VisualTestContext, point, px,
};
use serde_json::{Value, json};
use wai_ext::panel::{self, Node};
use wai_settings::Settings;

use super::{ExtPanel, PanelAction, lucide};
use crate::app;
#[cfg(unix)]
#[cfg(unix)]
use crate::workspace::Workspace;

/// An `ExtPanel` alone in a window.
fn panel_window(cx: &mut TestAppContext) -> (Entity<ExtPanel>, &mut VisualTestContext) {
    cx.update(|cx| app::init(&Settings::default(), cx));
    let (window, panel) = cx
        .update(|cx| {
            gpui_kit::open_window(Default::default(), cx, |_, cx| {
                cx.new(|_| ExtPanel::new("Cards".into()))
            })
        })
        .expect("open window");
    let cx = Box::leak(Box::new(VisualTestContext::from_window(window, cx)));
    (panel, cx)
}

fn show(panel: &Entity<ExtPanel>, tree: Value, cx: &mut VisualTestContext) {
    panel.update(cx, |p, cx| p.set_tree(panel::parse(&tree), cx));
    cx.update(|window, cx| window.render_frame(cx));
}

fn shown(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some_and(|e| e.visible()))
}

fn name(id: &str) -> ElementId {
    ElementId::Name(SharedString::from(id.to_string()))
}

/// Each kind of bad node is drawn as one muted line; the good ones around it still show.
#[gpui_kit::test]
fn shows_only_the_drawn_tree(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let a = json!({"type": "text", "text": "a"});
    let shows = |tree: &Value, cx: &mut VisualTestContext| {
        panel.read_with(cx, |p, _| p.shows(&panel::parse(tree)))
    };
    assert!(!shows(&a, cx));
    show(&panel, a.clone(), cx);
    assert!(shows(&a, cx));
    assert!(!shows(&json!({"type": "text", "text": "b"}), cx));
}

#[gpui_kit::test]
fn unknown_node_renders_placeholder(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "sparkline", "points": [1, 2]},
            {"type": "button", "id": "go", "label": "Go"},
        ]}),
        cx,
    );
    assert!(cx.debug_bounds("panel-unsupported").is_some());
    assert!(shown(name("panel-button:go"), cx));

    // Too deep: the whole panel says so.
    let mut deep = json!({"type": "text", "text": "leaf"});
    for _ in 0..panel::MAX_DEPTH {
        deep = json!({"type": "column", "children": [deep]});
    }
    show(&panel, deep, cx);
    assert!(cx.debug_bounds("panel-too-large").is_some());
    assert!(cx.debug_bounds("panel-unsupported").is_none());
}

/// The renderer never panics on what fits in one message (4 MB): broken nodes, 128 KB
/// strings in every field, 50,000 list items, every node kind; and a tree with too many nodes
/// says so.
#[gpui_kit::test]
fn hostile_trees_render(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let huge = "x\n".repeat(1 << 16);
    let mut items: Vec<_> = (0..50_000)
        .map(|n| match n % 3 {
            0 => json!({"id": "same", "title": "t", "subtitle": "s", "badge": "b"}),
            1 => json!({"id": n.to_string(), "title": "t"}),
            _ => json!(n),
        })
        .collect();
    let big = json!({"id": "big", "title": huge, "subtitle": huge, "badge": huge});
    items.splice(0..0, [big.clone(), big]);
    let tree = json!({"type": "column", "children": [
        {"type": "list", "items": items},
        {"type": "list", "items": [], "fill": true},
        {"type": "text", "text": huge, "muted": true},
        {"type": "markdown", "text": "# Title\n\n```rust\nfn main() {}\n```\n| a |\n|---|"},
        {"type": "markdown", "text": huge},
        {"type": "row", "children": [
            {"type": "button", "id": "b", "label": huge, "style": "danger"},
            {"type": "input", "id": "i", "placeholder": huge, "value": huge},
            {"type": "select", "id": "s", "options": []},
            {"type": "select", "id": "t", "options": [huge], "value": huge},
            {"type": "checkbox", "id": "c", "label": huge, "checked": 1},
            {"type": "list", "items": [{"id": "x", "title": "t"}], "fill": true},
            {"type": "progress", "value": 2},
            {"type": "progress", "value": -2},
        ]},
        {"type": "row", "children": [1, "a", null, [], {}]},
        {"type": "column", "children": []},
    ]});
    let wire = serde_json::to_vec(&tree).unwrap().len();
    assert!(
        wire <= wai_ext::MAX_MESSAGE,
        "{wire} bytes: more than a message"
    );
    for tree in [json!(null), json!([]), tree] {
        show(&panel, tree, cx);
    }
    // The first list is node 2, after the root column.
    let row = cx.update(|window, _| {
        let rows = window
            .within(("panel-list", 2usize))
            .find_all(("panel-item", 0usize));
        rows.first().is_some_and(|row| row.visible())
    });
    assert!(row, "list rows");
    let mut cut = 0;
    let tree = panel.read_with(cx, |p, _| p.tree.clone());
    tree.unwrap().unwrap().walk(&mut |node| {
        if let Node::Text { text, .. } | Node::Markdown(text) = node {
            assert!(text.chars().count() <= panel::TEXT_CHARS + 1);
            cut += usize::from(text.ends_with('…'));
        }
    });
    assert_eq!(cut, 2, "the huge text and markdown are cut");

    let nodes = vec![json!({"type": "badge", "text": "b"}); panel::MAX_NODES];
    show(&panel, json!({"type": "column", "children": nodes}), cx);
    assert!(cx.debug_bounds("panel-too-large").is_some());
}

/// A `fill` list takes the panel's remaining height, through columns only; an input's
/// placeholder follows each render.
#[gpui_kit::test]
fn fill_and_placeholder_follow_the_tree(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let items: Vec<_> = (0..200)
        .map(|n| json!({"id": n.to_string(), "title": "t"}))
        .collect();
    let list = |fill: bool| json!({"type": "list", "fill": fill, "items": items});
    let tree = |list: Value, placeholder: &str| {
        json!({"type": "column", "children": [
            {"type": "input", "id": "q", "placeholder": placeholder},
            {"type": "column", "children": [list]},
            {"type": "button", "id": "after", "label": "After"},
        ]})
    };
    let placeholder = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.find("input-state").placeholder().map(str::to_owned))
    };
    let below = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let after = window.find(name("panel-button:after")).bounds();
            after.bottom() <= window.viewport_size().height
        })
    };

    show(&panel, tree(list(false), "First"), cx);
    assert!(shown(("panel-item", 11usize), cx) && !shown(("panel-item", 30usize), cx));
    assert_eq!(placeholder(cx).as_deref(), Some("First"));

    show(&panel, tree(list(true), "Second"), cx);
    assert!(
        shown(("panel-item", 20usize), cx),
        "the list fills the panel"
    );
    assert!(below(cx), "what follows the list stays in view");
    assert_eq!(placeholder(cx).as_deref(), Some("Second"));

    // In a row, `fill` has no height to take.
    let row = json!({"type": "row", "children": [list(true)]});
    show(&panel, tree(row, "Second"), cx);
    assert!(!shown(("panel-item", 20usize), cx));
}

/// R57: a list in a column in a row keeps 160 px beside a sibling as wide as the row is
/// (a long line of text, all but ~40 px of this window), instead of being squeezed to that.
#[gpui_kit::test]
fn row_column_list_keeps_min_width(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let list = json!({"type": "list", "items": [{"id": "0", "title": "t"}]});
    show(
        &panel,
        json!({"type": "row", "children": [
            {"type": "column", "children": [list]},
            {"type": "text", "text": "x".repeat(175)},
        ]}),
        cx,
    );

    let width = (cx.debug_bounds("panel-group-row:0").expect("the row"))
        .size
        .width;
    assert!(width >= px(160.), "{width:?}");
}

/// R56: nor below a row, even in a column: such a list keeps its own height (it does not
/// collapse) and the panel still scrolls.
#[gpui_kit::test]
fn fill_below_a_row_keeps_the_panel_scrolling(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let items: Vec<_> = (0..200)
        .map(|n| json!({"id": n.to_string(), "title": "t"}))
        .collect();
    let lines: Vec<_> = (0..80)
        .map(|n| json!({"type": "text", "text": format!("line {n}")}))
        .collect();
    let list = json!({"type": "list", "fill": true, "items": items});
    let column = json!({"type": "column", "children": [list]});
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "row", "children": [column]},
            {"type": "column", "children": lines},
            {"type": "button", "id": "after", "label": "After"},
        ]}),
        cx,
    );
    assert!(shown(("panel-item", 0usize), cx), "the list's rows show");
    assert!(!shown(("panel-item", 30usize), cx), "at its own height");

    let top = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.find(name("panel-button:after")).bounds().top())
    };
    let before = top(cx);
    // Over the lines below the list: the list scrolls itself.
    let position = cx.update(|window, _| point(px(20.), window.viewport_size().height - px(20.)));
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., -20.)),
        ..Default::default()
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(top(cx) < before, "the panel scrolls");
}

/// A `fill` row below columns takes the height left, its fixed column keeps its width, and
/// each column scrolls on its own; the scroll survives a render with more nodes above. Below
/// a row, `fill` does nothing.
#[gpui_kit::test]
fn fill_row_splits_and_scrolls(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let tree = |head: usize| {
        let list: Vec<_> = (0..80)
            .map(|n| json!({"type": "button", "id": format!("a{n}"), "label": "A"}))
            .collect();
        let mut kids: Vec<_> = (0..head)
            .map(|_| json!({"type": "text", "text": "head"}))
            .collect();
        kids.push(json!({"type": "row", "fill": true, "children": [
            {"type": "column", "width": 200, "children": list},
            {"type": "column", "children": [{"type": "button", "id": "detail", "label": "D"}]},
        ]}));
        json!({"type": "column", "children": kids})
    };
    show(&panel, tree(1), cx);
    let bounds =
        |id: ElementId, cx: &mut VisualTestContext| cx.update(|window, _| window.find(id).bounds());
    let list = bounds(("panel-fill", 0usize).into(), cx);
    assert_eq!(list.size.width, px(200.));
    let height = cx.update(|window, _| window.viewport_size().height);
    assert!(
        list.bottom() > height - px(20.),
        "{list:?} fills to {height:?}"
    );
    assert!(shown(name("panel-button:a0"), cx));
    assert!(
        !shown(name("panel-button:a79"), cx),
        "the column scrolls, not the panel"
    );

    let (a0, detail) = (
        bounds(name("panel-button:a0"), cx).top(),
        bounds(name("panel-button:detail"), cx).top(),
    );
    cx.simulate_event(ScrollEvent {
        position: list.center(),
        delta: ScrollDelta::Lines(point(0., -20.)),
        ..Default::default()
    });
    cx.update(|window, cx| window.render_frame(cx));
    let scrolled = bounds(name("panel-button:a0"), cx).top();
    assert!(scrolled < a0, "the list scrolls");
    assert_eq!(bounds(name("panel-button:detail"), cx).top(), detail);

    show(&panel, tree(2), cx);
    let again = bounds(name("panel-button:a0"), cx).top();
    assert!(
        again < a0,
        "the scroll survives a node more above: {again:?} {a0:?}"
    );

    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "row", "children": [{"type": "row", "fill": true, "children": []}]},
        ]}),
        cx,
    );
    assert!(
        !shown(("panel-fill", 0usize), cx),
        "below a row it is a plain row"
    );
}

/// A collapsed column is a 28 px strip and does not draw its children.
#[gpui_kit::test]
fn collapsed_column_is_a_narrow_strip(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "row", "children": [
            {"type": "column", "collapsed": true, "title": "Code Review Done Long Title",
             "badge": "0", "children": [{"type": "button", "id": "hidden", "label": "H"}]},
            {"type": "column", "children": [{"type": "text", "text": "plain"}]},
        ]}),
        cx,
    );
    let strip = cx.update(|window, _| window.find(("panel-strip", 2usize)).bounds());
    assert_eq!(strip.size.width, px(28.));
    assert!(!shown(name("panel-button:hidden"), cx));
}

/// In a fill row a collapsed column's cell is as narrow as its strip; its sibling takes the rest.
#[gpui_kit::test]
fn collapsed_column_in_a_fill_row_stays_narrow(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "children": [{"type": "row", "fill": true, "children": [
            {"type": "column", "collapsed": true, "title": "Done", "badge": "0",
             "children": []},
            {"type": "column", "children": [{"type": "text", "text": "plain"}]},
        ]}]}),
        cx,
    );
    let bounds = |id: (&'static str, usize), cx: &mut VisualTestContext| {
        cx.update(|window, _| window.find(id).bounds())
    };
    let strip = bounds(("panel-strip", 3), cx);
    assert_eq!(strip.size.width, px(28.));
    let rest = bounds(("panel-fill", 1), cx);
    let width = cx.update(|window, _| window.viewport_size().width);
    assert!(rest.size.width > width - px(80.), "{rest:?} of {width:?}");
}

/// The Jira board: strips, then wide columns that share what the 300 px detail leaves.
fn board_tree() -> Value {
    let long = "Relatorio quebra com escopo vazio e ainda tem muito mais texto aqui";
    let mut cols: Vec<Value> = (0..6)
        .map(|i| {
            json!({"type": "column", "collapsed": true, "title": format!("Empty {i}"),
                   "badge": "0", "children": []})
        })
        .collect();
    cols.extend((0..4).map(|i| {
        json!({"type": "column", "title": format!("Col {i}"), "badge": "1", "children": [
            {"type": "card", "id": format!("sel:jira:card:{i}"), "children": [
                {"type": "text", "text": long, "style": "strong"}]}]})
    }));
    json!({"type": "column", "children": [{"type": "row", "fill": true, "children": [
        {"type": "column", "children": [{"type": "row", "fill": true, "children": cols}]},
        {"type": "column", "framed": true, "width": 300, "children": [
            {"type": "text", "text": "detail"}]},
    ]}]})
}

fn board_window(cx: &mut TestAppContext) -> (Entity<ExtPanel>, &mut VisualTestContext) {
    cx.update(|cx| app::init(&Settings::default(), cx));
    let options = gpui_kit::WindowOptions {
        window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds {
            origin: point(px(0.), px(0.)),
            size: gpui_kit::size(px(1320.), px(620.)),
        })),
        ..Default::default()
    };
    let (window, panel) = cx
        .update(|cx| {
            gpui_kit::open_window(options, cx, |_, cx| {
                cx.new(|_| ExtPanel::new("Cards".into()))
            })
        })
        .expect("open window");
    let cx = Box::leak(Box::new(VisualTestContext::from_window(window, cx)));
    (panel, cx)
}

/// Wide columns in a fill row shrink to share the width: all of them end left of the detail,
/// and a card's summary wraps inside its column.
#[gpui_kit::test]
fn board_columns_share_the_width_left_of_the_detail(cx: &mut TestAppContext) {
    let (panel, cx) = board_window(cx);
    show(&panel, board_tree(), cx);
    let frames: Vec<_> = (1..200usize)
        .filter_map(|k| cx.update(|window, _| window.try_find(("panel-frame", k))))
        .map(|e| e.bounds())
        .collect();
    let detail = frames
        .iter()
        .find(|b| b.size.width == px(300.))
        .expect("detail frame");
    let cols: Vec<_> = frames.iter().filter(|b| b.size.width != px(300.)).collect();
    assert_eq!(cols.len(), 4, "{frames:?}");
    let strips: Vec<_> = (1..200usize)
        .filter_map(|k| cx.update(|window, _| window.try_find(("panel-strip", k))))
        .map(|e| e.bounds())
        .collect();
    assert_eq!(strips.len(), 6);
    let last = strips.iter().map(|b| b.right()).max().unwrap();
    assert!(
        last <= detail.left(),
        "strip {last:?} under detail {detail:?}"
    );
    for c in cols {
        assert!(c.right() <= detail.left(), "{c:?} under detail {detail:?}");
        assert!(c.size.width < px(300.), "{c:?} does not wrap");
    }
}

/// A collapsed column in a fill row is as tall as the row, its count at the top.
#[gpui_kit::test]
fn collapsed_strip_fills_the_row_height(cx: &mut TestAppContext) {
    let (panel, cx) = board_window(cx);
    show(&panel, board_tree(), cx);
    let strip = cx.update(|window, _| window.find(("panel-strip", 5usize)).bounds());
    let top = (1..200usize)
        .filter_map(|k| cx.update(|window, _| window.try_find(("panel-frame", k))))
        .map(|e| e.bounds())
        .next()
        .unwrap();
    assert_eq!(strip.top(), top.top(), "{strip:?} vs {top:?}");
    assert_eq!(strip.size.height, top.size.height, "{strip:?} vs {top:?}");
}

/// A framed column in a fill row stretches to its height, so its spacer pins what follows
/// to the bottom.
#[gpui_kit::test]
fn framed_column_pins_after_spacer_to_the_bottom(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "children": [{"type": "row", "fill": true, "children": [
            {"type": "column", "width": 200, "children": [{"type": "text", "text": "a"}]},
            {"type": "column", "framed": true, "children": [
                {"type": "text", "text": "top"},
                {"type": "spacer"},
                {"type": "button", "id": "f", "label": "F"},
            ]},
        ]}]}),
        cx,
    );
    let frame = cx.update(|window, _| window.find(("panel-frame", 5usize)).bounds());
    let button = cx.update(|window, _| window.find(name("panel-button:f")).bounds());
    assert!(
        frame.bottom() - button.bottom() < px(24.),
        "{button:?} in {frame:?}"
    );
}

/// A titled column draws its frame and the header's badge; a plain one draws neither.
#[gpui_kit::test]
fn titled_column_draws_its_header(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "title": "Test", "badge": "2", "tone": "success",
               "children": [{"type": "text", "text": "x"}]}),
        cx,
    );
    assert!(shown(("panel-frame", 1usize), cx));
    assert!(shown(("panel-frame-badge", 1usize), cx));
}

#[gpui_kit::test]
fn plain_column_is_not_framed(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "children": [{"type": "text", "text": "x"}]}),
        cx,
    );
    assert!(!shown(("panel-frame", 1usize), cx));
}

/// A text's line breaks show as lines.
#[gpui_kit::test]
fn text_breaks_lines(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let below = |text: &str, cx: &mut VisualTestContext| {
        show(
            &panel,
            json!({"type": "column", "children": [
                {"type": "text", "text": text},
                {"type": "button", "id": "b", "label": "B"},
            ]}),
            cx,
        );
        cx.update(|window, _| window.find(name("panel-button:b")).bounds().top())
    };
    let one = below("a", cx);
    let three = below("a\nb\nc", cx);
    assert!(three - one > px(20.), "{one:?} {three:?}");
}

/// Each action the panel sends, with the form's values.
fn actions(
    panel: &Entity<ExtPanel>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<(String, Value)>>> {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let log = sent.clone();
    cx.update(|_, cx| {
        cx.subscribe(panel, move |_, a: &PanelAction, _| {
            log.borrow_mut().push((a.action.clone(), a.values.clone()))
        })
        .detach()
    });
    sent
}

fn sent(actions: &Rc<RefCell<Vec<(String, Value)>>>) -> Vec<String> {
    actions.borrow().iter().map(|(a, _)| a.clone()).collect()
}

#[gpui_kit::test]
fn menu_shows_without_foot(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "menu", "items": [{"id": "a", "label": "A"}]},
        ]}),
        cx,
    );
    assert!(shown(("panel-menu", 2usize), cx));
}

/// A foot hides its menus until the pointer is over it.
#[gpui_kit::test]
fn foot_menu_shows_on_hover(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, point, px};

    let (panel, cx) = panel_window(cx);
    panel.update(cx, |p, _| p.foot = true);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "menu", "items": [{"id": "a", "label": "A"}]},
        ]}),
        cx,
    );
    let menu = ("ext-foot-menu", 2usize);
    let drawn = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(menu).visible()
        })
    };
    // The pointer starts at the window's corner, over the foot.
    cx.simulate_mouse_move(point(px(0.), px(200.)), None, Modifiers::none());
    assert!(!drawn(cx), "hidden until hovered");
    cx.simulate_mouse_move(point(px(400.), px(2.)), None, Modifiers::none());
    assert!(drawn(cx), "shown on hover");
    cx.simulate_mouse_move(point(px(0.), px(200.)), None, Modifiers::none());
    assert!(!drawn(cx), "hidden again");
}

fn frame(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
}

fn ms(n: u64) -> std::time::Duration {
    std::time::Duration::from_millis(n)
}

fn timeout() -> Vec<(String, Value)> {
    vec![("say".to_string(), json!({"bubble": "timeout"}))]
}

fn say(text: &str) -> Value {
    json!({"type": "bubble", "id": "say", "text": text})
}

#[gpui_kit::test]
fn bubble_times_out_and_reports_it(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    show(&panel, say("Oi"), cx);
    assert!(shown(name("panel-bubble:say"), cx));
    cx.executor().advance_clock(ms(4_000));
    cx.run_until_parked();
    assert_eq!(*sent.borrow(), timeout());
    frame(cx);
    assert!(!shown(name("panel-bubble:say"), cx));
}

#[gpui_kit::test]
fn bubble_click_reports_click(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    show(&panel, say("Oi"), cx);
    cx.executor().advance_clock(ms(300));
    cx.run_until_parked();
    click(name("panel-bubble:say"), cx);
    cx.executor().advance_clock(ms(200));
    cx.run_until_parked();
    assert_eq!(
        *sent.borrow(),
        vec![("say".to_string(), json!({"bubble": "click"}))]
    );
    assert_eq!(cx.opened_url(), None);
}

#[gpui_kit::test]
fn bubble_click_opens_its_url(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let pr = "https://github.com/o/r/pull/1";
    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    let bubble = json!({"type": "bubble", "id": "say", "text": "Oi", "sticky": true, "url": pr});
    show(&panel, bubble, cx);
    // Shrunk to its "!" by now.
    cx.executor().advance_clock(ms(7_000));
    cx.run_until_parked();
    click(name("panel-bubble:say"), cx);
    cx.executor().advance_clock(ms(200));
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some(pr));
    assert_eq!(
        *sent.borrow(),
        vec![("say".to_string(), json!({"bubble": "click"}))]
    );
}

#[gpui_kit::test]
fn leaving_bubble_does_not_open_its_url(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    let pr = "https://github.com/o/r/pull/1";
    show(
        &panel,
        json!({"type": "bubble", "id": "say", "text": "Oi", "url": pr}),
        cx,
    );
    // Timed out at 2,660 ms, still leaving until 2,810 ms.
    cx.executor().advance_clock(ms(2_700));
    cx.run_until_parked();
    click(name("panel-bubble:say"), cx);
    cx.executor().advance_clock(ms(200));
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), None);
    assert_eq!(*sent.borrow(), timeout());
}

#[gpui_kit::test]
fn bubble_waits_while_typing(cx: &mut TestAppContext) {
    use crate::chat::PromptTyping;

    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    cx.update(|_, cx| cx.set_global(PromptTyping(true)));
    show(&panel, say("Oi"), cx);
    cx.executor().advance_clock(ms(20_000));
    cx.run_until_parked();
    assert!(sent.borrow().is_empty());
    cx.update(|_, cx| cx.set_global(PromptTyping(false)));
    cx.run_until_parked();
    cx.executor().advance_clock(ms(4_000));
    cx.run_until_parked();
    assert_eq!(*sent.borrow(), timeout());
}

#[gpui_kit::test]
fn new_text_restarts_the_bubble(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    show(&panel, say("Oi"), cx);
    cx.executor().advance_clock(ms(2_700));
    cx.run_until_parked();
    show(&panel, say("Tchau"), cx);
    cx.executor().advance_clock(ms(1_000));
    cx.run_until_parked();
    assert!(sent.borrow().is_empty());
    cx.executor().advance_clock(ms(3_000));
    cx.run_until_parked();
    assert_eq!(*sent.borrow(), timeout());
}

#[gpui_kit::test]
fn typing_dims_a_collapsed_bubble(cx: &mut TestAppContext) {
    use crate::chat::PromptTyping;

    let (panel, cx) = panel_window(cx);
    let sent = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "bubble", "id": "say", "text": "Oi", "sticky": true}),
        cx,
    );
    cx.executor().advance_clock(ms(7_000));
    cx.run_until_parked();
    assert!(panel.read_with(cx, |p, _| p.ticker.is_none()));
    let n = Rc::new(RefCell::new(0));
    let count = n.clone();
    cx.update(|_, cx| {
        cx.observe(&panel, move |_, _| *count.borrow_mut() += 1)
            .detach()
    });
    cx.update(|_, cx| cx.set_global(PromptTyping(true)));
    cx.run_until_parked();
    assert!(*n.borrow() > 0);
    assert!(sent.borrow().is_empty());
}

/// One of every v2 node: none is drawn as unsupported.
#[gpui_kit::test]
fn every_node_renders(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let menu = json!({"type": "menu", "items": [{"id": "m", "label": "M"}]});
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "card", "id": "c", "title": "T", "subtitle": "S", "badge": "B",
             "icon": "git-pull-request", "children": [{"type": "text", "text": "x", "mono": true}]},
            {"type": "card", "children": []},
            {"type": "section", "id": "s", "title": "S", "badge": "2", "children": [
                {"type": "kv", "items": [{"key": "k", "value": "v"}]},
            ]},
            {"type": "table", "columns": [{"title": "A"}, {"title": "B", "width": 60}], "rows": [
                {"id": "r", "cells": ["x", {"type": "badge", "text": "ok", "tone": "success"}]},
                {"cells": [{"type": "link", "text": "l", "url": "https://example.com"}]},
            ]},
            {"type": "log", "text": "a\n\tb"},
            {"type": "alert", "tone": "warning", "title": "W", "text": "w"},
            {"type": "link", "text": "l", "url": "https://example.com/a"},
            {"type": "link", "text": "l", "url": "https://example.com/b", "icon": "external-link", "icon_only": true},
            {"type": "icon", "name": "check", "tone": "success"},
            {"type": "bubble", "id": "say", "text": "Oi"},
            {"type": "spinner", "label": "busy"},
            {"type": "spinner"},
            {"type": "divider"},
            {"type": "row", "children": [{"type": "text", "text": "a"}, {"type": "spacer"}, menu]},
            {"type": "menu", "label": "More", "icon": "ellipsis", "items": []},
            {"type": "input", "id": "i", "placeholder": "p", "multiline": true, "rows": 3},
            {"type": "button", "id": "b", "label": "B", "icon": "copy", "disabled": true},
            {"type": "badge", "text": "d", "tone": "danger"},
            {"type": "progress", "value": 0.4},
            {"type": "text", "text": "T", "style": "heading"},
            {"type": "text", "text": "T", "style": "strong"},
            {"type": "text", "text": "T", "style": "label", "mono": true, "muted": true},
            {"type": "path", "id": "pa", "pick": "file"},
            {"type": "path", "id": "pb", "pick": "folder", "editable": false, "value": "/opt"},
        ]}),
        cx,
    );
    assert!(cx.debug_bounds("panel-unsupported").is_none());
    assert!(shown(("panel-card", 2usize), cx));
    assert!(shown(name("panel-section:s"), cx));
    assert!(shown(("panel-row", 1usize), cx));
    assert!(shown(("panel-log-line", 1usize), cx));
    assert!(lucide("git-pull-request").is_some() && lucide("no-such-icon").is_none());
}

fn drawer_tree(drawer: bool) -> Value {
    let mut kids = vec![json!({"type": "button", "id": "board", "label": "Board"})];
    if drawer {
        kids.push(
            json!({"type": "drawer", "id": "card", "title": "EC-1", "icon": "bookmark",
            "end": [{"type": "button", "id": "next", "label": "Next"}],
            "children": [{"type": "button", "id": "move", "label": "Move"}]}),
        );
    }
    json!({"type": "column", "children": kids})
}

fn found(id: &str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find(name(id)).is_some())
}

/// Past a slide, with what it unblocked drawn.
fn slid(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(ms(200));
    cx.run_until_parked();
    frame(cx);
}

#[gpui_kit::test]
fn drawer_draws_over_the_panel_and_sends_its_buttons(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(&panel, drawer_tree(true), cx);
    slid(cx);
    assert!(found("panel-drawer:card", cx));
    assert!(found("panel-button:board", cx));
    assert!(cx.debug_bounds("panel-unsupported").is_none());
    click(name("panel-button:next"), cx);
    click(name("panel-button:move"), cx);
    assert_eq!(sent(&acts), ["next", "move"]);
}

fn sheet_tree(sheet: bool) -> Value {
    let mut kids = vec![json!({"type": "button", "id": "behind", "label": "Behind"})];
    if sheet {
        kids.push(
            json!({"type": "sheet", "id": "pair", "title": "Pair a device", "icon": "smartphone",
            "children": [{"type": "input", "id": "code", "placeholder": "Code"},
                         {"type": "checkbox", "id": "agree", "label": "Agree", "action": true}],
            "actions": [{"type": "button", "id": "go", "label": "Pair", "style": "primary"}]}),
        );
    }
    json!({"type": "column", "children": kids})
}

#[gpui_kit::test]
fn sheet_draws_over_the_panel_and_sends_its_buttons(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(&panel, sheet_tree(true), cx);
    assert!(found("panel-sheet:pair", cx));
    assert!(found("panel-sheet-cancel:pair", cx));
    assert!(cx.debug_bounds("panel-unsupported").is_none());
    click(name("panel-button:go"), cx);
    assert_eq!(sent(&acts), ["go"]);
    // A checkbox with `action` sends on toggle, with the form's values.
    click(name("panel-checkbox:agree"), cx);
    let acts = acts.borrow();
    assert_eq!(acts[1].0, "agree");
    assert_eq!(acts[1].1["agree"], json!(true));
}

#[gpui_kit::test]
fn sheet_cancel_and_escape_send_its_id_and_hide_it(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(&panel, sheet_tree(true), cx);
    click(name("panel-sheet-cancel:pair"), cx);
    assert_eq!(sent(&acts), ["pair"]);
    assert!(!found("panel-sheet:pair", cx));
    // Still in the tree: it stays closed, until a tree leaves it out.
    show(&panel, sheet_tree(true), cx);
    assert!(!found("panel-sheet:pair", cx));
    show(&panel, sheet_tree(false), cx);
    show(&panel, sheet_tree(true), cx);
    assert!(found("panel-sheet:pair", cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(sent(&acts), ["pair", "pair"]);
    assert!(!found("panel-sheet:pair", cx));
}

#[gpui_kit::test]
fn sheet_updates_in_place_and_closes_when_left_out(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(&panel, sheet_tree(true), cx);
    let mut tree = sheet_tree(true);
    tree["children"][1]["title"] = json!("Pair again");
    show(&panel, tree, cx);
    assert!(found("panel-sheet:pair", cx));
    show(&panel, sheet_tree(false), cx);
    assert!(!found("panel-sheet:pair", cx));
    assert!(found("panel-button:behind", cx));
}

#[gpui_kit::test]
fn table_rows_select_tint_nest_and_hold_inputs(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "table", "columns": [{"title": "Key"}, {"title": "Value", "width": 160}], "rows": [
            {"id": "p", "selected": true, "tone": "added", "cells": ["PR", "x"], "children": [
                {"cells": ["child", {"type": "input", "id": "v", "placeholder": "Value", "value": "1"}],
                 "tone": "removed"},
                {"cells": ["second", "y"], "tone": "warning"}]},
            {"cells": ["other", "z"]}]}),
        cx,
    );
    // Four rows: the parent, its two children, the other.
    assert!(shown(("panel-row", 3usize), cx));
    assert!(!shown(("panel-row", 4usize), cx));
    assert!(panel.read_with(cx, |p, _| p.inputs.contains_key("v")));
    // The disclosure folds the children; the row itself still sends its id.
    click(name("panel-row-toggle:p"), cx);
    assert!(!shown(("panel-row", 2usize), cx));
    assert!(sent(&acts).is_empty());
    click(name("panel-row-toggle:p"), cx);
    assert!(shown(("panel-row", 3usize), cx));
    click(("panel-row", 0usize), cx);
    assert_eq!(sent(&acts), ["p"]);
    // The form reads a cell input's text.
    let form = panel.read_with(cx, |p, cx| p.form(cx));
    assert_eq!(form["v"], json!("1"));
}

#[gpui_kit::test]
fn select_shows_swatches_and_copy_has_no_round_trip(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "select", "id": "avatar", "segmented": true, "value": "Blue",
             "options": ["Plain", {"label": "Blue", "swatch": "plate-1"}]},
            {"type": "select", "id": "menu", "value": "Blue",
             "options": ["Plain", {"label": "Blue", "swatch": "plate-1"}]},
            {"type": "button", "id": "cp", "label": "Copy", "copy": "tailscale serve 8080"},
            {"type": "link", "text": "Copy URL", "copy": "https://x.y"}]}),
        cx,
    );
    assert!(found("panel-segment:avatar:Blue", cx) && found("panel-select:menu", cx));
    click(name("panel-button:cp"), cx);
    // On the clipboard, nothing sent, and the button says so.
    let clip = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(clip.as_deref(), Some("tailscale serve 8080"));
    assert!(sent(&acts).is_empty());
    let copied = panel.read_with(cx, |p, _| p.is_copied("cp"));
    assert!(copied);
    // "Copied" ends by itself.
    cx.executor().advance_clock(ms(2000));
    cx.run_until_parked();
    assert!(!panel.read_with(cx, |p, _| p.is_copied("cp")));
}

#[gpui_kit::test]
fn closed_drawer_slides_out_before_the_next_tree(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(&panel, drawer_tree(true), cx);
    slid(cx);
    click(name("panel-drawer-close:card"), cx);
    assert_eq!(sent(&acts), ["card"]);
    // The answer waits while the drawer slides out.
    let after = json!({"type": "column", "children": [
        {"type": "button", "id": "after", "label": "After"}]});
    show(&panel, after, cx);
    assert!(found("panel-drawer:card", cx));
    assert!(!found("panel-button:after", cx));
    slid(cx);
    assert!(!found("panel-drawer:card", cx));
    assert!(found("panel-button:after", cx));
    // A new drawer opens again.
    show(&panel, drawer_tree(true), cx);
    assert!(found("panel-drawer:card", cx));
}

#[gpui_kit::test]
fn dismissed_drawer_stays_hidden_until_left_out(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let acts = actions(&panel, cx);
    show(&panel, drawer_tree(true), cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(sent(&acts), ["card"]);
    slid(cx);
    // The extension did not take it out: it stays closed.
    assert!(!found("panel-drawer:card", cx));
    show(&panel, drawer_tree(true), cx);
    assert!(!found("panel-drawer:card", cx));
    show(&panel, drawer_tree(false), cx);
    show(&panel, drawer_tree(true), cx);
    assert!(found("panel-drawer:card", cx));
}

#[gpui_kit::test]
fn drawer_left_out_slides_out(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(&panel, drawer_tree(true), cx);
    show(&panel, drawer_tree(false), cx);
    assert!(found("panel-drawer:card", cx));
    slid(cx);
    assert!(!found("panel-drawer:card", cx));
    assert!(found("panel-button:board", cx));
}

#[gpui_kit::test]
fn only_the_first_drawer_draws(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let second = json!({"type": "drawer", "id": "other", "children": []});
    let tree = json!({"type": "column", "children": [
        {"type": "tabs", "id": "t", "tabs": [
            {"id": "a", "title": "A", "children": []},
            {"id": "b", "title": "B", "children": [
                {"type": "drawer", "id": "hidden", "children": []}]}]},
        drawer_tree(true), second]});
    show(&panel, tree, cx);
    assert!(found("panel-drawer:card", cx));
    assert!(!found("panel-drawer:hidden", cx) && !found("panel-drawer:other", cx));
}

/// Focuses the `query` input and presses Enter.
#[cfg(unix)]
fn enter_in_query(panel: &Entity<ExtPanel>, cx: &mut VisualTestContext) {
    let input = panel.read_with(cx, |p, _| p.inputs.get("query").map(|(s, _)| s.clone()));
    let Some(super::Field::Line(input)) = input else {
        panic!("the query input")
    };
    cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
    cx.simulate_keystrokes("enter");
}

/// Only an input with `submit` sends on Enter; a plain one sends nothing.
#[cfg(unix)]
#[gpui_kit::test]
fn submit_input_sends_on_enter(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "input", "id": "query", "placeholder": "p", "submit": true}),
        cx,
    );
    type_query(&panel, "EC-1240", cx);
    enter_in_query(&panel, cx);
    assert_eq!(sent(&actions), ["query"]);
    assert_eq!(actions.borrow()[0].1["query"], "EC-1240");

    show(
        &panel,
        json!({"type": "input", "id": "query", "placeholder": "p"}),
        cx,
    );
    enter_in_query(&panel, cx);
    assert_eq!(sent(&actions), ["query"], "a plain input sends nothing");
}

/// The x empties the input, and sends only with `submit`; it is hidden while empty.
#[cfg(unix)]
#[gpui_kit::test]
fn clear_empties_and_submits(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    let tree = |submit: bool| {
        json!({"type": "input", "id": "query", "placeholder": "p",
               "clear": true, "submit": submit})
    };
    show(&panel, tree(true), cx);
    assert!(!shown(name("panel-input-clear:query"), cx), "empty: no x");
    type_query(&panel, "EC-1240", cx);
    frame(cx);
    assert!(shown(name("panel-input-clear:query"), cx));
    click(name("panel-input-clear:query"), cx);
    let typed = panel.read_with(cx, |p, cx| p.inputs["query"].0.value(cx));
    assert_eq!(&*typed, "");
    assert_eq!(sent(&actions), ["query"]);
    assert_eq!(actions.borrow()[0].1["query"], "");

    show(&panel, tree(false), cx);
    type_query(&panel, "x", cx);
    frame(cx);
    click(name("panel-input-clear:query"), cx);
    let typed = panel.read_with(cx, |p, cx| p.inputs["query"].0.value(cx));
    assert_eq!(&*typed, "");
    assert_eq!(sent(&actions), ["query"], "no submit: nothing more sent");
}

/// An icon-only button is drawn and clickable. The test API cannot read its tooltip or
/// accessibility label, so those are not asserted.
#[gpui_kit::test]
fn icon_only_button_is_clickable(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "button", "id": "r", "label": "Refresh", "icon": "refresh-cw",
               "icon_only": true}),
        cx,
    );
    assert!(shown(name("panel-button:r"), cx));
    click(name("panel-button:r"), cx);
    assert_eq!(sent(&actions), ["r"]);
}

/// A link with an icon is drawn as a button; one with an unknown icon stays a text link.
#[gpui_kit::test]
fn icon_link_renders_as_a_button(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let link = |icon: &str| {
        json!({"type": "link", "text": "Open on GitHub", "url": "https://github.com",
               "icon": icon})
    };
    show(&panel, link("external-link"), cx);
    assert!(shown(name("panel-link:https://github.com"), cx));
    show(&panel, link("no-such-icon"), cx);
    assert!(!shown(name("panel-link:https://github.com"), cx));
    assert!(shown(("panel-link", 1usize), cx));
}

/// A plain list's rows draw the icon, tone, selection, lead and note; a click still sends the id.
#[gpui_kit::test]
fn plain_list_rows_carry_icon_tone_and_selection(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [{"type": "list", "plain": true, "items": [
            {"id": "a", "title": "A", "icon": "check", "tone": "success", "badge": "Approved",
             "selected": true, "lead": "inventories", "note": "x"},
            {"id": "b", "title": "B", "indent": true},
        ]}]}),
        cx,
    );
    assert!(shown(name("panel-item-icon:a"), cx));
    assert!(!shown(name("panel-item-icon:b"), cx));
    click(("panel-item", 1usize), cx);
    assert_eq!(sent(&actions), ["b"]);
}

/// An icon the panel does not know drops only the icon.
#[gpui_kit::test]
fn unknown_item_icon_still_renders_the_row(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [{"type": "list", "plain": true, "items": [
            {"id": "a", "title": "A", "icon": "no-such-icon"},
        ]}]}),
        cx,
    );
    assert!(shown(("panel-item", 0usize), cx));
    assert!(!shown(name("panel-item-icon:a"), cx));
    assert!(cx.debug_bounds("panel-unsupported").is_none());
    click(("panel-item", 0usize), cx);
    assert_eq!(sent(&actions), ["a"]);
}

/// Lead, title and note stay on one line: the long row is as tall as a short one.
#[gpui_kit::test]
fn long_item_text_stays_on_one_line(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let long = "word ".repeat(60);
    show(
        &panel,
        json!({"type": "column", "width": 200, "children": [{"type": "list", "plain": true, "items": [
            {"id": "s", "title": "Short"},
            {"id": "l", "title": long, "lead": long, "note": long, "badge": "B"},
        ]}]}),
        cx,
    );
    let mut text = |selector: &'static str| cx.debug_bounds(selector).expect("the text line");
    let (short, long) = (text("panel-item-text:s"), text("panel-item-text:l"));
    let row = cx.update(|window, _| window.find(("panel-item", 1usize)).bounds());
    // Wrapping would make the line taller than a short one's.
    assert_eq!(long.size.height, short.size.height);
    // Overflowing would push it, or the badge after it, past the row.
    assert!(long.right() <= row.right() && long.bottom() <= row.bottom());
}

/// In a group a row's fill stays inside the group's line, so the selected one is as wide as
/// the others.
#[gpui_kit::test]
fn grouped_rows_fill_inside_the_line(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "list", "items": [
            {"id": "a", "title": "A", "subtitle": "a"},
            {"id": "b", "title": "B", "subtitle": "b", "selected": true},
            {"id": "c", "title": "C", "subtitle": "c"},
        ]}),
        cx,
    );
    for (ix, slot) in [
        "panel-group-row:0",
        "panel-group-row:1",
        "panel-group-row:2",
    ]
    .into_iter()
    .enumerate()
    {
        let slot = cx.debug_bounds(slot).expect("the group's row");
        let fill = cx.update(|window, _| window.find(("panel-item", ix)).bounds());
        assert_eq!(fill.left() - slot.left(), px(1.), "{ix}: {fill:?} {slot:?}");
        assert_eq!(
            slot.right() - fill.right(),
            px(1.),
            "{ix}: {fill:?} {slot:?}"
        );
        assert_eq!(fill.top() - slot.top(), px(1.), "{ix}: {fill:?} {slot:?}");
    }
}

/// An alert's icon is centred on its first line, with a title or without.
#[gpui_kit::test]
fn alert_icon_sits_on_the_first_line(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let mut icon = |alert: Value| {
        show(&panel, alert, cx);
        let icon = cx.debug_bounds("panel-alert-icon:1").expect("the icon");
        (
            icon,
            cx.update(|window, _| window.find(("panel-alert", 1usize)).bounds()),
        )
    };
    let (one, alert) = icon(json!({"type": "alert", "tone": "info", "text": "One line."}));
    let off = (one.center().y - alert.center().y).abs();
    assert!(off <= px(0.5), "{one:?} in {alert:?}");
    let (two, tall) = icon(json!({"type": "alert", "tone": "danger", "title": "T", "text": "x"}));
    assert!(tall.size.height > alert.size.height);
    assert_eq!(two.top() - tall.top(), one.top() - alert.top());
}

/// A log's lines keep off its edges.
#[gpui_kit::test]
fn log_lines_keep_off_the_edge(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(&panel, json!({"type": "log", "text": "a\nb"}), cx);
    let log = cx.debug_bounds("panel-log").expect("the log");
    let [first, last] =
        [0usize, 1].map(|ix| cx.update(|window, _| window.find(("panel-log-line", ix)).bounds()));
    assert_eq!(first.left() - log.left(), px(10.));
    assert_eq!(first.top() - log.top(), px(6.));
    assert_eq!(
        log.bottom() - last.bottom(),
        px(6.),
        "both lines show whole"
    );
}

/// A grey button and a red one with the same label take the same room: neither has a line.
#[gpui_kit::test]
fn grey_and_red_buttons_are_alike(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "row", "children": [
            {"type": "button", "id": "grey", "label": "Same"},
            {"type": "button", "id": "red", "label": "Same", "style": "danger"},
        ]}),
        cx,
    );
    let [grey, red] = ["panel-button:grey", "panel-button:red"]
        .map(|id| cx.update(|window, _| window.find(name(id)).bounds().size));
    assert_eq!(grey, red);
}

/// A clickable card's count ends at the card's padding: its hover arrow keeps no room there.
#[gpui_kit::test]
fn card_badge_ends_at_the_edge(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "card", "id": "c", "title": "Restore", "subtitle": "s", "badge": "2",
               "children": []}),
        cx,
    );
    let [card, badge] = ["panel-card", "panel-card-badge"]
        .map(|id| cx.update(|window, _| window.find((id, 1usize)).bounds()));
    let left = badge.left() - card.left();
    let right = card.right() - badge.right();
    assert!(right < px(13.), "{badge:?} in {card:?}");
    assert!(left > card.size.width / 2., "{badge:?} in {card:?}");
}

/// A segmented control is as wide as its segments, also in a clickable card.
#[gpui_kit::test]
fn segmented_track_hugs_its_segments(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let select = json!({"type": "select", "id": "s", "segmented": true,
                        "options": ["Day", "Week"]});
    let mut tabs = tabs_tree(None);
    tabs["style"] = json!("segmented");
    for (tree, last) in [
        (select.clone(), "panel-segment:s:Week"),
        (
            json!({"type": "card", "id": "c", "children": [select]}),
            "panel-segment:s:Week",
        ),
        (tabs, "panel-tab:t:help"),
    ] {
        show(&panel, tree, cx);
        let track = cx.debug_bounds("panel-track").expect("the track");
        let last = cx.update(|window, _| window.find(name(last)).bounds());
        assert_eq!(
            track.right() - last.right(),
            px(2.),
            "{last:?} in {track:?}"
        );
    }
}

/// A path field sends its path with `~` expanded; one outside home goes as it is.
#[gpui_kit::test]
fn path_value_reaches_the_form(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "path", "id": "p", "pick": "folder", "value": "~/x"},
            {"type": "path", "id": "q", "pick": "file", "editable": false, "value": "/opt/a"},
            {"type": "button", "id": "go", "label": "Go"},
        ]}),
        cx,
    );
    click(name("panel-button:go"), cx);
    let home = dirs::home_dir().unwrap().to_string_lossy().into_owned();
    let values = actions.borrow()[0].1.clone();
    assert_eq!(values, json!({"p": format!("{home}/x"), "q": "/opt/a"}));
}

/// A well-formed icon name that is not in the catalog shows as unsupported; an unknown
/// optional icon (a button's) is left out.
#[gpui_kit::test]
fn unknown_icon_is_unsupported(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "button", "id": "b", "label": "B", "icon": "no-such-icon"},
        ]}),
        cx,
    );
    assert!(cx.debug_bounds("panel-unsupported").is_none());
    show(&panel, json!({"type": "icon", "name": "no-such-icon"}), cx);
    assert!(cx.debug_bounds("panel-unsupported").is_some());
}

/// A clickable card, table row and menu item send their ids; a button inside the card or
/// the row sends only its own.
#[gpui_kit::test]
fn card_row_and_menu_send_actions(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    // Nodes: column 1, card 2, its button 3, table 4, menu 5.
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "card", "id": "c1", "title": "PR", "children": [
                {"type": "button", "id": "b", "label": "B"},
            ]},
            {"type": "table", "columns": [{"title": "A"}, {"title": "B", "width": 60}],
             "rows": [{"id": "r1", "cells": ["x", {"type": "button", "id": "rb", "label": "Go"}]}]},
            {"type": "menu", "items": [{"id": "m1", "label": "One"}, {"id": "m2", "label": "Two"}]},
        ]}),
        cx,
    );
    // Its padding: not on the button, which may be as wide as the card.
    cx.update(|window, cx| window.click_at(("panel-card", 2usize), point(px(3.), px(3.)), cx));
    cx.run_until_parked();
    click(name("panel-button:b"), cx);
    click(("panel-row", 0usize), cx);
    click(name("panel-button:rb"), cx);
    click(("panel-menu", 5usize), cx);
    cx.update(|window, cx| window.within("items").click(1usize, cx));
    cx.run_until_parked();
    assert_eq!(sent(&actions), ["c1", "b", "r1", "rb", "m2"]);
}

/// A menu's destructive item is the shared red one, and still sends its action.
#[gpui_kit::test]
fn menu_draws_the_red_item(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "menu", "items": [
                {"id": "open", "label": "Open"},
                {"id": "drop", "label": "Drop it", "danger": true},
            ]},
        ]}),
        cx,
    );
    click(("panel-menu", 2usize), cx);
    let red = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("danger-item").label().map(str::to_string)
    });
    assert_eq!(red.as_deref(), Some("Drop it"));
    cx.update(|window, cx| window.within("items").click(1usize, cx));
    cx.run_until_parked();
    assert_eq!(sent(&actions), ["drop"]);
}

/// In every bundled theme the row under the pointer does not pass for the selected one.
#[gpui_kit::test]
fn hovered_row_is_not_the_selected_one(cx: &mut TestAppContext) {
    use crate::appearance::colors::{Palette, contrast};
    use crate::aurora;
    use wai_settings::ThemeChoice::{Dark, Light};

    cx.update(|cx| app::init(&Settings::default(), cx));
    for (mode, dark, light) in [
        (Dark, "wai Titanium", "wai Titanium Light"),
        (Light, "wai Titanium", "wai Titanium Light"),
        (Dark, "wai Aurora", "wai Aurora Light"),
        (Light, "wai Aurora", "wai Aurora Light"),
    ] {
        let mut settings = Settings::default();
        settings.theme.mode = mode;
        settings.theme.dark = Some(dark.into());
        settings.theme.light = Some(light.into());
        let far = cx.update(|cx| {
            let notices = crate::appearance::apply(&settings, None, &[], None, cx);
            assert!(notices.is_empty(), "{notices:?}");
            let ground = Palette::global(cx).noite_2;
            let [hover, chosen] =
                [super::row_hover(cx), aurora::selected(cx)].map(|fill| ground.blend(fill));
            contrast(hover, chosen)
        });
        assert!(far >= 1.07, "{mode:?} {dark}: {far}");
    }
}

/// A switch sends each change at once, the new value in `values`; any action carries it.
#[gpui_kit::test]
fn switch_sends_each_change(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "switch", "id": "auto", "label": "Auto", "checked": true},
            {"type": "button", "id": "go", "label": "Go"},
        ]}),
        cx,
    );
    click(name("panel-button:go"), cx);
    assert_eq!(actions.borrow()[0].1["auto"], true, "the initial value");
    click(name("panel-switch:auto"), cx);
    assert_eq!(sent(&actions), ["go", "auto"]);
    assert_eq!(actions.borrow()[1].1["auto"], false);
    click(name("panel-switch:auto"), cx);
    assert_eq!(actions.borrow()[2].1["auto"], true);
}

/// A row's controls take their own clicks too: a checkbox in a clickable card toggles
/// without sending the card's action.
#[gpui_kit::test]
fn button_in_a_row_sends_only_its_own(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "card", "id": "card", "children": [
            {"type": "row", "children": [
                {"type": "checkbox", "id": "done", "label": "Done"},
                {"type": "button", "id": "go", "label": "Go"},
            ]},
        ]}),
        cx,
    );
    click(name("panel-checkbox:done"), cx);
    click(name("panel-button:go"), cx);
    assert_eq!(
        *actions.borrow(),
        [("go".to_string(), json!({"done": true}))]
    );
}

#[gpui_kit::test]
fn pixels_draw_and_click(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "pixels", "id": "pet", "rows": ["#+.#"], "scale": 3},
            {"type": "pixels", "rows": ["#"], "scale": 2},
        ]}),
        cx,
    );
    let size = cx.update(|w, _| w.find(name("panel-pixels:pet")).bounds().size);
    assert_eq!((size.width, size.height), (px(12.), px(3.)));
    click(name("panel-pixels:pet"), cx);
    assert_eq!(*actions.borrow(), [("pet".to_string(), json!({}))]);
    actions.borrow_mut().clear();
    assert!(shown(("panel-pixels", 3usize), cx));
    click(("panel-pixels", 3usize), cx);
    assert!(sent(&actions).is_empty());
}

/// API 1.18: a coloured grid in a table cell and in a card, a pet-sized grid, a toned bar.
#[gpui_kit::test]
fn palette_pixels_fill_cells_and_progress_takes_a_tone(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let pet = vec!["1".repeat(36); 32];
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "pixels", "id": "pet", "rows": pet, "palette": ["plate-1"], "scale": 1},
            {"type": "table", "columns": [{"title": "Art"}], "rows": [
                {"cells": [{"type": "pixels", "id": "thumb", "rows": ["12"],
                    "palette": ["plate-2", "danger"], "scale": 3}]}]},
            {"type": "card", "title": "C", "children": [
                {"type": "pixels", "id": "in-card", "rows": ["1"], "palette": ["ok"]}]},
            {"type": "progress", "value": 0.9, "tone": "warning"},
            {"type": "progress", "value": 1, "tone": "danger"},
        ]}),
        cx,
    );
    let size = cx.update(|w, _| w.find(name("panel-pixels:pet")).bounds().size);
    assert_eq!((size.width, size.height), (px(36.), px(32.)));
    let thumb = cx.update(|w, _| w.find(name("panel-pixels:thumb")).bounds().size);
    assert_eq!((thumb.width, thumb.height), (px(6.), px(3.)));
    assert!(shown(name("panel-pixels:in-card"), cx));
    assert!(!shown("panel-unsupported", cx));
}

fn scene_tree(sprites: Value) -> Value {
    json!({"type": "scene", "id": "office", "cell": 4, "scale": 2,
        "palette": {"a": "#f00", "b": "#00f"},
        "patterns": {"floor": ["aaaa", "a  a", "a  a", "bbbb"], "dot": ["ab", "ba"]},
        "legend": {".": "floor"},
        "map": ["...", "...", "...", "..."],
        "sprites": sprites, "follow": "u1"})
}

fn rel(id: &str, cx: &mut VisualTestContext) -> (f32, f32, f32, f32) {
    let b = cx.update(|w, _| w.find(name(id)).bounds());
    let c = cx.update(|w, _| w.find(name("panel-scene:office")).bounds());
    let f = |p: gpui_kit::Pixels| f32::from(p);
    (
        f(b.origin.x - c.origin.x),
        f(b.origin.y - c.origin.y),
        f(b.size.width),
        f(b.size.height),
    )
}

/// The (label, badge, tone) the panel's scene holds for sprite `id`: gpui-kit cannot read
/// drawn text, and the draw test above shows those elements exist.
fn sprite_text(
    panel: &Entity<ExtPanel>,
    id: &str,
    cx: &mut VisualTestContext,
) -> (Option<String>, Option<String>, wai_ext::panel::Tone) {
    let tree = panel.read_with(cx, |p, _| p.tree.clone());
    let mut found = None;
    tree.unwrap().unwrap().walk(&mut |node| {
        if let Node::Scene(scene) = node {
            for s in scene.sprites.iter().filter(|s| s.id == id) {
                let own = |t: &Option<std::sync::Arc<str>>| t.as_deref().map(str::to_owned);
                found = Some((own(&s.label), own(&s.badge), s.tone));
            }
        }
    });
    found.unwrap()
}

#[gpui_kit::test]
fn scene_draws_tiles_and_sprites(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        scene_tree(json!([
            {"id": "u1", "x": 1, "y": 3, "pattern": "dot", "label": "Ana", "badge": "Focused", "tone": "info"},
            {"id": "u2", "x": 2, "y": 0, "pattern": "dot"},
        ])),
        cx,
    );
    // 3 x 4 tiles of 4 px, doubled.
    assert_eq!(rel("scene-layer:office", cx), (0., 0., 24., 32.));
    // A 2 x 2 sprite, doubled, sits bottom-centred on its tile.
    assert_eq!(rel("scene-sprite:u1", cx), (8. + 2., 24. + 4., 4., 4.));
    assert_eq!(rel("scene-sprite:u2", cx), (16. + 2., 4., 4., 4.));
    assert_eq!(
        sprite_text(&panel, "u1", cx),
        (
            Some("Ana".into()),
            Some("Focused".into()),
            wai_ext::panel::Tone::Info
        )
    );
    assert!(!shown(name("scene-label:u2"), cx));
    assert!(!shown(name("scene-badge:u2"), cx));
}

#[gpui_kit::test]
fn scene_layer_cached_across_renders(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let layer = |panel: &Entity<ExtPanel>, cx: &mut VisualTestContext| {
        panel.read_with(cx, |p, _| p.scenes["office"].layer.clone().unwrap())
    };
    let at = |x: u32| json!([{"id": "u1", "x": x, "y": 0, "pattern": "dot"}]);
    show(&panel, scene_tree(at(0)), cx);
    let first = layer(&panel, cx);
    // A sprite moved, nothing the tiles are made of: the same layer.
    show(&panel, scene_tree(at(1)), cx);
    assert!(std::sync::Arc::ptr_eq(&first, &layer(&panel, cx)));
    // A different palette: a new one.
    let mut tree = scene_tree(at(1));
    tree["palette"]["a"] = json!("#0f0");
    show(&panel, tree, cx);
    assert!(!std::sync::Arc::ptr_eq(&first, &layer(&panel, cx)));
}

fn keys(
    panel: &Entity<ExtPanel>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<(String, String, bool)>>> {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let log = sent.clone();
    cx.update(|_, cx| {
        cx.subscribe(panel, move |_, k: &super::PanelKey, _| {
            log.borrow_mut()
                .push((k.scene.clone(), k.key.clone(), k.repeat))
        })
        .detach()
    });
    sent
}

fn focused(panel: &Entity<ExtPanel>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let focus = panel.read(cx).focus.clone();
        focus.is_some_and(|f| f.is_focused(window))
    })
}

#[gpui_kit::test]
fn scene_click_takes_focus(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    show(&panel, scene_tree(json!([])), cx);
    assert!(!focused(&panel, cx));
    assert!(cx.debug_bounds("scene-hint").is_some());
    click(name("panel-scene:office"), cx);
    assert!(focused(&panel, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("scene-hint").is_none());
}

#[gpui_kit::test]
fn scene_keys_reach_extension(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let keys = keys(&panel, cx);
    show(&panel, scene_tree(json!([])), cx);
    // Before the click the scene has no keyboard: nothing is sent.
    cx.simulate_keystrokes("up w space");
    assert!(keys.borrow().is_empty(), "{:?}", keys.borrow());
    click(name("panel-scene:office"), cx);
    cx.simulate_keystrokes("up down left right w a s d space");
    let got: Vec<_> = keys.borrow().iter().map(|k| k.1.clone()).collect();
    assert_eq!(
        got,
        ["up", "down", "left", "right", "w", "a", "s", "d", "space"]
    );
    assert!(keys.borrow().iter().all(|k| k.0 == "office" && !k.2));
}

#[gpui_kit::test]
fn scene_shared_tile_draws_both(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    show(
        &panel,
        scene_tree(json!([
            {"id": "u1", "x": 1, "y": 3, "pattern": "dot", "label": "Ana"},
            {"id": "u2", "x": 1, "y": 3, "pattern": "dot", "label": "Bia"},
        ])),
        cx,
    );
    assert!(shown(name("scene-sprite:u1"), cx));
    assert!(shown(name("scene-sprite:u2"), cx));
    assert_eq!(sprite_text(&panel, "u1", cx).0.as_deref(), Some("Ana"));
    assert_eq!(sprite_text(&panel, "u2", cx).0.as_deref(), Some("Bia"));
    let (a, b) = (rel("scene-label:u1", cx), rel("scene-label:u2", cx));
    assert_ne!(a.1, b.1, "the labels stack apart: {a:?} {b:?}");
}

#[gpui_kit::test]
fn scene_cmd_keys_not_sent(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let keys = keys(&panel, cx);
    show(&panel, scene_tree(json!([])), cx);
    click(name("panel-scene:office"), cx);
    cx.simulate_keystrokes("cmd-s ctrl-a cmd-up");
    assert!(keys.borrow().is_empty(), "{:?}", keys.borrow());
    cx.simulate_keystrokes("s");
    assert_eq!(keys.borrow().len(), 1);
}

#[gpui_kit::test]
fn scene_bad_tree_unsupported(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let mut tree = scene_tree(json!([]));
    tree.as_object_mut().unwrap().remove("id");
    show(&panel, tree, cx);
    assert!(cx.debug_bounds("panel-unsupported").is_some());
    assert!(!shown(name("panel-scene:office"), cx));
}

/// An icon link in a clickable card takes its own click: the card's action is not sent.
#[gpui_kit::test]
fn icon_link_in_a_card_sends_nothing(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "card", "id": "card", "children": [
            {"type": "link", "text": "Open", "url": "https://github.com",
             "icon": "external-link"},
        ]}),
        cx,
    );
    click(name("panel-link:https://github.com"), cx);
    assert!(sent(&actions).is_empty(), "the card's action stays unsent");
}

/// Markdown links open only on the web schemes the `link` node accepts.
#[test]
fn markdown_links_open_only_web_urls() {
    assert!(panel::web_url("https://github.com/a"));
    for bad in ["file:///Applications/Foo.app", "ssh://h", "javascript:x"] {
        assert!(!panel::web_url(bad), "{bad}");
    }
}

/// Cancel sends nothing; Confirm sends the action clicked once, with the form's values at
/// Confirm; the dialog names the extension.
#[gpui_kit::test]
fn confirm_cancel_sends_nothing_confirm_sends_once(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "column", "children": [
            {"type": "input", "id": "q", "placeholder": "q"},
            {"type": "button", "id": "drop", "label": "Drop", "style": "danger",
             "confirm": {"title": "Drop it?", "text": "It cannot be undone.", "confirm_label": "Drop"}},
        ]}),
        cx,
    );
    click(name("panel-button:drop"), cx);
    frame(cx);
    assert!(cx.debug_bounds("confirm-extension").is_some());
    click("cancel", cx);
    frame(cx);
    assert!(
        cx.debug_bounds("confirm-extension").is_none(),
        "the dialog closes"
    );
    assert!(actions.borrow().is_empty());

    // Return alone destroys nothing either.
    click(name("panel-button:drop"), cx);
    frame(cx);
    cx.simulate_keystrokes("enter");
    frame(cx);
    assert!(cx.debug_bounds("confirm-extension").is_none());
    assert!(actions.borrow().is_empty());

    click(name("panel-button:drop"), cx);
    let input = panel.read_with(cx, |p, _| p.inputs.get("q").map(|(f, _)| f.clone()));
    cx.update(|window, cx| input.unwrap().set_value("typed", window, cx));
    click("confirm", cx);
    frame(cx);
    if cx.update(|window, _| window.try_find("confirm").is_some_and(|e| e.visible())) {
        click("confirm", cx);
    }
    assert_eq!(
        *actions.borrow(),
        [("drop".to_string(), json!({"q": "typed"}))]
    );
}

/// A section opens and closes on a click and stays so across renders with the same `open`;
/// a different `open` replaces it. Its state is not a form value.
#[gpui_kit::test]
fn section_state_survives_rerender(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    let tree = |open: bool| {
        json!({"type": "column", "children": [
            {"type": "section", "id": "s", "title": "More", "open": open, "children": [
                {"type": "button", "id": "inner", "label": "In"},
            ]},
            {"type": "button", "id": "after", "label": "After"},
        ]})
    };
    let inner = |cx: &mut VisualTestContext| {
        frame(cx);
        shown(name("panel-button:inner"), cx)
    };
    show(&panel, tree(true), cx);
    assert!(inner(cx));
    click(name("panel-section:s"), cx);
    assert!(!inner(cx), "a click closes it");
    show(&panel, tree(true), cx);
    assert!(!inner(cx), "the same `open` keeps it closed");
    show(&panel, tree(false), cx);
    assert!(!inner(cx));
    show(&panel, tree(true), cx);
    assert!(inner(cx), "a different `open` opens it");
    click(name("panel-button:after"), cx);
    assert_eq!(*actions.borrow(), [("after".to_string(), json!({}))]);
}

fn tabs_tree(value: Option<&str>) -> Value {
    json!({"type": "tabs", "id": "t", "value": value, "tabs": [
        {"id": "work", "title": "Work", "badge": "3", "children": [
            {"type": "button", "id": "in-work", "label": "Work button"},
        ]},
        {"id": "help", "title": "Help", "children": [
            {"type": "input", "id": "q", "placeholder": "q"},
            {"type": "button", "id": "in-help", "label": "Help button"},
        ]},
    ]})
}

/// Switching tabs is local: it shows the tab's children and sends nothing.
#[gpui_kit::test]
fn tabs_switch_locally(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(&panel, tabs_tree(None), cx);
    assert!(shown(name("panel-button:in-work"), cx));
    assert!(!shown(name("panel-button:in-help"), cx));
    click(name("panel-tab:t:help"), cx);
    frame(cx);
    assert!(shown(name("panel-button:in-help"), cx));
    assert!(!shown(name("panel-button:in-work"), cx));
    assert!(actions.borrow().is_empty());
}

#[gpui_kit::test]
fn segmented_tabs_switch_like_tabs(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    let mut tree = tabs_tree(None);
    tree["style"] = json!("segmented");
    tree["tabs"][0]["tone"] = json!("warning");
    show(&panel, tree, cx);
    assert!(shown(name("panel-tab:t:work"), cx));
    assert!(shown(name("panel-button:in-work"), cx));
    click(name("panel-tab:t:help"), cx);
    frame(cx);
    assert!(shown(name("panel-button:in-help"), cx));
    assert!(!shown(name("panel-button:in-work"), cx));
    assert!(actions.borrow().is_empty());
}

/// Tabs of either style are the segmented control: a track as wide as its tabs.
#[gpui_kit::test]
fn default_tabs_are_segmented_too(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let mut looks = Vec::new();
    for style in ["default", "segmented"] {
        let mut tree = tabs_tree(None);
        tree["style"] = json!(style);
        show(&panel, tree, cx);
        let track = cx.debug_bounds("panel-track").expect("the track");
        let tab = |id: &str, cx: &mut VisualTestContext| {
            cx.update(|window, _| window.find(name(&format!("panel-tab:t:{id}"))).bounds())
        };
        let last = tab("help", cx);
        assert_eq!(track.right() - last.right(), px(2.), "{style}");
        looks.push((track, tab("work", cx), last));
    }
    assert_eq!(looks[0], looks[1]);
}

/// Tabs that take two lines keep the corners of a one-line track, not half their height.
#[gpui_kit::test]
fn wrapped_track_keeps_its_corners(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let mut track = |width: u32| {
        let tabs = ["Overview", "Changes", "Reviews", "Checks"]
            .map(|t| json!({"id": t, "title": t, "children": []}));
        let tabs = json!({"type": "tabs", "id": "t", "tabs": tabs});
        show(
            &panel,
            json!({"type": "column", "width": width, "children": [tabs]}),
            cx,
        );
        let at = cx.debug_bounds("panel-track").expect("the track");
        (at.size.height, crate::review::tests::quad_on(at, cx).0)
    };
    let (one, corners) = track(400);
    let (two, wrapped) = track(180);
    assert!(two > one * 1.5, "it wraps: {two:?}, {one:?}");
    assert_eq!(wrapped, corners);
}

/// A row that starts with a spacer ends at the right on every line it wraps to.
#[gpui_kit::test]
fn wrapped_buttons_end_at_the_right(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let button = |id: &str| json!({"type": "button", "id": id, "label": id});
    let buttons = [button("cancel"), button("restore"), button("save")];
    show(
        &panel,
        json!({"type": "column", "width": 180, "children": [
            {"type": "row", "children": [{"type": "spacer"}, buttons[0], buttons[1], buttons[2]]},
        ]}),
        cx,
    );
    let [first, second, last] = ["cancel", "restore", "save"].map(|id| {
        let id = name(&format!("panel-button:{id}"));
        cx.update(|window, _| window.find(id).bounds())
    });
    assert_eq!(second.top(), first.top());
    assert!(last.top() >= first.bottom(), "it wraps");
    assert_eq!(last.right(), second.right());
}

/// A line wider than the log is read to its end by scrolling sideways.
#[gpui_kit::test]
fn a_long_log_line_scrolls_sideways(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let text = format!("short\n{}\nshort", "word ".repeat(200));
    show(&panel, json!({"type": "log", "text": text}), cx);
    let log = cx.debug_bounds("panel-log").expect("the log");
    // How far it is scrolled sideways, and how far it goes.
    let sideways = |cx: &mut VisualTestContext| {
        frame(cx);
        panel.read_with(cx, |p, _| {
            let (scroll, _) = p.logs.values().next().expect("the log's scroll");
            let handle = &scroll.0.borrow().base_handle;
            (handle.offset().x, handle.max_offset().x)
        })
    };
    let (at, end) = sideways(cx);
    assert_eq!(at, px(0.));
    // 1,000 characters of 11 px mono, over what the log shows.
    assert!(end > px(5000.) - log.size.width, "{end:?} in {log:?}");
    cx.simulate_event(ScrollEvent {
        position: log.center(),
        delta: ScrollDelta::Pixels(point(px(-100_000.), px(0.))),
        ..Default::default()
    });
    assert_eq!(sideways(cx).0, -end);
}

/// `end` sits beside the bar on every tab, and its fields are in the form.
#[gpui_kit::test]
fn tabs_end_stays_on_every_tab(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    let mut tree = tabs_tree(None);
    tree["style"] = json!("segmented");
    tree["end"] = json!([{"type": "switch", "id": "auto", "label": "Auto", "checked": true}]);
    show(&panel, tree, cx);
    assert!(shown(name("panel-switch:auto"), cx));
    click(name("panel-tab:t:help"), cx);
    frame(cx);
    assert!(shown(name("panel-switch:auto"), cx));
    assert!(shown(name("panel-button:in-help"), cx));
    click(name("panel-button:in-help"), cx);
    assert_eq!(actions.borrow()[0].1["auto"], true);
}

#[gpui_kit::test]
fn segmented_select_sends_the_new_value_once(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "select", "id": "scope", "segmented": true,
            "options": ["Sprint atual", "Todos os meus"]}),
        cx,
    );
    click(name("panel-segment:scope:Sprint atual"), cx);
    assert!(
        actions.borrow().is_empty(),
        "the selected segment sends nothing"
    );
    click(name("panel-segment:scope:Todos os meus"), cx);
    assert_eq!(sent(&actions), ["scope"]);
    assert_eq!(actions.borrow()[0].1["scope"], "Todos os meus");
    click(name("panel-segment:scope:Todos os meus"), cx);
    assert_eq!(sent(&actions), ["scope"]);
}

#[gpui_kit::test]
fn plain_select_sends_nothing_on_change(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(
        &panel,
        json!({"type": "select", "id": "scope", "options": ["a", "b"]}),
        cx,
    );
    panel.update(cx, |p, cx| p.set("scope".into(), json!("b"), cx));
    assert!(actions.borrow().is_empty());
    let empty = json!({"type": "select", "id": "none", "options": []});
    show(&panel, empty, cx);
    let label = cx.update(|w, _| {
        w.find(name("panel-select:none"))
            .label()
            .map(str::to_string)
    });
    assert_eq!(label.as_deref(), Some("No options"));
}

#[gpui_kit::test]
fn tab_value_reaches_the_form(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(&panel, tabs_tree(None), cx);
    click(name("panel-tab:t:help"), cx);
    frame(cx);
    click(name("panel-button:in-help"), cx);
    assert_eq!(
        *actions.borrow(),
        [("in-help".to_string(), json!({"q": "", "t": "help"}))]
    );
}

/// A hidden tab keeps what was typed in it, and its fields still go with an action.
#[gpui_kit::test]
fn typed_text_survives_a_tab_switch(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let actions = actions(&panel, cx);
    show(&panel, tabs_tree(Some("help")), cx);
    let input = panel.read_with(cx, |p, _| p.inputs.get("q").map(|(f, _)| f.clone()));
    cx.update(|window, cx| input.unwrap().set_value("typed", window, cx));
    click(name("panel-tab:t:work"), cx);
    frame(cx);
    show(&panel, tabs_tree(Some("help")), cx);
    click(name("panel-button:in-work"), cx);
    assert_eq!(
        *actions.borrow(),
        [("in-work".to_string(), json!({"q": "typed", "t": "work"}))]
    );
    click(name("panel-tab:t:help"), cx);
    frame(cx);
    let typed = panel.read_with(cx, |p, _| p.inputs.get("q").map(|(f, _)| f.clone()));
    assert_eq!(cx.update(|_, cx| typed.unwrap().value(cx)), "typed");
}

/// `value` selects a tab when it first appears or changes; otherwise the user's choice stays.
#[gpui_kit::test]
fn tabs_value_is_an_initial_value(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let (panel, cx) = panel_window(cx);
    let on_help = |cx: &mut VisualTestContext| {
        frame(cx);
        shown(name("panel-button:in-help"), cx)
    };
    show(&panel, tabs_tree(Some("help")), cx);
    assert!(on_help(cx));
    click(name("panel-tab:t:work"), cx);
    assert!(!on_help(cx));
    show(&panel, tabs_tree(Some("help")), cx);
    assert!(!on_help(cx), "the same `value` keeps the user's choice");
    show(&panel, tabs_tree(Some("work")), cx);
    assert!(!on_help(cx));
    show(&panel, tabs_tree(Some("help")), cx);
    assert!(on_help(cx), "a different `value` selects it");
}

#[gpui_kit::test]
fn fill_through_tabs(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let items: Vec<_> = (0..200)
        .map(|n| json!({"id": n.to_string(), "title": "t"}))
        .collect();
    let tree = |fill: bool| {
        json!({"type": "tabs", "id": "t", "tabs": [
            {"id": "a", "title": "A", "children": [
                {"type": "list", "fill": fill, "items": items},
            ]},
        ]})
    };
    show(&panel, tree(false), cx);
    assert!(shown(("panel-item", 11usize), cx) && !shown(("panel-item", 30usize), cx));
    show(&panel, tree(true), cx);
    assert!(
        shown(("panel-item", 30usize), cx),
        "the list fills the panel"
    );
}

/// A following log shows its last line as it grows, unless the user scrolled up.
#[gpui_kit::test]
fn log_follows_only_at_the_end(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    let log = |n: usize| {
        let lines: Vec<_> = (0..n).map(|i| format!("line {i}")).collect();
        json!({"type": "column", "children": [{"type": "log", "text": lines.join("\n")}]})
    };
    let last = |n: usize, cx: &mut VisualTestContext| {
        frame(cx);
        shown(("panel-log-line", n - 1), cx)
    };
    show(&panel, log(100), cx);
    assert!(last(100, cx), "at the end");
    show(&panel, log(150), cx);
    assert!(last(150, cx), "it follows");

    let position =
        cx.update(|window, _| window.find(("panel-log-line", 149usize)).bounds().center());
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., 30.)),
        ..Default::default()
    });
    frame(cx);
    show(&panel, log(200), cx);
    assert!(!last(200, cx), "scrolled up, it stays");
    assert!(!shown(("panel-log-line", 149usize), cx));

    let position =
        cx.update(|window, _| window.find(("panel-log-line", 110usize)).bounds().center());
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., -500.)),
        ..Default::default()
    });
    frame(cx);
    show(&panel, log(250), cx);
    assert!(last(250, cx), "back at the end, it follows again");
}

/// The docs' sample trees parse whole and render.
#[gpui_kit::test]
fn docs_samples_render(cx: &mut TestAppContext) {
    let (panel, cx) = panel_window(cx);
    for sample in [
        include_str!("../../../../docs/samples/meus-prs.json"),
        include_str!("../../../../docs/samples/restore.json"),
    ] {
        let tree: Value = serde_json::from_str(sample).unwrap();
        let mut whole = true;
        panel::parse(&tree).unwrap().walk(&mut |node| {
            whole &= !matches!(node, Node::Unsupported);
        });
        assert!(whole, "{sample}");
        show(&panel, tree, cx);
        assert!(cx.debug_bounds("panel-unsupported").is_none());
    }
}

#[cfg(unix)]
const MANIFEST: &str = "id = \"cards\"\nname = \"Cards\"\nversion = \"1.0.0\"\n\
    permissions = [\"process\", \"panels\"]\n[process]\ncommand = \"bin/run\"\n\
    [[contributes.panels]]\nid = \"main\"\ntitle = \"Cards\"\n";

/// The workspace with extension `cards` (`wai-fake-ext <flags>`) installed and started.
#[cfg(unix)]
fn start_sample<'a>(
    tmp: &Path,
    flags: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    use wai_ext::{ExtStore, Permission, Source};

    use crate::extensions_view::tests::{running_sample_with, workspace};

    cx.executor().allow_parking(); // the extension is a real process
    let config = tmp.join("config");
    let src = running_sample_with(&tmp.join("src"), MANIFEST, &tmp.join("pid"), flags);
    let mut store = ExtStore::open(&config);
    let staged = store.stage(&Source::Folder(src)).unwrap();
    store
        .commit(staged, vec![Permission::Process, Permission::Panels])
        .unwrap();
    let (workspace, cx) = workspace(&config, cx);
    workspace.update(cx, |w, cx| w.start_extensions(cx));
    (workspace, cx)
}

/// `start_sample` with `--panel`, its panel's tab open once its first tree has arrived.
#[cfg(unix)]
fn open_sample<'a>(
    tmp: &Path,
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<ExtPanel>,
    &'a mut VisualTestContext,
) {
    use crate::extensions_view::tests::click;
    use crate::workspace::tests::wait_until;

    let (workspace, cx) = start_sample(tmp, "--panel", cx);
    let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
    let panel = host.read_with(cx, |h, _| h.panels().first().map(|p| p.view.clone()));
    let panel = panel.expect("a tab for the panel");
    wait_until(cx, "the first tree", |cx| {
        panel.read_with(cx, |p, _| p.tree.is_some())
    });
    click(("tab-panel", 0usize), cx);
    (workspace, panel, cx)
}

/// Waits for the fake's echo of action `id`; returns the values it got.
#[cfg(unix)]
fn echoed(panel: &Entity<ExtPanel>, id: &str, cx: &mut VisualTestContext) -> Value {
    let prefix = format!("last action: {id} ");
    let mut values = None;
    crate::workspace::tests::wait_until(cx, &prefix, |cx| {
        let tree = panel.read_with(cx, |p, _| p.tree.clone());
        let Some(Ok(tree)) = tree else { return false };
        tree.walk(&mut |node| {
            if let Node::Text { text, .. } = node
                && let Some(json) = text.strip_prefix(&prefix)
            {
                values = serde_json::from_str(json).ok();
            }
        });
        values.is_some()
    });
    values.unwrap()
}

/// A key from a panel's scene reaches the extension as `panel/key` with the panel's id.
#[cfg(unix)]
#[gpui_kit::test]
fn scene_key_reaches_extension_as_panel_key(cx: &mut TestAppContext) {
    use crate::ext_host::tests::{bodies, log_path, logged};

    let tmp = tempfile::tempdir().unwrap();
    let log = log_path(tmp.path(), "cards");
    let flags = format!("--panel --log '{}'", log.display());
    let (workspace, cx) = start_sample(tmp.path(), &flags, cx);
    let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
    let panel = host.read_with(cx, |h, _| h.panels().first().map(|p| p.view.clone()));
    let panel = panel.expect("a tab for the panel");
    crate::workspace::tests::wait_until(cx, "the first tree", |cx| {
        panel.read_with(cx, |p, _| p.tree.is_some())
    });
    panel.update(cx, |_, cx| {
        cx.emit(super::PanelKey {
            scene: "office".into(),
            key: "up".into(),
            repeat: true,
        })
    });
    let lines = logged(&log, "panel/key", cx, |l| {
        !bodies(l, "panel/key").is_empty()
    });
    assert_eq!(
        bodies(&lines, "panel/key"),
        [json!({"panel": "main", "scene": "office", "key": "up", "repeat": true})]
    );
}

/// In the workspace, a scene in a main pane takes the keyboard when clicked and its keys
/// reach the extension: no workspace binding swallows them first.
#[cfg(unix)]
#[gpui_kit::test]
fn scene_keys_reach_extension_in_workspace(cx: &mut TestAppContext) {
    use crate::ext_host::tests::{bodies, log_path, logged};
    use crate::extensions_view::tests::click;

    let tmp = tempfile::tempdir().unwrap();
    let log = log_path(tmp.path(), "cards");
    let render = json!({"panel": "main", "tree": scene_tree(json!([]))});
    let flags = format!(
        "--log '{}' --notification 'panel/render {render}'",
        log.display()
    );
    let (workspace, cx) = start_sample(tmp.path(), &flags, cx);
    let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
    let panel = host.read_with(cx, |h, _| h.panels().first().map(|p| p.view.clone()));
    let panel = panel.expect("a tab for the panel");
    crate::workspace::tests::wait_until(cx, "the scene", |cx| {
        panel.read_with(cx, |p, _| p.tree.is_some())
    });
    click(("tab-panel", 0usize), cx);
    click(name("panel-scene:office"), cx);
    assert!(focused(&panel, cx));
    cx.simulate_keystrokes("up w space");
    let lines = logged(&log, "the keys", cx, |l| bodies(l, "panel/key").len() >= 3);
    let keys: Vec<_> = (bodies(&lines, "panel/key").iter())
        .map(|k| (k["panel"].clone(), k["scene"].clone(), k["key"].clone()))
        .collect();
    assert_eq!(
        keys,
        ["up", "w", "space"].map(|k| (json!("main"), json!("office"), json!(k)))
    );
}

/// Types `text` into the panel's `query` input.
#[cfg(unix)]
fn type_query(panel: &Entity<ExtPanel>, text: &str, cx: &mut VisualTestContext) {
    let input = panel.read_with(cx, |p, _| p.inputs.get("query").map(|(s, _)| s.clone()));
    let input = input.expect("the query input");
    cx.update(|window, cx| input.set_value(text, window, cx));
}

/// Clicking a list row sends `panel/action` with the row's id and the form's values, the
/// initial ones at first; the tab sits after the built-in ones.
#[cfg(unix)]
#[gpui_kit::test]
fn panel_list_click_sends_action(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_, panel, cx) = open_sample(tmp.path(), cx);
    let tabs = cx.update(|window, _| {
        let terminal = window.find("topbar-terminal").bounds();
        (terminal, window.find(("tab-panel", 0usize)).bounds())
    });
    assert!(tabs.0.right() <= tabs.1.left() || tabs.0.bottom() <= tabs.1.top());
    // The list's search is an input too.
    let input = cx.update(|window, _| {
        let panel = window.within("ext-panel");
        panel.find("input-state").value().map(str::to_owned)
    });
    assert_eq!(input.as_deref(), Some("is:open"), "the initial value shows");

    crate::extensions_view::tests::click(("panel-item", 1usize), cx);
    assert_eq!(
        echoed(&panel, "card-2", cx),
        json!({"query": "is:open", "scope": "Mine", "done": false})
    );
}

/// A button sends what the form holds; a re-render with the same initial values keeps it.
#[cfg(unix)]
#[gpui_kit::test]
fn panel_button_sends_form_values(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let tmp = tempfile::tempdir().unwrap();
    let (_, panel, cx) = open_sample(tmp.path(), cx);
    type_query(&panel, "login", cx);
    click(name("panel-checkbox:done"), cx);
    click(name("panel-select:scope"), cx);
    cx.update(|window, cx| window.within("items").click(1usize, cx));
    cx.run_until_parked();

    click(name("panel-button:refresh"), cx);
    let values = json!({"query": "login", "scope": "Team", "done": true});
    assert_eq!(echoed(&panel, "refresh", cx), values);
    click(("panel-item", 0usize), cx);
    assert_eq!(echoed(&panel, "card-1", cx), values);
}

/// R53: a different initial value replaces what the user did; the same one again does not.
#[cfg(unix)]
#[gpui_kit::test]
fn new_initial_values_replace_edits(cx: &mut TestAppContext) {
    use crate::extensions_view::tests::click;

    let tmp = tempfile::tempdir().unwrap();
    let (_, panel, cx) = open_sample(tmp.path(), cx);
    type_query(&panel, "login", cx);
    click(name("panel-button:reset"), cx);
    let edited = json!({"query": "login", "scope": "Mine", "done": false});
    assert_eq!(echoed(&panel, "reset", cx), edited);
    let checked = |cx: &mut VisualTestContext| {
        let id = name("panel-checkbox:done");
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).checked()
        })
    };
    assert_eq!(checked(cx), Some(true), "the new initial value shows");
    click(("panel-item", 0usize), cx);
    let reset = json!({"query": "", "scope": "Team", "done": true});
    assert_eq!(echoed(&panel, "card-1", cx), reset);

    type_query(&panel, "again", cx);
    click(name("panel-checkbox:done"), cx);
    click(name("panel-button:reset"), cx);
    echoed(&panel, "reset", cx);
    click(("panel-item", 1usize), cx);
    let kept = json!({"query": "again", "scope": "Team", "done": false});
    assert_eq!(echoed(&panel, "card-2", cx), kept);
}

/// R44: only an enabled extension granted `panels` has tabs. When the shown tab goes, the
/// sidebar shows the sessions.
#[cfg(unix)]
#[gpui_kit::test]
fn panel_tabs_need_the_grant(cx: &mut TestAppContext) {
    use wai_ext::{ExtStore, Permission};

    let tmp = tempfile::tempdir().unwrap();
    let (workspace, _, cx) = open_sample(tmp.path(), cx);
    let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
    let installed = ExtStore::open(&tmp.path().join("config")).list();
    let sync = |list: Vec<wai_ext::Installed>, cx: &mut VisualTestContext| {
        host.update(cx, |h, cx| h.sync(&list, cx));
        cx.update(|window, cx| window.render_frame(cx));
        shown(("tab-panel", 0usize), cx)
    };
    let shown_panel = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| {
            matches!(w.tool_over(cx), Some(crate::tools::Tool::Ext(_)))
        })
    };
    assert!(shown_panel(cx));

    let mut ungranted = installed.clone();
    ungranted[0].granted.retain(|p| *p != Permission::Panels);
    assert!(!sync(ungranted, cx), "a tab without the grant");
    assert!(host.read_with(cx, |h, _| h.panels().is_empty()));
    assert!(!shown_panel(cx));

    let mut disabled = installed.clone();
    disabled[0].enabled = false;
    assert!(!sync(disabled, cx), "a tab while disabled");
    assert!(sync(installed, cx));
}

/// A crashed extension's panel closes, and a later sync does not bring it back.
#[cfg(unix)]
#[gpui_kit::test]
fn crashed_extension_loses_its_tab(cx: &mut TestAppContext) {
    use wai_ext::ExtStore;

    use crate::ext_host::ExtStatus;
    use crate::workspace::tests::wait_until;

    let tmp = tempfile::tempdir().unwrap();
    let (workspace, cx) = start_sample(tmp.path(), "--crash", cx);
    let host = workspace.read_with(cx, |w, _| w.ext_host.clone());
    let panel = host.read_with(cx, |h, _| h.panels()[0].view.entity_id());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.open_tool(crate::tools::Tool::Ext(panel), window, cx)
        })
    });
    let id = wai_ext::ExtId::new("cards").unwrap();
    wait_until(cx, "Crashed", |cx| {
        host.read_with(cx, |h, _| {
            matches!(h.status(&id), Some(ExtStatus::Crashed(_)))
        })
    });
    assert!(host.read_with(cx, |h, _| h.panels().is_empty()));
    assert!(workspace.read_with(cx, |w, cx| w.tool_over(cx).is_none()));

    let list = ExtStore::open(&tmp.path().join("config")).list();
    host.update(cx, |h, cx| h.sync(&list, cx));
    assert!(host.read_with(cx, |h, _| h.panels().is_empty()));
}
