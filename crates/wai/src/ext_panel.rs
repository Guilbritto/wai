//! An extension's panel, a sidebar tab or a main-area pane: the last tree it rendered
//! (`panel/render`), drawn with gpui-component. Clicks go back to it as `panel/action` with the
//! form's values.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::link::Link;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Map, Value, json};
use wai_ext::panel::{
    ButtonStyle, Column, Confirm, Item, Node, Pick, RowTone, Swatch, Tab, TableRow, TextStyle,
    Tone, TooLarge,
};

use crate::appearance::colors::Palette;
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::campo::menu::{Menu as _, unchecked};
use crate::chat::PromptTyping;
use crate::ext_bubble::{self, Bubble, Ended};
use crate::ext_scene::{self, SceneState};
use crate::path_field::{self, PathField};

/// A list row with a subtitle: two lines.
const TWO_LINE_ROW: f32 = 42.;
/// A table row, or a list row of one line.
const ROW_HEIGHT: f32 = 30.;
const PLAIN_ROW_HEIGHT: f32 = 32.;
/// The space between loose rows.
const ROW_GAP: f32 = 4.;
/// A list, table or log without `fill` shows at most this many rows (lines) and scrolls the rest.
const LIST_ROWS: usize = 12;
/// R57: a list is never narrower, so a wide sibling in a row wraps below it instead.
const LIST_MIN_WIDTH: f32 = 160.;
const LOG_LINE: f32 = 18.;
/// A log's padding: beside its lines, over and under them.
const LOG_PAD: (f32, f32) = (10., 6.);
/// The side of a log's Copy button.
const COPY: f32 = 22.;
/// An alert's line in rems (`text_sm`'s): the icon centres on the first one.
const ALERT_LINE: f32 = 1.4;
/// A `kv` key's width.
const KV_KEY: f32 = 120.;
/// How many times a collapsed bubble's "!" hops before it rests.
const BUBBLE_HOPS: u32 = 3;
/// A drawer's width when it gives none, and how long it takes to slide in and out.
const DRAWER_WIDTH: f32 = 480.;
const DRAWER_IN: Duration = Duration::from_millis(220);
const DRAWER_OUT: Duration = Duration::from_millis(160);
/// A sheet's width when it gives none, and how long "Copied" shows.
const SHEET_WIDTH: f32 = 420.;
const COPIED: Duration = Duration::from_millis(1500);
/// A table row's disclosure: the chevron's width, and a nested row's step in.
const DISCLOSURE: f32 = 20.;
const ROW_INDENT: f32 = 16.;

/// A list item or button was clicked: `values` holds each form field's value by id.
pub struct PanelAction {
    pub action: String,
    pub values: Value,
}

/// A key pressed in a scene that has the keyboard focus (API 1.14); `key` is gpui's name for it.
pub struct PanelKey {
    pub scene: String,
    pub key: String,
    pub repeat: bool,
}

/// An input's state: one line, or a text area of `rows` lines.
#[derive(Clone)]
pub(crate) enum Field {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>, u8),
}

impl Field {
    fn new(rows: Option<u8>, window: &mut Window, cx: &mut App) -> Self {
        match rows {
            None => Self::Line(cx.new(|cx| InputState::new(window, cx))),
            Some(rows) => {
                let state = cx.new(|cx| TextareaState::new(window, cx).rows(rows.into()));
                Self::Area(state, rows)
            }
        }
    }

    fn rows(&self) -> Option<u8> {
        match self {
            Self::Line(_) => None,
            Self::Area(_, rows) => Some(*rows),
        }
    }

    pub(crate) fn value(&self, cx: &App) -> SharedString {
        match self {
            Self::Line(state) => state.read(cx).value(),
            Self::Area(state, _) => state.read(cx).value(),
        }
    }

    pub(crate) fn set_value(&self, text: &str, window: &mut Window, cx: &mut App) {
        let text = text.to_string();
        match self {
            Self::Line(s) => s.update(cx, |s, cx| s.set_value(text, window, cx)),
            Self::Area(s, _) => s.update(cx, |s, cx| s.set_value(text, window, cx)),
        }
    }

    fn set_placeholder(&self, text: SharedString, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(s) => s.update(cx, |s, cx| s.set_placeholder(text, window, cx)),
            Self::Area(s, _) => s.update(cx, |s, cx| s.set_placeholder(text, window, cx)),
        }
    }
}

/// The drawer across renders (API 1.17).
#[derive(Default)]
struct Drawer {
    /// The id of the drawer drawn by the last render, and by this one so far.
    shown: Option<String>,
    drawn: Option<String>,
    /// Counts the drawers opened: each slides in once.
    opened: usize,
    /// Closed by the user: hidden until a tree leaves it out.
    dismissed: Option<String>,
    /// Ends the slide out. Until then the tree stays, and the newest one waits in `next`.
    leaving: Option<Task<()>>,
    next: Option<Result<Node, TooLarge>>,
    /// Built by `node` where the drawer sits, drawn over the panel by `render`.
    overlay: Option<AnyElement>,
    /// Taken when a drawer opens, so Esc closes it.
    focus: Option<FocusHandle>,
}

/// A sheet's title, icon, width and Cancel label.
type SheetHead<'a> = (
    Option<&'a Arc<str>>,
    Option<&'a str>,
    Option<f32>,
    Option<&'a Arc<str>>,
);

/// The sheet across renders (API 1.19).
#[derive(Default)]
struct Sheet {
    /// The id of the sheet drawn by the last render, and by this one so far.
    shown: Option<String>,
    drawn: Option<String>,
    /// Closed by the user: hidden until a tree leaves it out.
    dismissed: Option<String>,
    /// Built by `node` where the sheet sits, drawn over the panel by `render`.
    overlay: Option<AnyElement>,
    focus: Option<FocusHandle>,
}

/// A table row as drawn: where it is in its table, and its disclosure.
struct Flat {
    path: Vec<usize>,
    /// 0 for a top row.
    level: usize,
    /// `Some(open)` for a row with children.
    open: Option<bool>,
    key: String,
}

/// The row at `path` (its top index, then its place under each parent).
fn row_at<'a>(rows: &'a [Option<TableRow>], path: &[usize]) -> Option<&'a TableRow> {
    let (first, rest) = path.split_first()?;
    let mut row = rows.get(*first)?.as_ref()?;
    for ix in rest {
        row = row.children.get(*ix)?.as_ref()?;
    }
    Some(row)
}

/// Where a node sits. `column`: every parent is a column (or the panel), so a `fill` may grow;
/// `row`: the parent is a row; `click`: inside a clickable card or table row.
#[derive(Clone, Copy)]
struct At {
    column: bool,
    row: bool,
    click: bool,
}

pub struct ExtPanel {
    /// The extension's name, shown in its confirmations.
    ext_name: SharedString,
    /// `None` until the extension renders. Parsed once per render, off the main thread.
    pub(crate) tree: Option<Result<Rc<Node>, TooLarge>>,
    /// Every spinner node's spinner, made at the first one.
    spinning: Option<Entity<Spinning>>,
    /// What was typed and the placeholder shown, per input id. Kept across renders while the id
    /// stays an input.
    pub(crate) inputs: HashMap<String, (Field, Arc<str>)>,
    /// Each select's choice, each checkbox's state, each section's openness and each tabs'
    /// selected tab, per id; kept the same way.
    values: HashMap<String, Value>,
    /// The initial value the extension last sent, per field id. Only a different one replaces
    /// what the user did.
    initials: HashMap<String, Value>,
    /// Initial input values not shown yet: setting one needs the window, so it waits for render.
    pending: HashMap<String, Arc<str>>,
    /// Each log's scroll and the line count it last showed, by node number.
    logs: HashMap<usize, (UniformListScrollHandle, usize)>,
    /// Each speech bubble's timeline, by id.
    bubbles: HashMap<String, Bubble>,
    /// Each scene's cached layer and sprite motion, by id.
    scenes: HashMap<String, SceneState>,
    /// Taken by a scene on click; made with the first scene.
    pub(crate) focus: Option<FocusHandle>,
    /// Redraws and advances the bubbles while one animates.
    ticker: Option<Task<()>>,
    /// Redraws the bubbles when the prompt box starts or stops having text.
    typing: Option<Subscription>,
    /// Drawn under the sidebar tabs: sized by its content, the menus shown on hover.
    pub(crate) foot: bool,
    drawer: Drawer,
    sheet: Sheet,
    /// The table rows the user closed, by row id (else the table's node number and the path).
    folded: HashSet<String>,
    /// What a copy button or link last copied, for its "Copied", and the timer that ends it.
    copied: Option<String>,
    copy_timer: Option<Task<()>>,
}

impl EventEmitter<PanelAction> for ExtPanel {}
impl EventEmitter<PanelKey> for ExtPanel {}

/// A spinner node as a view of its own: each frame of its turn redraws only it, not the panel
/// and its lists. One serves every node; each sits under its node's own id.
struct Spinning;

impl Render for Spinning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Spinner::new().small().color(campo::violet(cx))
    }
}

impl ExtPanel {
    pub fn new(ext_name: SharedString) -> Self {
        Self {
            ext_name,
            tree: None,
            spinning: None,
            inputs: HashMap::new(),
            values: HashMap::new(),
            initials: HashMap::new(),
            pending: HashMap::new(),
            logs: HashMap::new(),
            bubbles: HashMap::new(),
            scenes: HashMap::new(),
            focus: None,
            ticker: None,
            typing: None,
            foot: false,
            drawer: Drawer::default(),
            sheet: Sheet::default(),
            folded: HashSet::new(),
            copied: None,
            copy_timer: None,
        }
    }

    /// Whether `tree` is the one drawn with none waiting, so setting it would change nothing.
    pub(crate) fn shows(&self, tree: &Result<Node, TooLarge>) -> bool {
        self.drawer.leaving.is_none()
            && matches!((&self.tree, tree), (Some(Ok(old)), Ok(new)) if **old == *new)
    }

    pub fn set_tree(&mut self, tree: Result<Node, TooLarge>, cx: &mut Context<Self>) {
        // A drawer sliding out is drawn from the tree it is in; the newest tree waits for the end.
        if self.drawer.leaving.is_some() {
            self.drawer.next = Some(tree);
            return;
        }
        let (mut drawers, mut sheets) = (Vec::new(), Vec::new());
        if let Ok(tree) = &tree {
            tree.walk(&mut |node| match node {
                Node::Drawer { id, .. } => drawers.push(id.clone()),
                Node::Sheet { id, .. } => sheets.push(id.clone()),
                _ => {}
            });
        }
        if (self.sheet.dismissed.as_ref()).is_some_and(|id| !sheets.contains(id)) {
            self.sheet.dismissed = None;
        }
        if (self.drawer.dismissed.as_ref()).is_some_and(|id| !drawers.contains(id)) {
            self.drawer.dismissed = None;
        }
        let open = (drawers.iter()).any(|id| Some(id) != self.drawer.dismissed.as_ref());
        if self.drawer.shown.is_some() && !open {
            self.drawer.next = Some(tree);
            return self.leave(cx);
        }
        // A refused tree leaves the form as it was.
        if let Ok(tree) = &tree {
            let (mut inputs, mut fields) = (HashSet::new(), HashSet::new());
            tree.walk(&mut |node| {
                let (id, initial) = match node {
                    Node::Input { id, value, .. } | Node::Path { id, value, .. } => {
                        inputs.insert(id.as_str());
                        (id, value.as_deref().map(Value::from))
                    }
                    Node::Select { id, value, .. } => (id, value.as_deref().map(Value::from)),
                    Node::Checkbox { id, checked, .. } | Node::Switch { id, checked, .. } => {
                        (id, checked.map(Value::Bool))
                    }
                    Node::Section { id, open, .. } => (id, open.map(Value::Bool)),
                    Node::Tabs { id, value, .. } => (id, value.as_deref().map(Value::from)),
                    _ => return,
                };
                fields.insert(id.as_str());
                let Some(initial) = initial else {
                    self.initials.remove(id);
                    return;
                };
                if self.initials.get(id) == Some(&initial) {
                    return;
                }
                match (node, &initial) {
                    (Node::Input { .. } | Node::Path { .. }, Value::String(text)) => {
                        self.pending.insert(id.clone(), text.as_str().into());
                    }
                    _ => {
                        self.values.insert(id.clone(), initial.clone());
                    }
                }
                self.initials.insert(id.clone(), initial);
            });
            self.inputs.retain(|id, _| inputs.contains(id.as_str()));
            self.pending.retain(|id, _| inputs.contains(id.as_str()));
            self.values.retain(|id, _| fields.contains(id.as_str()));
            self.initials.retain(|id, _| fields.contains(id.as_str()));
        }
        if let Ok(tree) = &tree {
            let now = cx.background_executor().now();
            let mut ids = HashSet::new();
            tree.walk(&mut |node| {
                if let Node::Bubble {
                    id, text, sticky, ..
                } = node
                {
                    ids.insert(id.as_str());
                    if self.bubbles.get(id).is_none_or(|b| b.text() != text) {
                        self.bubbles
                            .insert(id.clone(), Bubble::new(text.clone(), *sticky, now));
                    }
                }
            });
            self.bubbles.retain(|id, _| ids.contains(id.as_str()));
            let mut scenes = HashSet::new();
            tree.walk(&mut |node| {
                if let Node::Scene(scene) = node {
                    scenes.insert(scene.id.as_str());
                    self.scenes
                        .entry(scene.id.clone())
                        .or_default()
                        .update(scene, now);
                }
            });
            self.scenes.retain(|id, _| scenes.contains(id.as_str()));
        }
        if !self.bubbles.is_empty() && self.typing.is_none() {
            self.typing = Some(cx.observe_global::<PromptTyping>(|this, cx| {
                this.ensure_ticker(cx);
                cx.notify()
            }));
        }
        self.tree = Some(tree.map(Rc::new));
        self.ensure_ticker(cx);
        cx.notify();
    }

    /// Slides the drawer out; then the tree that waits, if any, replaces the one it is drawn from.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.drawer.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DRAWER_OUT).await;
            this.update(cx, |this, cx| {
                this.drawer.leaving = None;
                this.drawer.shown = None;
                match this.drawer.next.take() {
                    Some(tree) => this.set_tree(tree, cx),
                    None => cx.notify(),
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// The user closed the drawer: it slides out at once, and its id goes to the extension.
    fn close_drawer(&mut self, id: String, cx: &mut Context<Self>) {
        if self.drawer.leaving.is_some() {
            return;
        }
        self.drawer.dismissed = Some(id.clone());
        self.act(id, cx);
        self.leave(cx);
    }

    /// A drawer over the panel's right edge, sliding in when it opens and out when it goes;
    /// sliding out, it takes no clicks.
    #[allow(clippy::too_many_arguments)]
    fn drawer(
        &mut self,
        id: &str,
        title: Option<&Arc<str>>,
        icon: Option<&str>,
        width: Option<f32>,
        (end, children): (&[Node], &[Node]),
        n: &mut usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let leaving = self.drawer.leaving.is_some();
        let focus = (self.drawer.focus)
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        if !leaving && self.drawer.shown.is_none() {
            self.drawer.opened += 1;
            focus.focus(window, cx);
        }
        self.drawer.drawn = Some(id.to_string());
        let end_at = At {
            column: false,
            row: true,
            click: false,
        };
        let end: Vec<_> = (end.iter())
            .map(|child| self.node(child, end_at, n, window, cx).0)
            .collect();
        let body_at = At {
            column: true,
            row: false,
            click: false,
        };
        let (body, fills) = self.flex(children, None, None, None, body_at, n, window, cx);
        let theme = cx.theme();
        let (muted, line) = (theme.muted_foreground, campo::line(cx));
        let close_id = id.to_string();
        let close = campo::icon(
            Button::new(name("panel-drawer-close", id))
                .small()
                .icon(Lucide::X),
        )
        .tooltip("Close")
        .accessibility_label("Close")
        .on_click(cx.listener(move |this, _, _, cx| this.close_drawer(close_id.clone(), cx)));
        let head = h_flex()
            .h(px(40.))
            .flex_none()
            .gap_2()
            .pl_3()
            .pr_1p5()
            .border_b_1()
            .border_color(line)
            .text_sm()
            .children(
                (icon.and_then(lucide)).map(|i| Icon::new(i).with_size(px(14.)).text_color(muted)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .children(title.map(SharedString::from)),
            )
            .children(end)
            .child(close);
        let esc_id = id.to_string();
        let sheet = v_flex()
            .id(name("panel-drawer", id))
            .size_full()
            .rounded(px(12.))
            .border_1()
            .border_color(line)
            .bg(theme.popover)
            .shadow_lg()
            .overflow_hidden()
            .occlude()
            .track_focus(&focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_drawer(esc_id.clone(), cx);
                    cx.stop_propagation();
                }
            }))
            .child(head)
            .child(
                v_flex()
                    .id(name("panel-drawer-body", id))
                    .flex_1()
                    .min_h_0()
                    .p_3()
                    .when(!fills, |el| el.overflow_y_scroll())
                    .child(body),
            )
            .when(leaving, |el| el.child(div().absolute().inset_0().occlude()))
            .test_support();
        let width = width.unwrap_or(DRAWER_WIDTH);
        // From past the panel's edge, padding included.
        let travel = width + 8.;
        let slot = (div()
            .relative()
            .h_full()
            .w(px(width))
            .max_w_full()
            .flex_none())
        .child(sheet);
        let slot = match leaving {
            false => slot
                .with_animation(
                    ("panel-drawer-in", self.drawer.opened),
                    Animation::new(DRAWER_IN).with_easing(ease_out_quint()),
                    move |el, d| el.left(px(travel * (1. - d))).opacity(0.4 + 0.6 * d),
                )
                .into_any_element(),
            true => slot
                .with_animation(
                    ("panel-drawer-out", self.drawer.opened),
                    Animation::new(DRAWER_OUT).with_easing(quadratic),
                    move |el, d| el.left(px(travel * d)).opacity(1. - 0.6 * d),
                )
                .into_any_element(),
        };
        // Takes no clicks itself: the panel under it stays usable beside the drawer.
        div()
            .absolute()
            .inset_0()
            .p_2()
            .flex()
            .justify_end()
            .overflow_hidden()
            .child(slot)
            .into_any_element()
    }

    /// Puts `text` on the clipboard, with no round trip, and shows "Copied" on the control `key`
    /// for a moment.
    fn copy(&mut self, key: String, text: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        self.copied = Some(key);
        self.copy_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn is_copied(&self, key: &str) -> bool {
        self.copied.as_deref() == Some(key)
    }

    /// The user closed the sheet (Cancel or Esc): it goes at once, and its id goes to the
    /// extension.
    fn close_sheet(&mut self, id: String, cx: &mut Context<Self>) {
        self.sheet.dismissed = Some(id.clone());
        self.act(id, cx);
        cx.notify();
    }

    /// A modal sheet over the panel (API 1.19): a scrim, then the sheet in the look of
    /// `campo::sheet`: the heading, the body, and a footer with Cancel and the extension's actions.
    #[allow(clippy::too_many_arguments)]
    fn sheet(
        &mut self,
        id: &str,
        head: SheetHead,
        (children, actions): (&[Node], &[Node]),
        n: &mut usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, icon, width, cancel) = head;
        let focus = (self.sheet.focus)
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        if self.sheet.shown.as_deref() != Some(id) {
            focus.focus(window, cx);
        }
        self.sheet.drawn = Some(id.to_string());
        let body_at = At {
            column: true,
            row: false,
            click: false,
        };
        let (body, fills) = self.flex(children, None, None, None, body_at, n, window, cx);
        let action_at = At {
            column: false,
            row: true,
            click: false,
        };
        let actions: Vec<_> = (actions.iter())
            .map(|child| self.node(child, action_at, n, window, cx).0)
            .collect();
        let (cancel_id, esc_id) = (id.to_string(), id.to_string());
        let cancel = grey(
            Button::new(name("panel-sheet-cancel", id))
                .label(cancel.map_or("Cancel".into(), SharedString::from)),
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.close_sheet(cancel_id.clone(), cx)));
        let p = Palette::global(cx);
        let head = campo::sheet_head(
            icon.and_then(lucide).unwrap_or(Lucide::Info),
            title.map(SharedString::from).unwrap_or_default(),
            cx,
        );
        let card = v_flex()
            .id(name("panel-sheet", id))
            .w(px(width.unwrap_or(SHEET_WIDTH)))
            .max_w_full()
            .max_h_full()
            .p(px(20.))
            .gap_3()
            .rounded(px(16.))
            .border_1()
            .border_color(p.borda_forte)
            .bg(cx.theme().popover)
            .shadow_lg()
            .occlude()
            .track_focus(&focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_sheet(esc_id.clone(), cx);
                    cx.stop_propagation();
                }
            }))
            .child(head)
            .child(
                v_flex()
                    .id(name("panel-sheet-body", id))
                    .flex_1()
                    .min_h_0()
                    .when(!fills, |el| el.overflow_y_scroll())
                    .child(body),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .flex_wrap()
                    .child(cancel)
                    .children(actions),
            )
            .test_support();
        // The scrim takes every click, so the panel under the sheet is out of reach.
        div()
            .absolute()
            .inset_0()
            .p_2()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().overlay)
            .occlude()
            .child(card)
            .into_any_element()
    }

    fn typing(cx: &App) -> bool {
        cx.try_global::<PromptTyping>().is_some_and(|t| t.0)
    }

    /// Starts the loop that advances the bubbles, when one animates and none runs. It stops
    /// itself once nothing animates.
    fn ensure_ticker(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if self.ticker.is_some() || !self.animating(now) {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(ext_bubble::TICK).await;
                let more = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let typing = Self::typing(cx);
                    let mut ended = Vec::new();
                    for (id, b) in &mut this.bubbles {
                        if let Some(how) = b.advance(now, b.hovered || typing) {
                            ended.push((id.clone(), how));
                        }
                    }
                    for (action, how) in ended {
                        let how = match how {
                            Ended::Click => "click",
                            Ended::Timeout => "timeout",
                        };
                        cx.emit(PanelAction {
                            action,
                            values: json!({"bubble": how}),
                        });
                    }
                    let more = this.animating(now);
                    if !more {
                        this.ticker = None;
                    }
                    cx.notify();
                    more
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    fn animating(&self, now: std::time::Instant) -> bool {
        self.bubbles.values().any(|b| b.animating(now))
            || self.scenes.values().any(|s| s.animating(now))
    }

    /// A grid of cells at `scale` px each: one quad per horizontal run of equal cells. With an
    /// `id` a click sends it.
    #[allow(clippy::too_many_arguments)]
    fn pixels(
        &self,
        id: Option<&str>,
        rows: Arc<[Box<[u8]>]>,
        width: usize,
        scale: u8,
        palette: &[Option<Swatch>],
        k: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors: Vec<Option<Hsla>> = (palette.iter())
            .map(|s| s.map(|s| campo::swatch(s, cx)))
            .collect();
        let (w, h) = (
            px((width * scale as usize) as f32),
            px((rows.len() * scale as usize) as f32),
        );
        let full = cx.theme().foreground;
        let cell = px(scale as f32);
        let grid = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for (y, row) in rows.iter().enumerate() {
                    let mut x = 0;
                    while x < row.len() {
                        let v = row[x];
                        let run = row[x..].iter().take_while(|&&c| c == v).count();
                        let color = match v {
                            0 => None,
                            1 => Some(full.opacity(0.4)),
                            2 => Some(full),
                            n => colors.get(usize::from(n) - 3).copied().flatten(),
                        };
                        if let Some(color) = color {
                            let at = bounds.origin + point(cell * x as f32, cell * y as f32);
                            window.paint_quad(fill(
                                Bounds::new(at, gpui_kit::size(cell * run as f32, cell)),
                                color,
                            ));
                        }
                        x += run;
                    }
                }
            },
        )
        .w(w)
        .h(h);
        let el = div()
            .w(w)
            .h(h)
            .max_w_full()
            .flex_none()
            .overflow_hidden()
            .child(grid);
        match id {
            Some(id) => {
                let action = id.to_string();
                el.id(name("panel-pixels", id))
                    .test_support()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.act(action.clone(), cx)))
                    .into_any_element()
            }
            None => el.id(("panel-pixels", k)).test_support().into_any_element(),
        }
    }

    fn bubble(
        &self,
        id: &str,
        tone: Tone,
        sticky: bool,
        url: Option<Arc<str>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(bubble) = self.bubbles.get(id).filter(|b| !b.ended()) else {
            return div().into_any_element();
        };
        let look = bubble.look(cx.background_executor().now());
        let hovered = bubble.hovered;
        let typing = Self::typing(cx);
        let p = Palette::global(cx);
        let (fill, _, border) = campo::tint(tone, cx);
        // Neutral: the card's ground; a tone tints it.
        let (popover, text_color) = (
            match tone {
                Tone::Neutral => p.noite_2,
                _ => p.noite_2.blend(fill),
            },
            p.tinta,
        );
        let accent = tone_color(tone, cx);
        let collapsed = look.collapsed && !hovered;
        // Never 0 before the leave: an element at opacity 0 counts as hidden.
        let opacity = look.pop.clamp(0.01, 1.) * (1. - look.leave) * if typing { 0.25 } else { 1. };
        let shown: String = bubble.text().chars().take(look.chars).collect();
        let body = match collapsed {
            // A few hops, then still: a repeating one redrew the panel every frame while collapsed.
            true => {
                let hop = bounce(ease_in_out);
                div()
                    .relative()
                    .child("!")
                    .with_animation(
                        "panel-bubble-bounce",
                        Animation::new(Duration::from_millis(900) * BUBBLE_HOPS),
                        move |el, d| el.top(px(-3. * hop((d * BUBBLE_HOPS as f32).fract()))),
                    )
                    .into_any_element()
            }
            false => div().child(shown).into_any_element(),
        };
        let (hover_id, click_id) = (id.to_string(), id.to_string());
        let selector = format!("panel-bubble:{id}");
        v_flex()
            .id(name("panel-bubble", id))
            .debug_selector(move || selector)
            .test_support()
            .self_start()
            .max_w_full()
            .relative()
            .top(px(6. * (1. - look.pop) - 4. * look.leave))
            .opacity(opacity)
            .child(
                div()
                    .relative()
                    .overflow_hidden()
                    .px_2()
                    .py_1()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(border)
                    .bg(popover)
                    .text_color(text_color)
                    .text_sm()
                    .child(body)
                    .when(!sticky, |el| {
                        el.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .h(px(2.))
                                .w(relative(look.left))
                                .bg(accent),
                        )
                    }),
            )
            .child(
                // The tail: the body's fill, outlined on its two slanted sides, over the body's
                // bottom edge.
                div().w(px(12.)).h(px(7.)).ml(px(18.)).mt(px(-1.)).child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let tip = point(bounds.center().x, bounds.bottom());
                            let right = point(bounds.right(), bounds.origin.y);
                            let mut tail = PathBuilder::fill();
                            tail.move_to(bounds.origin);
                            tail.line_to(right);
                            tail.line_to(tip);
                            tail.close();
                            if let Ok(path) = tail.build() {
                                window.paint_path(path, popover);
                            }
                            let mut edge = PathBuilder::stroke(px(1.));
                            edge.move_to(bounds.origin);
                            edge.line_to(tip);
                            edge.line_to(right);
                            if let Ok(path) = edge.build() {
                                window.paint_path(path, border);
                            }
                        },
                    )
                    .size_full(),
                ),
            )
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if let Some(b) = this.bubbles.get_mut(&hover_id) {
                    b.hovered = *hovered;
                }
                this.ensure_ticker(cx);
                cx.notify();
            }))
            .when_some(url.clone(), |el, url| {
                el.cursor_pointer().tooltip(campo::tip(&url))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                let now = cx.background_executor().now();
                // Only the click that closes it opens the url, not one on a leaving bubble.
                if let Some(b) = this.bubbles.get_mut(&click_id)
                    && b.click(now)
                    && let Some(url) = &url
                {
                    cx.open_url(url);
                }
                this.ensure_ticker(cx);
                cx.notify();
            }))
            .into_any_element()
    }

    /// Whether the shown tree has an input `id` that sends on Enter.
    fn submits(&self, id: &str) -> bool {
        let mut submits = false;
        if let Some(Ok(tree)) = &self.tree {
            tree.walk(&mut |node| {
                if let Node::Input { id: i, submit, .. } = node {
                    submits |= *submit && **i == *id;
                }
            });
        }
        submits
    }

    fn act(&mut self, action: String, cx: &mut Context<Self>) {
        let values = self.form(cx);
        cx.emit(PanelAction { action, values });
    }

    /// A button or menu item: sends `action`, after asking when it has a `confirm`. The action is
    /// the one clicked; the values are the form's at Confirm. Nothing goes if the panel is gone.
    fn press(
        &mut self,
        action: String,
        confirm: Option<&Confirm>,
        danger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(confirm) = confirm else {
            return self.act(action, cx);
        };
        let this = cx.weak_entity();
        let ext = self.ext_name.clone();
        let title = SharedString::from(&confirm.title);
        let text = confirm.text.as_ref().map(SharedString::from);
        let label = (confirm.label.as_ref()).map_or("Confirm".into(), SharedString::from);
        // A dialog fading out still takes clicks.
        let sent = Rc::new(Cell::new(false));
        // One button takes the focus once, when the dialog opens: Cancel over a danger, as in wai's
        // own questions, so Return never destroys anything by itself.
        let (focus, focused) = (cx.focus_handle(), Cell::new(false));
        window.open_dialog(cx, move |dialog, window, cx| {
            if !focused.replace(true) {
                focus.focus(window, cx);
            }
            let (this, action, sent) = (this.clone(), action.clone(), sent.clone());
            // The extension's name, so its question cannot pass for wai's own.
            let heading = v_flex()
                .items_center()
                .child(
                    div()
                        .debug_selector(|| "confirm-extension".into())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(ext.clone()),
                )
                .child(title.clone());
            let confirm = Button::new("confirm")
                .label(label.clone())
                .when(!danger, |b| b.track_focus(&focus))
                .map(|b| match danger {
                    true => campo::danger(b, cx),
                    false => campo::primary(b, cx),
                })
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    if !sent.replace(true) {
                        this.update(cx, |this, cx| this.act(action.clone(), cx))
                            .ok();
                    }
                });
            let cancel = campo::button(Button::new("cancel").label("Cancel"), cx)
                .when(danger, |b| b.track_focus(&focus))
                .on_click(|_, window, cx| window.close_dialog(cx));
            let body = text.clone().unwrap_or_default();
            campo::alert(dialog, Lucide::MessageCircleQuestionMark, heading, body, cx)
                .footer(campo::alert_actions([confirm, cancel], cx))
        });
    }

    fn set(&mut self, id: String, value: Value, cx: &mut Context<Self>) {
        self.values.insert(id, value);
        cx.notify();
    }

    /// Every form field of the tree shown, by id.
    fn form(&self, cx: &App) -> Value {
        let mut form = Map::new();
        if let Some(Ok(tree)) = &self.tree {
            tree.walk(&mut |node| {
                let (id, value) = match node {
                    Node::Input { id, .. } => {
                        let typed = || (self.inputs.get(id)).map(|(s, _)| s.value(cx).to_string());
                        let text = self.pending.get(id).map(|t| t.to_string()).or_else(typed);
                        (id, Value::from(text.unwrap_or_default()))
                    }
                    Node::Path { id, .. } => {
                        let home = dirs::home_dir();
                        let pending = self.pending.get(id);
                        let pending =
                            pending.map(|t| path_field::expand(t.trim(), home.as_deref()));
                        let picked = || match self.inputs.get(id) {
                            Some((Field::Line(state), _)) => Some(path_field::value(state, cx)),
                            _ => None,
                        };
                        (id, Value::from(pending.or_else(picked).unwrap_or_default()))
                    }
                    Node::Select { id, options, .. } => {
                        let chosen = self.chosen(id, options);
                        (id, chosen.map_or(Value::Null, |o| Value::from(&**o)))
                    }
                    Node::Checkbox { id, .. } | Node::Switch { id, .. } => {
                        (id, Value::Bool(self.checked(id)))
                    }
                    Node::Tabs { id, tabs, .. } => (id, Value::from(&*self.selected(id, tabs).id)),
                    _ => return,
                };
                form.insert(id.clone(), value);
            });
        }
        Value::Object(form)
    }

    /// The option chosen, while it is still offered; else the first, as in HTML.
    fn chosen<'a>(&self, id: &str, options: &'a [Arc<str>]) -> Option<&'a Arc<str>> {
        let chosen = self.values.get(id).and_then(Value::as_str);
        let offered = chosen.and_then(|c| options.iter().find(|o| ***o == *c));
        offered.or(options.first())
    }

    fn checked(&self, id: &str) -> bool {
        self.values.get(id) == Some(&Value::Bool(true))
    }

    /// The tab chosen, while it is still offered; else the first.
    fn selected<'a>(&self, id: &str, tabs: &'a [Tab]) -> &'a Tab {
        let chosen = self.values.get(id).and_then(Value::as_str);
        let offered = chosen.and_then(|c| tabs.iter().find(|t| t.id == c));
        offered.unwrap_or(&tabs[0])
    }

    /// A section is open unless closed.
    fn open(&self, id: &str) -> bool {
        self.values.get(id) != Some(&Value::Bool(false))
    }

    /// A column (`split` is `None`) or a row. A split row (`Some(true)`: `fill`, below columns
    /// only) takes the height left and does not wrap; each child scrolls on its own.
    #[allow(clippy::too_many_arguments)]
    fn flex(
        &mut self,
        children: &[Node],
        width: Option<f32>,
        frame: Option<(usize, Option<Div>)>,
        split: Option<bool>,
        at: At,
        n: &mut usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let column = split.is_none();
        let split = split == Some(true);
        // R56: below a row nothing fills, not even in a column: a row never grows.
        let inner = At {
            column: at.column && column,
            row: !column,
            click: at.click,
        };
        let mut fills = split;
        let mut elements = Vec::with_capacity(children.len());
        for (ix, child) in children.iter().enumerate() {
            let (element, grows) = self.node(child, inner, n, window, cx);
            fills |= grows;
            if !split {
                elements.push(element);
                continue;
            }
            // Its scroll survives re-renders: the id does not count the nodes above.
            // ponytail: two split rows in one tab share these ids, so their scrolls.
            let width = match child {
                Node::Column {
                    collapsed: true, ..
                } => Some(28.),
                Node::Column { width, .. } => *width,
                _ => None,
            };
            let cell = match width {
                Some(width) => div().w(px(width)).flex_none(),
                None => div().flex_1().min_w_0(),
            };
            let cell = cell.id(("panel-fill", ix)).h_full().overflow_y_scroll();
            elements.push(cell.child(element).test_support().into_any_element());
        }
        let element = match (column, split) {
            // In a row, a column takes the width left: a list has none of its own.
            (true, _) => (v_flex().gap_2())
                .when(frame.is_some(), |el| {
                    el.p_3()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(Palette::global(cx).borda)
                        .bg(Palette::global(cx).noite_2)
                        .when(at.row, |el| el.min_h_full())
                })
                .when(fills, |el| el.flex_1().min_h_0())
                .when(at.row, |el| el.flex_1().min_w_0())
                .when_some(width, |el, w| el.w(px(w)).flex_none()),
            (false, true) => h_flex().gap_2().flex_1().min_h_0().items_stretch(),
            // A leading spacer pushes the first line only; the lines that wrap end there too.
            (false, false) => (h_flex().gap_2().flex_wrap())
                .when(matches!(children, [Node::Spacer, ..]), |el| {
                    el.justify_end()
                }),
        };
        if let Some((k, head)) = frame {
            let el = element
                .id(("panel-frame", k))
                .children(head)
                .children(elements);
            return (el.test_support().into_any_element(), fills);
        }
        (element.children(elements).into_any_element(), fills)
    }

    /// The node and whether it grows to fill the panel's height: a `fill` list, table or log
    /// whose parents are all columns, and those columns. `n` numbers the nodes for the element
    /// ids of those without an id of their own. Recursion is bounded: a tree is at most
    /// `MAX_DEPTH` deep.
    fn node(
        &mut self,
        node: &Node,
        at: At,
        n: &mut usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let theme = cx.theme();
        let (muted, ring) = (theme.muted_foreground, theme.ring);
        let violet = campo::violet(cx);
        *n += 1;
        let k = *n;
        let element = match node {
            Node::Column {
                children,
                collapsed: true,
                title,
                badge,
                ..
            } => {
                *n += children.iter().map(size).sum::<usize>();
                let mut strip = v_flex()
                    .id(("panel-strip", k))
                    .w(px(28.))
                    .flex_none()
                    .self_stretch()
                    .items_center()
                    .py_2()
                    .gap_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(Palette::global(cx).borda)
                    .bg(Palette::global(cx).noite_2)
                    .children(
                        badge
                            .as_ref()
                            .map(|b| campo::badge(b.to_string(), Tone::Neutral, cx)),
                    );
                // Capitals: small letters one over the other run into each other.
                for c in title.as_deref().unwrap_or("").to_uppercase().chars() {
                    strip = strip.child(if c == ' ' {
                        div().h(px(6.))
                    } else {
                        div()
                            .text_size(fonts::ui(cx, 11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(muted)
                            .line_height(px(11.))
                            .child(c.to_string())
                    });
                }
                // Read as a word, not letter by letter.
                (strip.aria_label(title.clone().unwrap_or_default()))
                    .test_support()
                    .into_any_element()
            }
            Node::Column {
                children,
                width,
                framed,
                title,
                badge,
                tone,
                ..
            } => {
                if !*framed {
                    return self.flex(children, *width, None, None, at, n, window, cx);
                }
                let accent = match tone {
                    Tone::Neutral => violet,
                    tone => tone_color(*tone, cx),
                };
                let head = title.as_ref().map(|t| {
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().w(px(3.)).h(px(12.)).rounded_full().bg(accent))
                        .child(campo::label(t.to_string(), cx))
                        .child(div().flex_1())
                        .children(badge.as_ref().map(|b| {
                            campo::badge(b.to_string(), Tone::Neutral, cx)
                                .id(("panel-frame-badge", k))
                                .test_support()
                        }))
                });
                return self.flex(children, *width, Some((k, head)), None, at, n, window, cx);
            }
            Node::Row { children, fill } => {
                return self.flex(
                    children,
                    None,
                    None,
                    Some(*fill && at.column),
                    at,
                    n,
                    window,
                    cx,
                );
            }
            Node::List {
                items,
                subtitles,
                fill,
                plain,
            } => {
                let fill = *fill && at.column;
                return (self.list(k, items, *subtitles, *plain, fill, cx), fill);
            }
            Node::Table {
                columns,
                rows,
                fill,
            } => {
                let fill = *fill && at.column;
                return (self.table(k, columns, rows, fill, cx), fill);
            }
            Node::Log { text, follow, fill } => {
                let fill = *fill && at.column;
                return (self.log(k, text, *follow, fill, cx), fill);
            }
            Node::Text { .. }
            | Node::Badge { .. }
            | Node::Progress { .. }
            | Node::Icon { .. }
            | Node::Divider
            | Node::Spacer
            | Node::Kv(_) => leaf(node, k, cx),
            Node::Bubble {
                id,
                tone,
                sticky,
                url,
                ..
            } => {
                // In a foot it stays in the flow: the foot grows while a bubble shows, so it never
                // covers the controls above it, and nothing sits over its hitbox.
                self.bubble(id, *tone, *sticky, url.clone(), cx)
            }
            Node::Markdown(text) => TextView::markdown(("panel-md", k), SharedString::from(text))
                .text_sm()
                .on_link_click(|url, _, _, cx| {
                    if wai_ext::panel::web_url(url) {
                        cx.open_url(url);
                    }
                })
                .into_any_element(),
            Node::Button {
                id,
                label,
                style,
                icon,
                icon_only,
                disabled,
                confirm,
                copy,
            } => {
                let (action, confirm) = (id.clone(), confirm.clone());
                let danger = *style == ButtonStyle::Danger;
                let copied = copy.is_some() && self.is_copied(id);
                let icon = match copied {
                    true => Some(Lucide::Check),
                    false => icon.as_deref().and_then(lucide),
                };
                // An icon that is not bundled leaves the label to show.
                let only = *icon_only && icon.is_some();
                let label = match copied {
                    true => SharedString::from("Copied"),
                    false => SharedString::from(label),
                };
                let copy = copy.clone();
                let button = Button::new(name("panel-button", id))
                    .small()
                    .when(!only, |b| b.label(label.clone()))
                    .when(only, |b| {
                        b.tooltip(label.clone()).accessibility_label(label)
                    })
                    .map(|b| match style {
                        ButtonStyle::Primary => campo::primary(b, cx),
                        ButtonStyle::Danger => campo::danger(b, cx).border_0(),
                        ButtonStyle::Default if only => campo::icon(b),
                        ButtonStyle::Default => grey(b, cx),
                    })
                    .when_some(icon, |b, icon| b.icon(icon))
                    .disabled(*disabled)
                    .on_click(cx.listener(move |this, _, window, cx| match &copy {
                        Some(text) => this.copy(action.clone(), text, cx),
                        None => this.press(action.clone(), confirm.as_ref(), danger, window, cx),
                    }));
                own(button, at)
            }
            Node::Input {
                id,
                placeholder,
                rows,
                icon,
                submit,
                clear,
                ..
            } => {
                let (field, shown) = match self.inputs.get(id) {
                    Some((field, shown)) if field.rows() == *rows => (field.clone(), shown.clone()),
                    // New, or it changed between one line and a text area: what was typed stays.
                    old => {
                        let typed = old.map(|(field, _)| field.value(cx));
                        let field = Field::new(*rows, window, cx);
                        if let Field::Line(state) = &field {
                            let (id, clear) = (id.clone(), *clear);
                            // Typing shows or hides the ×; Enter sends when the node submits.
                            cx.subscribe_in(
                                state,
                                window,
                                move |this, _, event, _, cx| match event {
                                    InputEvent::Change if clear => cx.notify(),
                                    InputEvent::PressEnter { .. } if this.submits(&id) => {
                                        this.act(id.clone(), cx)
                                    }
                                    _ => {}
                                },
                            )
                            .detach();
                        }
                        if let Some(typed) = typed.filter(|t| !t.is_empty()) {
                            field.set_value(&typed, window, cx);
                        }
                        (field, "".into())
                    }
                };
                if *shown != **placeholder {
                    field.set_placeholder(SharedString::from(placeholder), window, cx);
                }
                if let Some(text) = self.pending.remove(id) {
                    field.set_value(&text, window, cx);
                }
                self.inputs
                    .insert(id.clone(), (field.clone(), placeholder.clone()));
                let element = match &field {
                    Field::Line(state) => {
                        let muted = cx.theme().muted_foreground;
                        let typed = !state.read(cx).value().is_empty();
                        let this = cx.weak_entity();
                        let id = id.clone();
                        let (submit, clear_state) = (*submit, state.clone());
                        let input = Input::new(state)
                            .small()
                            .when_some(icon.as_deref().and_then(lucide), |i, icon| {
                                i.prefix(Icon::new(icon).with_size(px(14.)).text_color(muted))
                            })
                            .when(*clear && typed, |i| {
                                i.suffix(
                                    campo::icon(
                                        Button::new(name("panel-input-clear", &id))
                                            .small()
                                            .icon(Lucide::X),
                                    )
                                    .accessibility_label("Clear")
                                    .on_click(
                                        move |_, window, cx| {
                                            clear_state
                                                .update(cx, |s, cx| s.set_value("", window, cx));
                                            if submit {
                                                this.update(cx, |this, cx| {
                                                    this.act(id.clone(), cx)
                                                })
                                                .ok();
                                            }
                                        },
                                    ),
                                )
                            });
                        campo::field(input, false, cx).into_any_element()
                    }
                    // The one-line fields' edge and 8 px beside the text.
                    Field::Area(state, _) => Textarea::new(state)
                        .small()
                        .py(px(4.))
                        .rounded(px(campo::RADIUS))
                        .border_color(campo::line(cx))
                        .bg(campo::recessed(cx))
                        .into_any_element(),
                };
                own(element, at)
            }
            Node::Path {
                id,
                pick,
                placeholder,
                editable,
                ..
            } => {
                let placeholder = placeholder.clone().unwrap_or_else(|| match pick {
                    Pick::File => "Choose a file…".into(),
                    Pick::Folder => "Choose a folder…".into(),
                });
                let (state, shown) = match self.inputs.get(id) {
                    Some((Field::Line(state), shown)) => (state.clone(), shown.clone()),
                    _ => (cx.new(|cx| InputState::new(window, cx)), "".into()),
                };
                if shown != placeholder {
                    let text = SharedString::from(&placeholder);
                    state.update(cx, |s, cx| s.set_placeholder(text, window, cx));
                }
                if let Some(text) = self.pending.remove(id) {
                    path_field::set(&state, &text, window, cx);
                }
                (self.inputs).insert(
                    id.clone(),
                    (Field::Line(state.clone()), placeholder.clone()),
                );
                let this = cx.weak_entity();
                let field = PathField::new(name("panel-path", id), &state, *pick)
                    .editable(*editable)
                    .placeholder(SharedString::from(&placeholder))
                    .on_change(move |_, cx| {
                        this.update(cx, |_, cx| cx.notify()).ok();
                    });
                own(field, at)
            }
            Node::Select {
                id,
                options,
                swatches,
                segmented: true,
                ..
            } => {
                let chosen = self.chosen(id, options).cloned();
                let hover = campo::glass_hover(cx);
                let dots = dots(swatches, cx);
                let bar = segment_bar(h_flex().flex_wrap(), cx).children(
                    options.iter().enumerate().map(|(ix, option)| {
                        let dot = dots.get(ix).copied().flatten();
                        let on = chosen.as_ref() == Some(option);
                        let (field, option) = (id.clone(), option.clone());
                        let element = h_flex()
                            .id(name("panel-segment", &format!("{id}:{option}")))
                            .cursor_pointer();
                        campo::side(element, on, cx)
                            .px_3()
                            .when(!on, |el| el.hover(move |el| el.bg(hover)))
                            .role(Role::Button)
                            .aria_label(SharedString::from(&option))
                            .aria_selected(on)
                            .focus_visible(move |el| el.bg(hover).border_color(ring))
                            .tab_index(0)
                            .gap_1p5()
                            .children(dot.map(swatch_dot))
                            .child(SharedString::from(&option))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !on {
                                    this.set(field.clone(), Value::from(&*option), cx);
                                    this.act(field.clone(), cx);
                                }
                            }))
                            .test_support()
                    }),
                );
                own(h_flex().child(bar), at)
            }
            Node::Select {
                id,
                options,
                swatches,
                ..
            } => {
                let chosen = self.chosen(id, options).cloned();
                let label = chosen
                    .as_ref()
                    .map_or("No options".into(), SharedString::from);
                let dots = dots(swatches, cx);
                let chosen_dot = (options.iter().position(|o| Some(o) == chosen.as_ref()))
                    .and_then(|ix| dots.get(ix).copied().flatten());
                let (this, field, options) = (cx.weak_entity(), id.clone(), options.clone());
                let select = Button::new(name("panel-select", id))
                    .small()
                    .outline()
                    .dropdown_caret(true)
                    .map(|b| match chosen_dot {
                        Some(dot) => b.child(
                            h_flex()
                                .gap_1p5()
                                .items_center()
                                .child(swatch_dot(dot))
                                .child(label),
                        ),
                        None => b.label(label),
                    })
                    .map(|b| campo::field(b, false, cx))
                    .min_w(px(LIST_MIN_WIDTH))
                    .dropdown_menu(move |menu, _, _| {
                        options
                            .iter()
                            .enumerate()
                            .fold(menu.dressed(), |menu, (ix, option)| {
                                let (this, field) = (this.clone(), field.clone());
                                let value = Value::from(&**option);
                                let text = SharedString::from(option);
                                let entry = match dots.get(ix).copied().flatten() {
                                    Some(dot) => PopupMenuItem::element(move |_, _| {
                                        h_flex()
                                            .gap_1p5()
                                            .items_center()
                                            .child(swatch_dot(dot))
                                            .child(text.clone())
                                    }),
                                    None => PopupMenuItem::new(text),
                                };
                                let entry = match chosen.as_ref() == Some(option) {
                                    true => entry.checked(true),
                                    false => unchecked(entry),
                                };
                                let item = entry.on_click(move |_, _, cx| {
                                    let (field, value) = (field.clone(), value.clone());
                                    this.update(cx, |this, cx| this.set(field, value, cx)).ok();
                                });
                                menu.row(item)
                            })
                    });
                own(select, at)
            }
            Node::Checkbox {
                id, label, action, ..
            } => {
                let (field, action) = (id.clone(), *action);
                let checkbox = Checkbox::new(name("panel-checkbox", id))
                    .label(SharedString::from(label))
                    .checked(self.checked(id))
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        this.set(field.clone(), Value::Bool(*checked), cx);
                        if action {
                            this.act(field.clone(), cx)
                        }
                    }));
                own(checkbox, at)
            }
            Node::Switch { id, label, .. } => {
                let field = id.clone();
                let mut switch = Switch::new(name("panel-switch", id))
                    .checked(self.checked(id))
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        this.set(field.clone(), Value::Bool(*on), cx);
                        this.act(field.clone(), cx)
                    }));
                if let Some(label) = label {
                    switch = switch.accessibility_label(SharedString::from(label));
                }
                let row = h_flex()
                    .gap_2()
                    .items_center()
                    .children(
                        label
                            .as_ref()
                            .map(|l| div().text_sm().child(SharedString::from(l))),
                    )
                    .child(switch);
                own(row, at)
            }
            Node::Card {
                id,
                title,
                subtitle,
                badge,
                icon,
                selected,
                children,
            } => {
                let inner = At {
                    column: false,
                    row: false,
                    click: at.click || id.is_some(),
                };
                let icon = icon.as_deref().and_then(lucide);
                let header =
                    (title.is_some() || subtitle.is_some() || badge.is_some()) || icon.is_some();
                let recessed = campo::recessed(cx);
                let header = header.then(|| {
                    let line = |text: &Arc<str>| {
                        div().min_w_0().truncate().child(SharedString::from(text))
                    };
                    let title = (title.as_ref())
                        .map(|t| line(t).text_sm().font_weight(FontWeight::SEMIBOLD));
                    let subtitle = (subtitle.as_ref()).map(|s| line(s).text_xs().text_color(muted));
                    let mut lines = title.into_iter().chain(subtitle);
                    // On hover a clickable card shows where it goes, after its first line: at the
                    // end its room would keep the badge off the edge.
                    let arrow = id.is_some().then(|| {
                        div()
                            .flex_none()
                            .opacity(0.)
                            .group_hover("panel-card", |s| s.opacity(1.))
                            .child(
                                Icon::new(Lucide::ChevronRight)
                                    .with_size(px(14.))
                                    .text_color(muted),
                            )
                    });
                    h_flex()
                        .gap_2()
                        .children(icon.map(|icon| {
                            h_flex()
                                .size(px(campo::H))
                                .flex_none()
                                .justify_center()
                                .rounded(px(campo::RADIUS))
                                .bg(recessed)
                                .child(Icon::new(icon).with_size(px(14.)).text_color(muted))
                        }))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(h_flex().gap_1().children(lines.next()).children(arrow))
                                .children(lines),
                        )
                        .children(badge.as_ref().map(|b| {
                            campo::badge(b.to_string(), Tone::Neutral, cx)
                                .id(("panel-card-badge", k))
                                .test_support()
                        }))
                });
                let children: Vec<_> = (children.iter())
                    .map(|child| self.node(child, inner, n, window, cx).0)
                    .collect();
                let hover_line = Palette::global(cx).borda_forte;
                let chosen = Palette::global(cx).noite_2.blend(violet.opacity(0.1));
                let card = campo::card(cx)
                    .flex()
                    .flex_col()
                    .p_3()
                    .gap_2()
                    // Selected: a `boreal` edge and tint, over the card's own ground.
                    .when(*selected, |el| el.border_color(violet).bg(chosen))
                    .children(header)
                    .children(children);
                match id {
                    Some(action) => {
                        let action = action.clone();
                        card.id(("panel-card", k))
                            .group("panel-card")
                            .cursor_pointer()
                            .hover(move |el| el.border_color(hover_line))
                            .role(Role::Button)
                            .aria_label(title.as_ref().map_or("Card".into(), SharedString::from))
                            .focus_visible(move |el| el.border_color(ring))
                            // Focusable, and Enter or Space clicks it.
                            .tab_index(0)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.act(action.clone(), cx)),
                            )
                            .test_support()
                            .into_any_element()
                    }
                    None => card.into_any_element(),
                }
            }
            Node::Section {
                id,
                title,
                badge,
                children,
                ..
            } => {
                let open = self.open(id);
                let field = id.clone();
                let chevron = match open {
                    true => Lucide::ChevronDown,
                    false => Lucide::ChevronRight,
                };
                let header = h_flex()
                    .id(name("panel-section", id))
                    .h(px(24.))
                    .gap_1p5()
                    .px_1()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .role(Role::Button)
                    .aria_label(SharedString::from(title))
                    .aria_expanded(open)
                    .focus_visible(move |el| el.border_color(ring))
                    .tab_index(0)
                    .child(Icon::new(chevron).with_size(px(12.)).text_color(muted))
                    .child(
                        div()
                            .flex_none()
                            .max_w_2_3()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(title)),
                    )
                    .children(
                        (badge.as_ref()).map(|b| campo::badge(b.to_string(), Tone::Neutral, cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let open = this.open(&field);
                        this.set(field.clone(), Value::Bool(!open), cx)
                    }))
                    .test_support();
                let inner = At {
                    column: false,
                    row: false,
                    click: at.click,
                };
                let body = match open {
                    true => {
                        let children: Vec<_> = (children.iter())
                            .map(|child| self.node(child, inner, n, window, cx).0)
                            .collect();
                        Some(v_flex().gap_2().children(children))
                    }
                    // What follows keeps its numbers, so its element state.
                    false => {
                        *n += children.iter().map(size).sum::<usize>();
                        None
                    }
                };
                v_flex()
                    .gap_2()
                    .child(own(header, at))
                    .children(body)
                    .into_any_element()
            }
            Node::Tabs { id, tabs, end, .. } => {
                let current = self.selected(id, tabs).id.clone();
                let hover = campo::glass_hover(cx);
                // Every `style` is wai's segmented control.
                let bar = segment_bar(h_flex().flex_wrap(), cx).children(tabs.iter().map(|tab| {
                    let on = tab.id == current;
                    let (field, choice) = (id.clone(), tab.id.clone());
                    let tone = tab.tone;
                    let element = h_flex()
                        .id(name("panel-tab", &format!("{id}:{}", tab.id)))
                        .gap_1()
                        .cursor_pointer();
                    campo::side(element, on, cx)
                        .px_3()
                        .when(!on, |el| el.hover(move |el| el.bg(hover)))
                        .role(Role::Tab)
                        .aria_label(SharedString::from(&tab.title))
                        .aria_selected(on)
                        .focus_visible(move |el| el.bg(hover).border_color(ring))
                        .tab_index(0)
                        .child(SharedString::from(&tab.title))
                        .children(
                            (tab.badge.as_ref()).map(|b| campo::badge(b.to_string(), tone, cx)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set(field.clone(), Value::from(choice.as_str()), cx)
                        }))
                        .test_support()
                }));
                let inner = At {
                    column: at.column,
                    row: false,
                    click: at.click,
                };
                let end_at = At { row: true, ..inner };
                let end: Vec<_> = (end.iter())
                    .map(|child| self.node(child, end_at, n, window, cx).0)
                    .collect();
                let mut fills = false;
                let mut body = Vec::new();
                for tab in tabs {
                    if tab.id == current {
                        for child in &tab.children {
                            let (element, grows) = self.node(child, inner, n, window, cx);
                            fills |= grows;
                            body.push(element);
                        }
                    } else {
                        // What follows keeps its numbers, so its element state.
                        *n += tab.children.iter().map(size).sum::<usize>();
                    }
                }
                let element = (v_flex().gap_2())
                    .when(fills, |el| el.flex_1().min_h_0())
                    .child(if end.is_empty() {
                        // In a row, the track is as wide as its tabs.
                        own(h_flex().child(bar), at)
                    } else {
                        (h_flex().justify_between().items_center().gap_2())
                            .child(own(bar.flex_none(), at))
                            .child(h_flex().gap_2().children(end))
                            .into_any_element()
                    })
                    .child(
                        // Keyed by tab: each tab keeps its own scroll offsets.
                        v_flex()
                            .id(name("panel-tabs-body", &format!("{id}:{current}")))
                            .gap_2()
                            .when(fills, |el| el.flex_1().min_h_0())
                            .children(body),
                    );
                return (element.into_any_element(), fills);
            }
            Node::Alert { tone, title, text } => {
                let (fill, color, _) = campo::tint(*tone, cx);
                let icon = match tone {
                    Tone::Info => Lucide::Info,
                    Tone::Success => Lucide::CircleCheck,
                    Tone::Warning => Lucide::TriangleAlert,
                    Tone::Danger | Tone::Neutral => Lucide::CircleX,
                };
                h_flex()
                    .id(("panel-alert", k))
                    .items_start()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .bg(fill)
                    .text_sm()
                    .line_height(rems(ALERT_LINE))
                    .child(
                        h_flex().flex_none().h(rems(ALERT_LINE)).child(
                            div()
                                .debug_selector(move || format!("panel-alert-icon:{k}"))
                                .child(Icon::new(icon).with_size(px(14.)).text_color(color)),
                        ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .children(title.as_ref().map(|t| {
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(t))
                            }))
                            .child(SharedString::from(text)),
                    )
                    .test_support()
                    .into_any_element()
            }
            Node::Link {
                text,
                url,
                copy,
                icon,
                icon_only,
            } => {
                // A link that copies shows "Copied" for a moment, and opens nothing.
                let key = format!("link:{k}");
                let is_copy = copy.is_some();
                let copied = is_copy && self.is_copied(&key);
                let href = url.clone().filter(|_| !is_copy);
                let tip = match &href {
                    Some(url) => SharedString::from(url),
                    None => SharedString::from("Copy"),
                };
                let (open, copy) = (href.clone(), copy.clone());
                let click = cx.listener(move |this, _, _, cx| match (&copy, &open) {
                    (Some(text), _) => this.copy(key.clone(), text, cx),
                    (None, Some(url)) => cx.open_url(url),
                    (None, None) => {}
                });
                let label = match copied {
                    true => SharedString::from("Copied"),
                    false => SharedString::from(text),
                };
                let icon = match copied {
                    true => Some(Lucide::Check),
                    false => icon.as_deref().and_then(lucide),
                };
                if let Some(icon) = icon {
                    // Keyed by its url, as before; a copy link has none.
                    let id = match &href {
                        Some(url) => name("panel-link", url),
                        None => ElementId::from(("panel-link-button", k)),
                    };
                    let button = Button::new(id).small().icon(icon);
                    let button = match icon_only {
                        true => {
                            campo::icon(button.accessibility_label(label.clone())).tooltip(label)
                        }
                        false => grey(button.label(label), cx).tooltip(tip),
                    }
                    .on_click(click);
                    own(button, at)
                } else {
                    let trailing = match (copied, is_copy) {
                        (true, _) => Lucide::Check,
                        (false, true) => Lucide::Copy,
                        (false, false) => Lucide::ExternalLink,
                    };
                    let link = Link::new(("panel-link-text", k))
                        .text_color(aurora::ceu(cx))
                        .text_sm()
                        .truncate()
                        .child(
                            h_flex()
                                .gap_1()
                                .child(label)
                                .child(Icon::new(trailing).with_size(px(12.))),
                        );
                    let link = match href {
                        Some(url) => link.href(SharedString::from(url)),
                        None => link.on_click(click),
                    };
                    // The link takes its own clicks, even in a clickable card or row.
                    div()
                        .id(("panel-link", k))
                        .tooltip(campo::tip(&tip))
                        .child(link)
                        .test_support()
                        .into_any_element()
                }
            }
            Node::Spinner(label) => h_flex()
                .id(("panel-spinner", k))
                .gap_2()
                .items_center()
                .child((self.spinning.get_or_insert_with(|| cx.new(|_| Spinning))).clone())
                .children(label.as_ref().map(|l| {
                    div()
                        .text_sm()
                        .text_color(Palette::global(cx).tinta_2)
                        .child(SharedString::from(l))
                }))
                .into_any_element(),
            Node::Menu { label, icon, items } => {
                let icon = icon.as_deref().and_then(lucide);
                let icon = icon.or(label.is_none().then_some(Lucide::Ellipsis));
                let (this, items) = (cx.weak_entity(), items.clone());
                let menu = Button::new(("panel-menu", k))
                    .small()
                    .ghost()
                    .when_some(icon, |b, icon| b.icon(icon))
                    .map(|b| match label {
                        Some(l) => campo::button(b.label(SharedString::from(l)), cx),
                        None => campo::icon(b),
                    })
                    .dropdown_menu(move |menu, _, cx| {
                        items.iter().fold(menu.dressed(), |menu, item| {
                            let (this, action) = (this.clone(), item.id.clone());
                            let (confirm, danger) = (item.confirm.clone(), item.danger);
                            let text = SharedString::from(&item.label);
                            let entry = match danger {
                                true => campo::danger_item(text, cx),
                                false => PopupMenuItem::new(text),
                            };
                            menu.row(entry.on_click(move |_, window, cx| {
                                let action = action.clone();
                                this.update(cx, |this, cx| {
                                    this.press(action, confirm.as_ref(), danger, window, cx)
                                })
                                .ok();
                            }))
                        })
                    });
                let menu = own(menu, at);
                match self.foot {
                    true => div()
                        .id(("ext-foot-menu", k))
                        .test_support()
                        .opacity(0.)
                        .group_hover("ext-foot", |s| s.opacity(1.))
                        .child(menu)
                        .into_any_element(),
                    false => menu,
                }
            }
            Node::Pixels {
                id,
                rows,
                width,
                scale,
                palette,
            } => own(
                self.pixels(id.as_deref(), rows.clone(), *width, *scale, palette, k, cx),
                at,
            ),
            Node::Scene(scene) => {
                let state = self.scenes.get(&scene.id).cloned().unwrap_or_default();
                let now = cx.background_executor().now();
                let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
                own(ext_scene::draw(scene, &state, &focus, now, window, cx), at)
            }
            Node::Drawer {
                id,
                title,
                icon,
                width,
                end,
                children,
            } => {
                // In a foot, after another drawer or dismissed, it draws nothing.
                let dismissed = self.drawer.leaving.is_none()
                    && self.drawer.dismissed.as_deref() == Some(id.as_str());
                if self.foot || self.drawer.drawn.is_some() || dismissed {
                    *n += end.iter().chain(children).map(size).sum::<usize>();
                } else {
                    let overlay = self.drawer(
                        id,
                        title.as_ref(),
                        icon.as_deref(),
                        *width,
                        (end, children),
                        n,
                        window,
                        cx,
                    );
                    self.drawer.overlay = Some(overlay);
                }
                div().into_any_element()
            }
            Node::Sheet {
                id,
                title,
                icon,
                width,
                cancel,
                children,
                actions,
            } => {
                // In a foot, after another sheet or dismissed, it draws nothing.
                let dismissed = self.sheet.dismissed.as_deref() == Some(id.as_str());
                if self.foot || self.sheet.drawn.is_some() || dismissed {
                    *n += children.iter().chain(actions).map(size).sum::<usize>();
                } else {
                    let head = (title.as_ref(), icon.as_deref(), *width, cancel.as_ref());
                    let overlay = self.sheet(id, head, (children, actions), n, window, cx);
                    self.sheet.overlay = Some(overlay);
                }
                div().into_any_element()
            }
            Node::Unsupported => unsupported(cx),
        };
        (element, false)
    }

    /// Only the visible rows render: a list may hold any number of items.
    fn list(
        &self,
        k: usize,
        items: &Arc<[Option<Item>]>,
        subtitles: bool,
        plain: bool,
        fill: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let height = match (subtitles, plain) {
            (true, _) => TWO_LINE_ROW,
            (false, true) => PLAIN_ROW_HEIGHT,
            (false, false) => ROW_HEIGHT,
        };
        let rows = items.len().min(LIST_ROWS) as f32;
        // Plain rows float `ROW_GAP` apart; the others form one group, a hairline between them.
        let height = height + ROW_GAP;
        let (items, this) = (items.clone(), cx.weak_entity());
        uniform_list(("panel-list", k), items.len(), move |range, _, cx| {
            range
                .map(|ix| {
                    row(
                        ix,
                        items.len(),
                        items[ix].as_ref(),
                        height,
                        plain,
                        &this,
                        cx,
                    )
                })
                .collect::<Vec<_>>()
        })
        .w_full()
        .min_w(px(LIST_MIN_WIDTH))
        .map(|list| match fill {
            true => list.flex_1().min_h_0(),
            // A list scrolls, so in a filling column it would shrink to nothing.
            false => list.h(px(height * rows)).flex_none(),
        })
        .into_any_element()
    }

    /// A header, then only the visible rows: their cells are nodes, drawn when shown.
    fn table(
        &self,
        k: usize,
        columns: &[Column],
        rows: &Arc<[Option<TableRow>]>,
        fill: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Sentence-case heads under a hairline; the last column's figures sit at the right.
        let last = columns.len().saturating_sub(1);
        let header = h_flex()
            .h(px(26.))
            .px_2()
            .gap_2()
            .flex_none()
            .border_b_1()
            .border_color(Palette::global(cx).borda_forte)
            .text_size(fonts::ui(cx, 12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .children((columns.iter().enumerate()).map(|(c, col)| {
                cell(col.width, c == last && last > 0).child(col.title.to_string())
            }));
        let widths: Rc<[Option<f32>]> = columns.iter().map(|c| c.width).collect();
        // The rows as drawn: a parent's children follow it unless the user folded it.
        let mut flat = Vec::new();
        self.flatten(k, rows, &mut Vec::new(), &mut flat);
        // When some row has children, each first cell leaves room for the chevron.
        let room = flat.iter().any(|f| f.open.is_some());
        let (rows, flat) = (rows.clone(), Rc::new(flat));
        let count = flat.len();
        let body = uniform_list(
            ("panel-table", k),
            count,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                (range.map(|ix| {
                    let at = &flat[ix];
                    let row = row_at(&rows, &at.path);
                    this.table_row(ix, row, at, room, &widths, window, cx)
                }))
                .collect::<Vec<_>>()
            }),
        )
        .w_full()
        .map(|list| match fill {
            true => list.flex_1().min_h_0(),
            false => list
                .h(px(ROW_HEIGHT * count.min(LIST_ROWS) as f32))
                .flex_none(),
        });
        v_flex()
            .w_full()
            .min_w(px(LIST_MIN_WIDTH))
            .when(fill, |el| el.flex_1().min_h_0())
            .child(header)
            .child(body)
            .into_any_element()
    }

    /// Appends each row of `rows` to `out`, each open parent's children after it.
    fn flatten(
        &self,
        k: usize,
        rows: &[Option<TableRow>],
        path: &mut Vec<usize>,
        out: &mut Vec<Flat>,
    ) {
        for (ix, row) in rows.iter().enumerate() {
            path.push(ix);
            let children = row.as_ref().map(|r| &r.children[..]).unwrap_or_default();
            let id = row.as_ref().and_then(|r| r.id.as_deref());
            let key = match id {
                Some(id) => id.to_string(),
                None => format!("{k}/{path:?}"),
            };
            let open = (!children.is_empty()).then(|| !self.folded.contains(&key));
            out.push(Flat {
                path: path.clone(),
                level: path.len() - 1,
                open,
                key,
            });
            if open == Some(true) {
                self.flatten(k, children, path, out);
            }
            path.pop();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn table_row(
        &mut self,
        ix: usize,
        row: Option<&TableRow>,
        flat: &Flat,
        room: bool,
        widths: &[Option<f32>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let foreground = cx.theme().foreground;
        let Some(row) = row else {
            return h_flex()
                .id(("panel-row", ix))
                .h(px(ROW_HEIGHT))
                .px_1()
                .child(unsupported(cx))
                .into_any_element();
        };
        let at = At {
            column: false,
            row: true,
            click: row.id.is_some(),
        };
        // Cells number their own nodes: the row's element id scopes theirs.
        let mut n = 0;
        let last = widths.len().saturating_sub(1);
        let muted = cx.theme().muted_foreground;
        let cells: Vec<_> = (widths.iter().enumerate())
            .map(|(c, width)| {
                let content =
                    (row.cells.get(c)).map(|node| self.node(node, at, &mut n, window, cx).0);
                let mut cell = cell(*width, c == last && last > 0);
                if c == 0 && (room || flat.level > 0) {
                    // The chevron of a parent, else its width; nested rows step in.
                    let key = flat.key.clone();
                    let toggle = flat.open.map(|open| {
                        let icon = match open {
                            true => Lucide::ChevronDown,
                            false => Lucide::ChevronRight,
                        };
                        let button = Button::new(name("panel-row-toggle", &key))
                            .xsmall()
                            .ghost()
                            .size(px(DISCLOSURE))
                            .icon(Icon::new(icon).with_size(px(12.)).text_color(muted))
                            .accessibility_label(match open {
                                true => "Collapse",
                                false => "Expand",
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.folded.remove(&key) {
                                    this.folded.insert(key.clone());
                                }
                                cx.notify();
                            }));
                        own(button, at)
                    });
                    cell = cell
                        .pl(px(ROW_INDENT * flat.level as f32))
                        .gap_1()
                        .child(div().flex_none().w(px(DISCLOSURE)).children(toggle));
                }
                cell.children(content)
            })
            .collect();
        let (fill, tint) = (
            aurora::selected(cx),
            row.tone.map(|t| campo::row_tone(t, cx)),
        );
        let diff = matches!(row.tone, Some(RowTone::Added | RowTone::Removed));
        let selected = row.selected;
        // Over the stripe: the row's tone, then the selection.
        let tinted = move |el: Div| {
            el.when_some(tint, |el, (fill, edge)| {
                el.bg(fill)
                    .when(diff, |el| el.border_l_2().border_color(edge))
            })
            .when(selected, |el| el.bg(fill))
        };
        let line = |el: Div| {
            el.h(px(ROW_HEIGHT))
                .px_2()
                .gap_2()
                .items_center()
                .text_color(foreground)
        };
        let element = match &row.id {
            Some(action) => {
                let action = action.clone();
                let hover = row_hover(cx);
                let row = h_flex()
                    .rounded(px(8.))
                    .when(!selected, |el| el.hover(move |el| el.bg(hover)));
                tinted(line(row))
                    .id(("panel-row", ix))
                    .cursor_pointer()
                    .children(cells)
                    .on_click(cx.listener(move |this, _, _, cx| this.act(action.clone(), cx)))
                    .test_support()
                    .into_any_element()
            }
            // Read-only: every other row a `vidro` stripe, no hover.
            None => tinted(line(h_flex()).rounded(px(8.)).when(ix % 2 == 1, |el| {
                el.bg(Palette::global(cx).tinta.opacity(0.045))
            }))
            .id(("panel-row", ix))
            .children(cells)
            .test_support()
            .into_any_element(),
        };
        div().child(element).into_any_element()
    }

    /// Monospace lines, only the visible ones drawn, and as wide as the longest: it scrolls
    /// sideways too. With `follow` it stays at the end unless the
    /// user scrolled up.
    fn log(
        &mut self,
        k: usize,
        text: &Arc<str>,
        follow: bool,
        fill: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut lines: Vec<Range<usize>> = Vec::new();
        let mut start = 0;
        for (i, _) in text.match_indices('\n') {
            lines.push(start..i);
            start = i + 1;
        }
        if start < text.len() {
            lines.push(start..text.len());
        }
        let count = lines.len();
        let widest = (0..count).max_by_key(|&ix| text[lines[ix].clone()].chars().count());
        let (scroll, seen) =
            (self.logs.entry(k)).or_insert_with(|| (UniformListScrollHandle::new(), 0));
        // Before this layout: whether the user left it at the end (`None`: nothing to scroll).
        if follow && count != *seen && scroll.is_scrolled_to_end() != Some(false) {
            scroll.scroll_to_bottom();
        }
        *seen = count;
        let scroll = scroll.clone();
        let (lines, body) = (Rc::new(lines), text.clone());
        let list = uniform_list(("panel-log", k), count, move |range, _, _| {
            range
                .map(|ix| {
                    let line = body[lines[ix].clone()].replace('\t', "    ");
                    div()
                        .id(("panel-log-line", ix))
                        .h(px(LOG_LINE))
                        // Its end scrolls clear of the Copy button.
                        .pr(px(COPY))
                        .whitespace_nowrap()
                        .child(SharedString::from(line))
                        .test_support()
                })
                .collect::<Vec<_>>()
        })
        .with_width_from_item(widest)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(&scroll)
        .size_full();
        let copied = text.clone();
        let copy = Button::new(("panel-log-copy", k))
            .xsmall()
            .ghost()
            .size(px(COPY))
            .icon(Lucide::Copy)
            .tooltip("Copy")
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.to_string()))
            });
        let (beside, over) = LOG_PAD;
        div()
            .debug_selector(|| "panel-log".into())
            .relative()
            .w_full()
            .min_w(px(LIST_MIN_WIDTH))
            .px(px(beside))
            .py(px(over))
            .rounded(px(campo::RADIUS))
            .bg(campo::recessed(cx))
            .font_family(fonts::editor_family(cx))
            .text_size(fonts::editor(cx, 11.))
            .map(|el| match fill {
                true => el.flex_1().min_h_0(),
                false => el
                    .h(px(LOG_LINE * count.clamp(1, LIST_ROWS) as f32 + 2. * over))
                    .flex_none(),
            })
            .child(list)
            .child(div().absolute().top_1().right_1().child(copy))
            .into_any_element()
    }
}

fn row(
    ix: usize,
    count: usize,
    item: Option<&Item>,
    height: f32,
    plain: bool,
    panel: &WeakEntity<ExtPanel>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let p = Palette::global(cx);
    let (first, last) = (ix == 0, ix + 1 == count);
    let slot = match plain {
        true => div().pb(px(ROW_GAP)),
        // One group: `noite_2`, a hairline around and between the rows, the ends rounded.
        false => div()
            .debug_selector(move || format!("panel-group-row:{ix}"))
            .bg(p.noite_2)
            .border_x_1()
            .border_t_1()
            .border_color(p.borda)
            .when(first, |el| el.rounded_t(px(10.)))
            .when(last, |el| el.rounded_b(px(10.)).border_b_1()),
    }
    .h(px(height));
    let Some(item) = item else {
        let row = h_flex().size_full().px_1().child(unsupported(cx));
        return slot.child(row).into_any_element();
    };
    let (action, panel) = (item.id.clone(), panel.clone());
    let subtitle = item.subtitle.as_ref().map(|s| {
        let s = SharedString::from(s);
        div()
            .text_xs()
            .text_color(theme.muted_foreground)
            .truncate()
            .child(s)
    });
    let muted = theme.muted_foreground;
    let title = div()
        .text_sm()
        .when(plain, |el| el.font_weight(FontWeight::SEMIBOLD))
        .min_w_0()
        .truncate()
        .child(SharedString::from(&item.title));
    let note = (item.note.as_ref()).map(|n| {
        let n = SharedString::from(n);
        div()
            .text_sm()
            .text_color(muted)
            .min_w_0()
            .truncate()
            .child(n)
    });
    let icon = (item.icon.as_deref().and_then(lucide)).map(|icon| {
        div()
            .id(name("panel-item-icon", &item.id))
            .flex_none()
            .child(
                Icon::new(icon)
                    .with_size(px(14.))
                    .text_color(tone_color(item.tone, cx)),
            )
            .test_support()
    });
    let lead = (item.lead.as_ref()).map(|l| {
        div()
            .flex_none()
            .max_w(px(120.))
            .truncate()
            .text_xs()
            .text_color(muted)
            .child(SharedString::from(l))
    });
    let base = match plain {
        true => h_flex().rounded(px(8.)),
        // The fill stays inside the group's line, its corners too.
        false => h_flex()
            .when(first, |el| el.rounded_t(px(9.)))
            .when(last, |el| el.rounded_b(px(9.))),
    };
    let hover = row_hover(cx);
    let base = match item.selected {
        true => base.bg(aurora::selected(cx)),
        false => base.hover(move |el| el.bg(hover)),
    };
    // Title and note share one truncating line; a subtitle goes under the title when there is one.
    let selector = format!("panel-item-text:{}", item.id);
    let text = h_flex()
        .debug_selector(move || selector)
        .gap_2()
        .min_w_0()
        .overflow_hidden()
        .child(title)
        .children(note);
    let item = base
        .size_full()
        .px_2()
        .gap_2()
        .text_color(theme.foreground)
        .id(("panel-item", ix))
        .cursor_pointer()
        .when(item.indent, |el| el.pl(px(16.)))
        .children(icon)
        .children(lead)
        .child(v_flex().flex_1().min_w_0().child(text).children(subtitle))
        .children((item.badge.as_ref()).map(|b| campo::badge(b.to_string(), item.tone, cx)))
        .on_click(move |_, _, cx| {
            panel
                .update(cx, |panel, cx| panel.act(action.clone(), cx))
                .ok();
        })
        .test_support();
    slot.child(item).into_any_element()
}

/// How many numbers `node` takes in `ExtPanel::node`: itself and what it holds, as if every
/// section were open. A table's cells number their own.
fn size(node: &Node) -> usize {
    1 + match node {
        Node::Column { children, .. }
        | Node::Row { children, .. }
        | Node::Card { children, .. }
        | Node::Section { children, .. } => children.iter().map(size).sum(),
        Node::Tabs { tabs, end, .. } => {
            let tabs = tabs.iter().flat_map(|t| &t.children);
            end.iter().chain(tabs).map(size).sum()
        }
        Node::Drawer { end, children, .. } => end.iter().chain(children).map(size).sum(),
        Node::Sheet {
            children, actions, ..
        } => children.iter().chain(actions).map(size).sum(),
        _ => 0,
    }
}

/// Each option's swatch, as a colour.
fn dots(swatches: &[Option<Swatch>], cx: &App) -> Vec<Option<Hsla>> {
    (swatches.iter())
        .map(|s| s.map(|s| campo::swatch(s, cx)))
        .collect()
}

/// A select option's swatch: a 10 px dot.
fn swatch_dot(color: Hsla) -> Div {
    div()
        .flex_none()
        .size(px(10.))
        .rounded_full()
        .bg(color)
        .border_1()
        .border_color(color.opacity(0.4))
}

/// A table cell: `width` pixels, or a share of what the fixed ones leave.
fn cell(width: Option<f32>, end: bool) -> Div {
    match width {
        Some(width) => div().w(px(width)).flex_none(),
        None => div().flex_1().min_w_0(),
    }
    .flex()
    .items_center()
    .when(end, |el| el.justify_end())
    .truncate()
}

/// Inside a clickable card or table row, a control takes its own clicks: the card or row does
/// not get them too.
fn own(control: impl IntoElement, at: At) -> AnyElement {
    match at.click {
        true => div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(control)
            .into_any_element(),
        false => control.into_any_element(),
    }
}

pub(crate) fn tone_color(tone: Tone, cx: &App) -> Hsla {
    campo::tone_color(tone, cx)
}

/// The bundled Lucide icon named `name` in kebab-case (`git-pull-request`), as the panel `icon`
/// and the `icon` nodes name them.
pub(crate) fn lucide(name: &str) -> Option<Lucide> {
    static ICONS: OnceLock<HashMap<String, Lucide>> = OnceLock::new();
    let icons = ICONS.get_or_init(|| {
        (Lucide::ALL.iter())
            .filter_map(|&icon| {
                let path = icon.path();
                let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
                Some((name.to_owned(), icon))
            })
            .collect()
    });
    icons.get(name).copied()
}

/// The display leaves, drawn the same in a panel and in an item's hover card; `k` numbers the
/// node for its element id. Anything else is unsupported.
fn leaf(node: &Node, k: usize, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    match node {
        Node::Text {
            text,
            muted: dim,
            mono,
            style,
        } => match style {
            TextStyle::Label => campo::label(text.to_string(), cx),
            TextStyle::Plain => div().text_sm().child(SharedString::from(text)),
            TextStyle::Strong => div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(text)),
            TextStyle::Heading => div()
                .text_size(fonts::ui(cx, 15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(text)),
        }
        .when(*dim, |el| el.text_color(muted))
        .when(*mono, |el| el.font_family(fonts::editor_family(cx)))
        .into_any_element(),
        // A toned badge has an icon too: colour alone does not say the state.
        Node::Badge { text, tone } => {
            let icon = match tone {
                Tone::Neutral => None,
                Tone::Info => Some(Lucide::Info),
                Tone::Success => Some(Lucide::Check),
                Tone::Warning => Some(Lucide::TriangleAlert),
                Tone::Danger => Some(Lucide::X),
            };
            h_flex()
                .child(campo::tag(icon, SharedString::from(text), *tone, cx))
                .into_any_element()
        }
        // `boreal` on a `vidro_forte` track; warn or danger by `tone`.
        Node::Progress { value, tone } => div()
            .id(("panel-progress", k))
            .w_full()
            .h(px(6.))
            .rounded_full()
            .overflow_hidden()
            .bg(Palette::global(cx).vidro_forte)
            .child(
                div()
                    .h_full()
                    .w(relative(value.clamp(0., 1.)))
                    .rounded_full()
                    .bg(match tone {
                        Tone::Warning | Tone::Danger => tone_color(*tone, cx),
                        _ => campo::violet(cx),
                    }),
            )
            .into_any_element(),
        Node::Icon { name, tone } => match lucide(name) {
            Some(icon) => Icon::new(icon)
                .with_size(px(14.))
                .text_color(tone_color(*tone, cx))
                .into_any_element(),
            None => unsupported(cx),
        },
        Node::Divider => div()
            .w_full()
            .h(px(1.))
            .bg(cx.theme().border)
            .into_any_element(),
        Node::Spacer => div().flex_1().into_any_element(),
        Node::Kv(items) => v_flex()
            .gap_1()
            .children(items.iter().map(|(key, value)| {
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(
                        div()
                            .w(px(KV_KEY))
                            .flex_none()
                            .truncate()
                            .text_xs()
                            .text_color(muted)
                            .child(SharedString::from(key)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .child(SharedString::from(value)),
                    )
            }))
            .into_any_element(),
        _ => unsupported(cx),
    }
}

/// An item's hover card: the tree, then the extension's name. Display nodes only (the parser
/// makes anything else `Unsupported`), so nothing in it is interactive.
pub(crate) fn hover_card(node: &Node, ext_name: &SharedString, cx: &App) -> AnyElement {
    fn draw(node: &Node, n: &mut usize, cx: &App) -> AnyElement {
        *n += 1;
        match node {
            Node::Column { children, .. } => v_flex()
                .gap_1()
                .children(children.iter().map(|c| draw(c, n, cx)))
                .into_any_element(),
            Node::Row { children, .. } => h_flex()
                .gap_1()
                .children(children.iter().map(|c| draw(c, n, cx)))
                .into_any_element(),
            leaf_node => leaf(leaf_node, *n, cx),
        }
    }
    v_flex()
        .debug_selector(|| "item-card".into())
        .w(px(320.))
        .gap_2()
        .child(draw(node, &mut 0, cx))
        .child(
            div()
                .debug_selector(|| "item-card-footer".into())
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(ext_name.clone()),
        )
        .into_any_element()
}

/// A dashed chip: the extension sent something this wai does not draw.
fn unsupported(cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .debug_selector(|| "panel-unsupported".into())
        .flex_none()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded(px(6.))
        .border_1()
        .border_dashed()
        .border_color(campo::line(cx))
        .text_xs()
        .text_color(muted)
        .child(Icon::new(Lucide::CircleQuestionMark).with_size(px(12.)))
        .child("Unsupported element")
        .into_any_element()
}

/// The capsule track the segments of tabs and selects sit in: as round as they are, also when they
/// wrap.
fn segment_bar(bar: Div, cx: &App) -> Div {
    bar.debug_selector(|| "panel-track".into())
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(campo::H / 2. - 1.))
        .bg(Palette::global(cx).vidro)
}

/// A list or table row under the pointer: weaker than `aurora::selected`, so the two never look
/// alike. The selected row does not change.
fn row_hover(cx: &App) -> Hsla {
    cx.theme().list_hover
}

/// A node's grey button, with no line: a red or a filled one has none either.
fn grey(b: Button, cx: &App) -> Button {
    campo::button(b, cx).border_0()
}

/// A button or field's element id. Their ids are unique in a tree, and the kind keeps one kind's
/// element state from meeting another's.
fn name(kind: &str, id: &str) -> ElementId {
    ElementId::Name(format!("{kind}:{id}").into())
}

impl Render for ExtPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let status = |text: &'static str, selector: &'static str| {
            div()
                .debug_selector(move || selector.into())
                .text_sm()
                .text_color(muted)
                .child(text)
                .into_any_element()
        };
        let at = At {
            column: true,
            row: false,
            click: false,
        };
        self.drawer.drawn = None;
        self.sheet.drawn = None;
        let (body, fills) = match self.tree.clone() {
            None => (status("Waiting for the extension…", "panel-waiting"), false),
            Some(Err(TooLarge)) => (status("Panel too large", "panel-too-large"), false),
            Some(Ok(tree)) => self.node(&tree, at, &mut 0, window, cx),
        };
        let drawer = self.drawer.overlay.take();
        let sheet = self.sheet.overlay.take();
        self.sheet.shown = self.sheet.drawn.take();
        if self.drawer.leaving.is_none() {
            self.drawer.shown = self.drawer.drawn.take();
        }
        // A filling list scrolls itself; anything else scrolls with the panel.
        match self.foot {
            true => v_flex()
                .id("ext-panel")
                .group("ext-foot")
                .w_full()
                .px_2()
                .pt_1()
                .child(body)
                .into_any_element(),
            false => div()
                .relative()
                .size_full()
                .child(
                    v_flex()
                        .id("ext-panel")
                        .size_full()
                        .p_2()
                        .when(!fills, |el| el.overflow_y_scroll())
                        .child(body),
                )
                .children(drawer)
                .children(sheet)
                .into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests;
