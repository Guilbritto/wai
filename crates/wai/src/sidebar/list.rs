//! The list left of the sheet: its search, sections, planned lines and foot, and its folded form.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use chrono::{DateTime, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, MoveDown};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Selectable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::SubagentState;
use wai_ext::PanelLocation;

use super::ask::{AskLine, ask_of};
use super::card::RowKey;
use super::groups::light;
use super::history::{HistoryEntry, history_title, relative_date};
use super::keys::Keys;
use super::menus::OpenMenu;
use super::rows::{FACE_CELL, KeyedMenu, Tall, keyed_menu, menu_key, over_rows};
use super::{SUB_ROW_HEIGHT, draft_title, session_title};
use crate::app::{FilterSessions, NewSession, ToggleSidebar};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::campo::keys;
use crate::campo::menu::Menu as _;
use crate::chat::model::{IDLE_AFTER, Subagent};
use crate::chat::{ChatModel, ChatSession, TurnState};
use crate::hover::Part;
use crate::lifecycle::Lifecycle;
use crate::pins::KeyMenu;
use crate::workspace::{Dragged, DraggedSession, Place, Workspace};

/// What the search field says while it is empty.
pub(crate) const SEARCH: &str = "Search sessions";

/// Its shortcut, as its hint shows it.
const SEARCH_KEY: &str = keys("⌘⇧K", "Ctrl+Shift+K");

/// Where a session lists: its lifecycle first, then what it waits on or does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bucket {
    Needs,
    Working,
    Active,
    Snoozed,
    Done,
}

impl Bucket {
    /// Its section in the list, as `state.json` names a folded one.
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Needs => "needs",
            Self::Working => "working",
            Self::Active => "active",
            Self::Snoozed => "snoozed",
            Self::Done => "done",
        }
    }
}

/// Whether `s` waits for the user, an ask or a failure: the one rule of every count of them (the
/// list, its groups, the tabs, Home, Room and the top bar).
pub(crate) fn waits_for_you(s: &ChatSession) -> bool {
    place(s) == Bucket::Needs
}

pub(crate) fn place(s: &ChatSession) -> Bucket {
    match s.model.lifecycle {
        Lifecycle::Snoozed { .. } => Bucket::Snoozed,
        Lifecycle::Done => Bucket::Done,
        Lifecycle::Active => match s.status() {
            TurnState::NeedsYou | TurnState::Error(_) => Bucket::Needs,
            TurnState::Working => Bucket::Working,
            TurnState::Idle => Bucket::Active,
        },
    }
}

/// The line of one level beside a nested row: none where that ancestor has no sibling below, the
/// whole row's height where it has, and the short line that ends at the row's tick where the
/// row is its opener's last child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rail {
    Gap,
    Line,
    End,
}

/// A row of a section and how it nests: its `depth`, a `rail` per level, whether its own
/// children hang from its glyph (`stem`), the session that opened it, and whether it is a
/// second row for a child that needs the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NestedRow {
    pub ix: usize,
    pub depth: usize,
    pub rails: Vec<Rail>,
    pub stem: bool,
    pub opener: Option<usize>,
    pub again: bool,
}

impl NestedRow {
    fn root(ix: usize) -> Self {
        Self {
            ix,
            depth: 0,
            rails: Vec::new(),
            stem: false,
            opener: None,
            again: false,
        }
    }
}

/// How the rows of a list nest, per section.
pub(super) type Nesting = [Vec<NestedRow>; 5];

/// Nests `list` (each session's index in `sessions` with its own bucket, roots in this order).
/// A session whose opener is not in `list` is a root; a child is drawn under its opener, in the
/// opener's section, after its siblings that were opened before it. A child that needs the user
/// (`needs`) and is not drawn in Needs You gets one more top-level row there.
pub(super) fn nest(
    list: &[(usize, Bucket)],
    opener: impl Fn(usize) -> Option<usize>,
    needs: impl Fn(usize) -> bool,
) -> Nesting {
    let listed: std::collections::HashSet<usize> = list.iter().map(|(ix, _)| *ix).collect();
    let opener = |ix: usize| opener(ix).filter(|o| listed.contains(o) && *o != ix);
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    for (ix, _) in list {
        if let Some(o) = opener(*ix) {
            children.entry(o).or_default().push(*ix);
        }
    }
    for kids in children.values_mut() {
        kids.sort_unstable();
    }
    fn walk(row: NestedRow, children: &HashMap<usize, Vec<usize>>, out: &mut Vec<NestedRow>) {
        let kids = children.get(&row.ix).map(Vec::as_slice).unwrap_or(&[]);
        // The columns that stay open beside this row's children: its own line goes on only
        // when it has a sibling below.
        let mut columns = row.rails.clone();
        if let Some(own) = columns.last_mut().filter(|own| **own == Rail::End) {
            *own = Rail::Gap;
        }
        let (ix, depth) = (row.ix, row.depth);
        out.push(NestedRow {
            stem: !kids.is_empty(),
            ..row
        });
        for (n, kid) in kids.iter().enumerate() {
            let mut rails = columns.clone();
            rails.push(if n + 1 == kids.len() {
                Rail::End
            } else {
                Rail::Line
            });
            let child = NestedRow {
                ix: *kid,
                depth: depth + 1,
                rails,
                stem: false,
                opener: Some(ix),
                again: false,
            };
            walk(child, children, out);
        }
    }
    let mut out: Nesting = Default::default();
    let mut again = Vec::new();
    for (ix, bucket) in list.iter().filter(|(ix, _)| opener(*ix).is_none()) {
        let mut family = Vec::new();
        walk(NestedRow::root(*ix), &children, &mut family);
        if *bucket != Bucket::Needs {
            let needing = family.iter().filter(|r| r.depth > 0 && needs(r.ix));
            again.extend(needing.map(|r| NestedRow {
                depth: 0,
                rails: Vec::new(),
                stem: false,
                again: true,
                ..r.clone()
            }));
        }
        out[*bucket as usize].extend(family);
    }
    // The second rows take their places among Needs You's top-level rows, in the order the
    // sessions were opened.
    let mut blocks: Vec<Vec<NestedRow>> = Vec::new();
    for row in std::mem::take(&mut out[Bucket::Needs as usize]) {
        match row.depth {
            0 => blocks.push(vec![row]),
            _ => blocks.last_mut().expect("a root first").push(row),
        }
    }
    blocks.extend(again.into_iter().map(|row| vec![row]));
    blocks.sort_by_key(|block| block[0].ix);
    out[Bucket::Needs as usize] = blocks.into_iter().flatten().collect();
    out
}

/// Room for each session's subagent rows in the ids: `session * SUB_KEYS + n`.
const SUB_KEYS: usize = 1000;

/// A line of a section as it is drawn: a session's row, a subagent's row under it, or the row
/// that folds its idle subagents.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    /// `true`: its question is the line under it.
    Session(NestedRow, bool),
    Ask(NestedRow, AskLine),
    Sub {
        key: usize,
        parent: NestedRow,
        id: String,
        last: bool,
    },
    Fold {
        key: usize,
        parent: NestedRow,
        n: usize,
        last: bool,
    },
    /// A session of the folded list.
    Face(usize),
}

impl Line {
    fn height(&self, tall: Tall) -> f32 {
        match self {
            Line::Session(..) => tall.height,
            Line::Ask(_, ask) => ask.height(),
            Line::Sub { .. } | Line::Fold { .. } => SUB_ROW_HEIGHT,
            Line::Face(_) => FACE_CELL,
        }
    }

    /// Its session's place in `sessions`.
    fn ix(&self) -> usize {
        match self {
            Line::Session(row, _) | Line::Ask(row, _) => row.ix,
            Line::Sub { parent, .. } | Line::Fold { parent, .. } => parent.ix,
            Line::Face(ix) => *ix,
        }
    }

    /// What tells it apart from its section's other lines. By the session itself, not its place:
    /// that one's row, menu and focus are never another's once it is gone.
    fn name(&self, session: Option<EntityId>) -> String {
        let of = session.map_or(0, EntityId::as_u64);
        match self {
            Line::Session(row, _) => format!("s{of}-{}", row.again),
            Line::Ask(row, _) => format!("ask{of}-{}", row.again),
            Line::Sub { id, .. } => format!("sub{of}-{id}"),
            Line::Fold { .. } => format!("fold{of}"),
            Line::Face(_) => format!("face{of}"),
        }
    }
}

// How many times a section's lines were planned, and how many lines were drawn: the tests of "a
// chunk plans none" and "a scroll draws only what is near".
#[cfg(test)]
thread_local! {
    pub(crate) static LINE_PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static ROW_DRAWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The rows a section was planned for, and the lines planned from them.
type Planned = (Vec<NestedRow>, Rc<Vec<Line>>);

/// A folder wai knows, and when its last session was.
pub(crate) type LastFolder = (PathBuf, Option<DateTime<Utc>>);

/// The past sessions found for a filter.
type Past = (String, Rc<(Vec<usize>, usize)>);

/// History's cells, for a filter and an "All projects".
type Days = ((String, bool), Rc<Vec<HistoryEntry>>);

/// The workspace's planned lines per section, and the count of its notifies they were planned in:
/// a notify clears them, a chunk (which notifies a row's own view) does not.
#[derive(Default)]
pub(crate) struct LineCache {
    epoch: Cell<u64>,
    lines: RefCell<HashMap<String, Planned>>,
    past: RefCell<Option<Past>>,
    pub(super) days: RefCell<Option<Days>>,
    /// The last folders with no tab open, each with its last session's date.
    pub(crate) folders: RefCell<Option<Rc<Vec<LastFolder>>>>,
    /// The list's width: a question's height follows it.
    width: Cell<f32>,
    pub(super) keys: Rc<Keys>,
}

impl LineCache {
    pub(crate) fn clear(&self) {
        self.epoch.set(self.epoch.get() + 1);
        self.lines.borrow_mut().clear();
        *self.past.borrow_mut() = None;
        *self.days.borrow_mut() = None;
        *self.folders.borrow_mut() = None;
    }

    fn fit(&self, width: f32) {
        if self.width.replace(width) != width {
            self.clear();
        }
    }
}

/// The list as a view of its own. A scroll, or the pointer over a heading, notifies the view that
/// drew the element: were it the workspace, each would clear the planned lines and draw every
/// row again.
pub(crate) struct SessionList(pub(crate) WeakEntity<Workspace>);

impl Render for SessionList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = self.0.upgrade();
        div().size_full().children(
            workspace
                .map(|w| w.update(cx, |w, cx| w.render_sidebar(window, cx).into_any_element())),
        )
    }
}

/// A sidebar line as a view of its own. GPUI re-renders every ancestor of a view that notifies, so
/// a row that repaints for a subagent's chunk takes the workspace's render with it; the other
/// rows stay cached views and plan nothing again. A session's row also follows its session.
pub(super) struct SidebarRow {
    workspace: WeakEntity<Workspace>,
    line: Line,
    /// Its slot's id: which card is its, when its session shows in two places.
    name: SharedString,
    grouped: bool,
    epoch: u64,
    session: Option<Entity<ChatSession>>,
    /// A session's row's: Tab reaches it, Enter or Space clicks it.
    focus: FocusHandle,
    /// The pointer rests on it, so its card shows.
    card: bool,
    menu: Option<KeyedMenu>,
    _observe: Vec<Subscription>,
}

impl SidebarRow {
    fn new(slot: &RowSlot, cx: &mut Context<Self>) -> Self {
        let mut observe: Vec<_> = (slot.session.iter())
            .map(|s| cx.observe(s, |_, _, cx| cx.notify()))
            .collect();
        if let Some(workspace) = slot.workspace.upgrade()
            && has_card(&slot.line)
        {
            let key = slot.name.clone();
            // Only the row whose card comes or goes draws again.
            let hover = workspace.read(cx).row_hover.clone();
            observe.push(cx.observe(&hover, move |this, hover, cx| {
                let card = hover.read(cx).shown() == Some(&key);
                if this.card != card {
                    this.card = card;
                    cx.notify();
                }
            }));
        }
        Self {
            workspace: slot.workspace.clone(),
            line: slot.line.clone(),
            name: slot.name.clone(),
            grouped: slot.grouped,
            epoch: slot.epoch,
            session: slot.session.clone(),
            focus: cx.focus_handle().tab_stop(true),
            card: false,
            menu: None,
            _observe: observe,
        }
    }

    fn set(&mut self, line: &Line, grouped: bool, epoch: u64, cx: &mut Context<Self>) {
        let same = self.line == *line && self.grouped == grouped && self.epoch == epoch;
        if !same {
            (self.line, self.grouped, self.epoch) = (line.clone(), grouped, epoch);
            cx.notify();
        }
    }

    /// The session's menu under its row, with the focus in it.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let closed = |this: &mut Self, held, window: &mut Window, cx: &mut Context<Self>| {
            this.menu = None;
            if held {
                this.focus.focus(window, cx);
            }
            cx.notify();
        };
        let build = Workspace::row_menu(self.workspace.clone(), session);
        self.menu = Some(keyed_menu(build, closed, window, cx));
        cx.notify();
    }
}

/// A session's row and its face have a card.
fn has_card(line: &Line) -> bool {
    matches!(line, Line::Session(..) | Line::Face(_))
}

impl Render for SidebarRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        ROW_DRAWS.with(|n| n.set(n.get() + 1));
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let (line, grouped, focus) = (&self.line, self.grouped, &self.focus);
        // The cached slot is as wide as its column; so is the row when it is drawn afresh.
        let row = workspace.update(cx, |workspace, cx| {
            workspace.line_element(line, grouped, focus, cx)
        });
        let el = v_flex().w_full().child(row);
        let Some(session) = self.session.clone().filter(|_| has_card(&self.line)) else {
            return el.into_any_element();
        };
        let key: RowKey = self.name.clone();
        // Never beside a drag, a name being typed or an open menu.
        let card = self.card
            && self.menu.is_none()
            && !cx.has_active_drag()
            && !cx.has_global::<OpenMenu>()
            && !crate::bars::in_menu(window)
            && workspace.read(cx).renaming.is_none();
        let card = card.then(|| {
            let row = cx.entity();
            let card = workspace.update(cx, |w, cx| {
                w.session_card(&session, key.clone(), &row, window, cx)
            });
            let beside = div().absolute().top_0().left(relative(1.));
            beside.child(over_rows(div().pl(px(SIDE + 6.)).child(card)))
        });
        let menu = (self.menu.as_ref()).map(|(menu, _)| {
            let under = div().absolute().top(relative(1.)).left(px(SIDE));
            under.child(over_rows(menu.clone()))
        });
        let hover = workspace.read(cx).row_hover.clone();
        let pressed = hover.clone();
        el.id("line")
            .relative()
            .children(card)
            .children(menu)
            .on_hover(move |over, _, cx| {
                hover.update(cx, |hover, cx| {
                    hover.hovered(key.clone(), Part::Anchor, *over, cx)
                })
            })
            .capture_any_mouse_down(move |_, _, cx| pressed.update(cx, |hover, cx| hover.close(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.menu.is_some() {
                    return;
                }
                if menu_key(event) {
                    cx.stop_propagation();
                    this.open_menu(window, cx);
                } else if this.focus.is_focused(window)
                    && let (Some(workspace), Some(session)) =
                        (this.workspace.upgrade(), &this.session)
                {
                    // Right and left show and hide its subagents.
                    let done = |_: &mut Workspace, cx: &mut Context<Workspace>| {
                        Workspace::unfold_key(session, event, cx)
                    };
                    if workspace.update(cx, done) {
                        cx.stop_propagation();
                    }
                }
            }))
            .into_any_element()
    }
}

/// How far past the list's edges its lines are drawn: the arrows find the next one there.
const NEAR: f32 = 160.;

/// Where a planned line goes: it finds (or makes) the line's `SidebarRow`, takes its height, and
/// draws it, cached, when it is on screen or near it. A row that moves is drawn again even when
/// cached, so a long list would draw all of its rows at each step of a scroll.
struct RowSlot {
    name: SharedString,
    workspace: WeakEntity<Workspace>,
    line: Line,
    grouped: bool,
    epoch: u64,
    session: Option<Entity<ChatSession>>,
    height: f32,
    keys: Rc<Keys>,
}

impl RowSlot {
    /// What the arrows stop at in the line, once `view` draws it.
    fn focus(&self, view: &Entity<SidebarRow>, cx: &App) -> Option<FocusHandle> {
        match &self.line {
            Line::Session(..) | Line::Face(_) => Some(view.read(cx).focus.clone()),
            Line::Sub { id, .. } => {
                let line = self.session.as_ref()?.read(cx).sub_lines.get(id)?;
                Some(line.read(cx).focus().clone())
            }
            // It asks for its own as it draws (`fold_row`); an answer is Tab's to reach.
            Line::Fold { .. } | Line::Ask(..) => None,
        }
    }
}

impl IntoElement for RowSlot {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for RowSlot {
    type RequestLayoutState = (Entity<SidebarRow>, Option<FocusHandle>);
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        Some(self.name.clone().into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let view =
            window.with_element_state(id.unwrap(), |state: Option<Entity<SidebarRow>>, _| {
                let view = match state {
                    Some(view) => {
                        view.update(cx, |row, cx| {
                            row.set(&self.line, self.grouped, self.epoch, cx)
                        });
                        view
                    }
                    None => cx.new(|cx| SidebarRow::new(self, cx)),
                };
                (view.clone(), view)
            });
        let focus = self.focus(&view, cx);
        if let Some(focus) = &focus {
            self.keys.stop(focus);
        }
        let mut style = Style::default();
        style.refine(div().w_full().h(px(self.height)).style());
        (window.request_layout(style, None, cx), (view, focus))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (view, focus): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        // What has the focus stays, or the window would take it for lost; so does an open menu.
        let kept = view.read(cx).menu.is_some()
            || (focus.as_ref()).is_some_and(|focus| focus.contains_focused(window, cx));
        if let Some(focus) = focus {
            self.keys.reveal(focus, bounds, window, cx);
        }
        let near = window.content_mask().bounds.dilate(px(NEAR));
        if !kept && !near.intersects(&bounds) {
            return None;
        }
        let mut style = div().size_full();
        let mut row = view
            .clone()
            .cached(style.style().clone())
            .into_any_element();
        row.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
        Some(row)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        row: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(row) = row {
            row.paint(window, cx);
        }
    }
}

/// What a session's subagents add under its row (R-15): a row of their own, or the one row that
/// folds the idle ones (the count).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Child {
    Sub(String),
    Fold(usize),
}

/// A session's subagent rows: the live ones in the order announced, active first. Two or more idle
/// ones fold into one `Fold(n)` after the active rows (their own rows follow it when `show_idle`);
/// a lone idle one stays a row. A session that is Snoozed or Done has none, nor one whose agent
/// exited (that marks its subagents Unknown).
pub(crate) fn child_rows(m: &ChatModel, now: Instant, show_idle: bool) -> Vec<Child> {
    if !matches!(m.lifecycle, Lifecycle::Active) {
        return Vec::new();
    }
    let live = m.subagents.iter().filter(|a| a.live());
    let (idle, active): (Vec<_>, Vec<_>) = live.partition(|a| a.idle(now, IDLE_AFTER));
    let sub = |a: &&Subagent| Child::Sub(a.id.clone());
    let mut rows: Vec<_> = active.iter().map(sub).collect();
    match idle.len() {
        0 | 1 => rows.extend(idle.iter().map(sub)),
        n => {
            rows.push(Child::Fold(n));
            if show_idle {
                rows.extend(idle.iter().map(sub));
            }
        }
    }
    rows
}

/// How many subagents the parent's chip counts (`+N`): every live one, idle or not.
pub(super) fn child_count(m: &ChatModel) -> usize {
    match m.lifecycle {
        Lifecycle::Active => m.subagents.iter().filter(|a| a.live()).count(),
        _ => 0,
    }
}

/// The chip's dot while the rows are hidden: the most urgent child, NeedsYou then Running; none
/// when every child is idle.
pub(super) fn chip_dot(m: &ChatModel, now: Instant) -> Option<SubagentState> {
    let live = || m.subagents.iter().filter(|a| a.live());
    match () {
        _ if !matches!(m.lifecycle, Lifecycle::Active) => None,
        _ if live().any(|a| a.state == SubagentState::NeedsYou) => Some(SubagentState::NeedsYou),
        _ if live().any(|a| !a.idle(now, IDLE_AFTER)) => Some(SubagentState::Running),
        _ => None,
    }
}

/// One line of a section: a session's row, or a subagent row under it (the session's row as laid
/// out, the row, and whether it is the last one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Entry {
    Session(NestedRow),
    Child(NestedRow, Child, bool),
}

/// A section's lines: each session's row, then its nested sessions (they are always shown), then its
/// subagent rows. A session with subagent rows hangs its stem from its glyph, and its last nested
/// session keeps its line going down to them.
pub(super) fn lay_out(rows: &[NestedRow], children: impl Fn(usize) -> Vec<Child>) -> Vec<Entry> {
    // A second row for a child that needs you has no subagents of its own.
    let kids: Vec<Vec<Child>> = (rows.iter())
        .map(|r| if r.again { Vec::new() } else { children(r.ix) })
        .collect();
    let mut rows = rows.to_vec();
    for p in 0..rows.len() {
        if kids[p].is_empty() {
            continue;
        }
        rows[p].stem = true;
        let depth = rows[p].depth;
        let end = (rows.iter().enumerate().skip(p + 1))
            .find(|(_, r)| r.depth <= depth)
            .map_or(rows.len(), |(q, _)| q);
        // From the last direct child on, its level of the lines goes on.
        if let Some(last) = (p + 1..end).rev().find(|q| rows[*q].depth == depth + 1) {
            for r in &mut rows[last..end] {
                r.rails[depth] = Rail::Line;
            }
        }
    }
    let mut out = Vec::new();
    // The rows still open: a row's subagents come once its nested sessions are done.
    let mut open: Vec<usize> = Vec::new();
    fn flush(
        open: &mut Vec<usize>,
        out: &mut Vec<Entry>,
        rows: &[NestedRow],
        kids: &[Vec<Child>],
        depth: usize,
    ) {
        while let Some(&p) = open.last() {
            if rows[p].depth < depth {
                break;
            }
            open.pop();
            let n = kids[p].len();
            for (i, c) in kids[p].iter().enumerate() {
                out.push(Entry::Child(rows[p].clone(), c.clone(), i + 1 == n));
            }
        }
    }
    for p in 0..rows.len() {
        flush(&mut open, &mut out, &rows, &kids, rows[p].depth);
        out.push(Entry::Session(rows[p].clone()));
        if !kids[p].is_empty() {
            open.push(p);
        }
    }
    flush(&mut open, &mut out, &rows, &kids, 0);
    out
}

/// The frame kept clear at the list's sides.
pub(super) const SIDE: f32 = 10.;

/// How many past sessions "Ended" shows before "Show all".
const PAST: usize = 5;

/// A past session's row, and the "Show all" under them.
const PAST_ROW: f32 = 34.;

/// What a work area or a group holds: how many sessions, how many need the user, and the rows the
/// filter leaves.
struct Held {
    ix: usize,
    count: usize,
    needs: usize,
    rows: Vec<NestedRow>,
}

/// What the list shows, in the order it does: the sections by state (their rows by `Bucket`), the
/// drafts (by their place in `drafts`: those that wait on a question once sent, those that start,
/// those not sent), the work areas and groups, then the past sessions (by their place in
/// `history`: the newest, and how many there are).
struct Listing {
    nested: Nesting,
    asking: Vec<usize>,
    starting: Vec<usize>,
    drafts: Vec<usize>,
    areas: Vec<Held>,
    groups: Vec<Held>,
    past: Rc<(Vec<usize>, usize)>,
}

impl Listing {
    fn is_empty(&self) -> bool {
        self.nested.iter().all(Vec::is_empty)
            && self.asking.is_empty()
            && self.starting.is_empty()
            && self.drafts.is_empty()
            && self.areas.is_empty()
            && self.groups.is_empty()
            && self.past.1 == 0
    }
}

impl Workspace {
    /// ⌘B: folds the list to its faces, or unfolds it.
    pub(crate) fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Settings covers it and Room has none: it shows again, unfolded, whatever it was.
        let covered = self.settings_view().is_some() || !self.has_list();
        self.close_settings(window, cx);
        if !self.has_list() {
            self.enter_project(cx);
        }
        self.list_folded = !(covered || self.list_folded);
        // The caret may have been in the list, or in Room.
        if self.list_folded || covered {
            self.regain_focus(window, cx);
        }
        self.save_state(cx);
        cx.notify();
    }

    /// The list on screen and unfolded, for what is typed in it: only a project has it.
    pub(super) fn show_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_settings(window, cx);
        if self.extensions_open || self.shown_place() != Place::Project {
            self.enter_project(cx);
        }
        if self.list_folded {
            self.list_folded = false;
            self.save_state(cx);
        }
        cx.notify();
    }

    /// "New group" of the project's menu.
    pub(crate) fn add_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_list(window, cx);
        self.new_group(None, window, cx);
    }

    /// "New work area" of the project's menu.
    pub(crate) fn add_work_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_list(window, cx);
        self.new_work_area(window, cx);
    }

    /// "Collapse all" of the project's menu: the groups and the work areas.
    pub(crate) fn collapse_all(&mut self, cx: &mut Context<Self>) {
        for group in &mut self.groups {
            group.collapsed = true;
        }
        for area in &mut self.work_areas {
            area.collapsed = true;
        }
        self.save_state(cx);
        cx.notify();
    }

    /// The list left of the sheet, on the frame: search and the project's menu, the sessions, an
    /// extension's panel, and "New session". Folded, a column of faces.
    pub(crate) fn render_sidebar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.lines.fit(f32::from(Self::list_width(window)));
        self.lines.keys.start(window, cx);
        let content =
            v_flex()
                .size_full()
                .text_color(aurora::tinta(cx))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.list_key(event, window, cx)
                }))
                .on_scroll(cx.listener(|this, _, _, cx| {
                    this.row_hover.update(cx, |hover, cx| hover.close(cx))
                }));
        if self.list_folded {
            return content.child(self.render_folded(cx));
        }
        let search = self.render_search(window, cx);
        let foot = self.ext_host.read(cx).panel_at(PanelLocation::SidebarFoot);
        content
            .child(search)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .debug_selector(|| "sidebar-body".into())
                    .child(self.render_sessions(cx)),
            )
            .children(foot.map(|p| {
                div()
                    .id("sidebar-foot")
                    .debug_selector(|| "sidebar-foot".into())
                    .flex_none()
                    .max_h(relative(0.5))
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(p.view.clone())
            }))
            .child(self.render_dock(cx))
    }

    /// The list's first row: the search, and "…", the project's menu.
    fn render_search(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focused = (self.sessions_filter.focus_handle(cx)).contains_focused(window, cx);
        let field = h_flex()
            .id("list-search")
            .flex_1()
            .min_w_0()
            .h(px(36.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(9.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .text_size(fonts::ui(cx, 13.))
            // Down leaves the search for the first row it found.
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                cx.stop_propagation();
                this.lines.keys.clone().step(true, window, cx)
            }))
            .when(focused, |el| el.border_color(cx.theme().ring))
            .when(!focused, |el| el.hover(|el| el.bg(aurora::hover_over(cx))))
            .child(
                Icon::new(Lucide::Search)
                    .size(px(15.))
                    .text_color(aurora::nevoa(cx)),
            );
        let field = field.child(
            Input::new(&self.sessions_filter)
                .appearance(false)
                .px_0()
                .flex_1()
                .min_w_0(),
        );
        const MORE: &str = "sidebar-more";
        let menu = window.use_keyed_state("project-more", cx, |_, _| KeyMenu::default());
        let opened = menu.read(cx).menu_over(MORE);
        let (press, workspace) = (menu.clone(), cx.entity());
        let more = Button::new(MORE)
            .ghost()
            .w(px(36.))
            .h(px(36.))
            .rounded(px(9.))
            .icon(Icon::new(Lucide::Ellipsis).size(px(16.)))
            .selected(opened.is_some())
            .accessibility_label("Project menu")
            // A `KeyMenu`, not the button's own: Rows leaves it open.
            .on_click(move |event, window, cx| {
                let focus = window.focused(cx).unwrap_or_else(|| cx.focus_handle());
                let workspace = workspace.clone();
                menu.update(cx, |menu, cx| {
                    if menu.opens(event) {
                        let build =
                            move |menu, window: &mut Window, cx: &mut Context<PopupMenu>| {
                                crate::menus::project_menu(menu, &workspace, window, cx)
                            };
                        menu.open(MORE.into(), focus, build, window, cx)
                    }
                })
            });
        let more = div()
            .debug_selector(|| MORE.into())
            .relative()
            .capture_any_mouse_down(move |_, _, cx| press.update(cx, |menu, _| menu.press(MORE)))
            .child(more)
            .children(opened.map(|menu| {
                let under = anchored()
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(menu);
                div()
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .child(deferred(under).with_priority(gpui_kit::base::POPUP_PRIORITY))
            }));
        h_flex()
            .flex_none()
            .px(px(SIDE))
            .pb(px(6.))
            .gap(px(2.))
            .child(
                field
                    .aria_label(SEARCH)
                    .tooltip(campo::tip(&format!("{SEARCH} ({SEARCH_KEY})")))
                    .test_support(),
            )
            .child(more)
    }

    /// The list's foot: "New session", and beside it the other ways to start.
    fn render_dock(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let workspace = cx.weak_entity();
        let raised = |button: Button| {
            campo::button(button, cx)
                .h(px(36.))
                .text_color(aurora::tinta(cx))
        };
        let others = raised(Button::new("sidebar-templates"))
            .w(px(36.))
            .px_0()
            .rounded(ButtonRounded::None)
            .rounded_l(px(3.))
            .rounded_r(px(9.))
            .icon(Icon::new(IconName::ChevronDown).size(px(14.)))
            .accessibility_label("Other ways to start")
            // Over the button: there is no room under it.
            .dropdown_menu_with_anchor(
                Anchor::BottomRight,
                move |menu, window, cx| match workspace.upgrade() {
                    Some(w) => crate::menus::new_session_menu(menu, &w, window, cx),
                    None => menu,
                },
            );
        h_flex()
            .flex_none()
            .px(px(SIDE))
            .pt(px(8.))
            .pb(px(6.))
            .gap(px(2.))
            .child(
                raised(Button::new("sessions-new"))
                    .flex_1()
                    .min_w_0()
                    .rounded(ButtonRounded::None)
                    .rounded_l(px(9.))
                    .rounded_r(px(3.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .icon(Icon::new(IconName::Plus).size(px(15.)))
                    .label("New session")
                    .tooltip(keys("New session (⌘N)", "New session (Ctrl+N)"))
                    .on_click(
                        cx.listener(|this, _, window, cx| {
                            this.new_session(&NewSession, window, cx)
                        }),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "sidebar-templates".into())
                    .child(others),
            )
    }

    /// Folded (⌘B): what unfolds it, a new session, then the faces in the list's order, each
    /// session once.
    fn render_folded(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let listing = self.listing("", cx);
        let mut seen = HashSet::new();
        let mut faces = Vec::new();
        let mut sessions = |rows: &[NestedRow], faces: &mut Vec<AnyElement>| {
            let new = (rows.iter()).filter(|row| seen.insert(row.ix));
            faces.extend(new.map(|row| self.slot("folded", Line::Face(row.ix), false, cx)));
        };
        let drafts = |ixs: &[usize], faces: &mut Vec<AnyElement>| {
            faces.extend(
                ixs.iter()
                    .map(|&ix| self.draft_face(ix, &self.drafts[ix], cx)),
            )
        };
        let [needs, working, active, snoozed, done] = &listing.nested;
        sessions(needs, &mut faces);
        drafts(&listing.asking, &mut faces);
        sessions(working, &mut faces);
        drafts(&listing.starting, &mut faces);
        sessions(active, &mut faces);
        sessions(snoozed, &mut faces);
        drafts(&listing.drafts, &mut faces);
        for held in listing.areas.iter().chain(&listing.groups) {
            sessions(&held.rows, &mut faces);
        }
        sessions(done, &mut faces);
        let button = |id: &'static str, icon, label: &'static str| {
            campo::bar_button(id, icon, label, FACE_CELL, false, cx)
        };
        v_flex()
            .size_full()
            .items_center()
            .gap(px(2.))
            .pb(px(6.))
            .child(
                button(
                    "topbar-sidebar",
                    Lucide::PanelLeft,
                    keys("Unfold the list (⌘B)", "Unfold the list (Ctrl+B)"),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_sidebar(&ToggleSidebar, window, cx)
                }))
                .test_support(),
            )
            .child(
                button(
                    "folded-new",
                    Lucide::Plus,
                    keys("New session (⌘N)", "New session (Ctrl+N)"),
                )
                .on_click(
                    cx.listener(|this, _, window, cx| this.new_session(&NewSession, window, cx)),
                )
                .test_support(),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(24.))
                    .h(px(1.))
                    .my(px(6.))
                    .bg(aurora::borda(cx)),
            )
            .child(
                v_flex()
                    .id("folded-list")
                    .track_focus(self.lines.keys.body(cx))
                    .track_scroll(&self.lines.keys.scroll)
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(2.))
                    .children(faces)
                    .test_support(),
            )
    }

    /// What the list shows of the project on screen (`in_tab`; a work area or a group with
    /// sessions of two shows in both, each time with that one's): the titles that hold `filter`.
    /// A row keeps its index in `sessions`, whichever section draws it.
    fn listing(&self, filter: &str, cx: &Context<Self>) -> Listing {
        let shown = |session: &Entity<ChatSession>| shows(filter, session_title(session.read(cx)));
        // A group lists its Active members; a Snoozed or Done one leaves it for its own section
        // (a session in a work area stays in its area).
        let members = |group: Option<usize>| {
            (self.sessions.iter().enumerate()).filter(move |(_, session)| {
                let id = &session.read(cx).id;
                let parked = matches!(place(session.read(cx)), Bucket::Snoozed | Bucket::Done);
                !self.is_hidden(session)
                    && self.in_tab(session, cx)
                    && match group {
                        Some(_) => self.group_of(id) == group && !parked,
                        None => {
                            self.area_of(id).is_none() && (parked || self.group_of(id).is_none())
                        }
                    }
            })
        };
        // Sessions outside any group or area, by lifecycle then status (each keeps its own
        // order, Snoozed by wake time).
        let mut by_state: [Vec<_>; 5] = Default::default();
        for (ix, session) in members(None).filter(|(_, session)| shown(session)) {
            by_state[place(session.read(cx)) as usize].push((ix, session));
        }
        by_state[Bucket::Snoozed as usize].sort_by_key(|(_, s)| match s.read(cx).model.lifecycle {
            Lifecycle::Snoozed { until, .. } => until,
            _ => i64::MAX,
        });
        // Once sent, a draft sits with the sessions.
        let (mut asking, mut starting, mut drafts) = (Vec::new(), Vec::new(), Vec::new());
        for (ix, draft) in self.drafts.iter().enumerate() {
            if !self.draft_in_tab(draft, cx) || !shows(filter, &draft_title(draft, cx)) {
                continue;
            }
            match draft.read(cx).starting.as_ref().map(|chat| chat.read(cx)) {
                None => drafts.push(ix),
                Some(s) if waits_for_you(s) => asking.push(ix),
                Some(_) => starting.push(ix),
            }
        }
        // A child lists under its opener, in the opener's section.
        let by_id: HashMap<&str, usize> = (self.sessions.iter().enumerate())
            .map(|(ix, s)| (s.read(cx).id.as_str(), ix))
            .collect();
        let opener = |ix: usize| {
            let id = self.sessions[ix].read(cx).opened_by.as_deref()?;
            by_id.get(id).copied()
        };
        let list: Vec<_> = (by_state.iter().flatten())
            .map(|(ix, s)| (*ix, place(s.read(cx))))
            .collect();
        let needs = |ix: usize| waits_for_you(self.sessions[ix].read(cx));
        let nested = nest(&list, opener, needs);
        // A work area or a group with sessions of other projects only is theirs, not this one's.
        let theirs = |ids: &[String]| {
            let mut its = (self.visible_sessions())
                .filter(|s| ids.contains(&s.read(cx).id))
                .peekable();
            its.peek().is_some() && !its.any(|s| self.in_tab(s, cx))
        };
        let waiting = |all: &[(usize, &Entity<ChatSession>)]| {
            (all.iter())
                .filter(|(_, s)| waits_for_you(s.read(cx)))
                .count()
        };
        let mut areas = Vec::new();
        for (ax, area) in self.work_areas.iter().enumerate() {
            if theirs(&area.panes) && self.shown_area != Some(ax) {
                continue;
            }
            let ids = self.area_now(ax, cx).panes;
            let all: Vec<_> = (ids.iter())
                .filter_map(|id| by_id.get(id.as_str()).map(|&ix| (ix, &self.sessions[ix])))
                .filter(|(_, session)| self.in_tab(session, cx))
                .collect();
            let rows: Vec<_> = (all.iter())
                .filter(|(_, session)| shown(session))
                .map(|(ix, _)| NestedRow::root(*ix))
                .collect();
            if filter.is_empty() || !rows.is_empty() {
                areas.push(Held {
                    ix: ax,
                    count: all.len(),
                    needs: waiting(&all),
                    rows,
                });
            }
        }
        let mut groups = Vec::new();
        for (gx, group) in self.groups.iter().enumerate() {
            if theirs(&group.sessions) {
                continue;
            }
            let all: Vec<_> = members(Some(gx)).collect();
            let hits: Vec<_> = (all.iter())
                .filter(|(_, session)| shown(session))
                .map(|(ix, _)| (*ix, Bucket::Active))
                .collect();
            if filter.is_empty() || !hits.is_empty() {
                let [_, _, rows, ..] = nest(&hits, opener, |_| false);
                groups.push(Held {
                    ix: gx,
                    count: all.len(),
                    needs: waiting(&all),
                    rows,
                });
            }
        }
        Listing {
            nested,
            asking,
            starting,
            drafts,
            areas,
            groups,
            past: self.past(filter, cx),
        }
    }

    /// The past sessions of the project on screen that `filter` leaves, open ones aside: the
    /// newest `PAST` in `history`, and how many there are. Looked for once until the workspace
    /// notifies: an agent can have thousands.
    fn past(&self, filter: &str, cx: &App) -> Rc<(Vec<usize>, usize)> {
        if let Some((of, past)) = &*self.lines.past.borrow()
            && of == filter
        {
            return past.clone();
        }
        let open: HashSet<&str> = (self.sessions.iter())
            .map(|s| s.read(cx).id.as_str())
            .collect();
        let past = (self.history.iter().enumerate())
            .filter(|(_, (cwd, row))| {
                !open.contains(row.id.as_str())
                    && shows(filter, history_title(row))
                    && self.tabs.here(cwd)
            })
            .map(|(ix, _)| ix);
        let mut past: Vec<_> = past.collect();
        let count = past.len();
        // RFC 3339 in one zone sorts as text; a row without a date goes last.
        past.sort_by(|a, b| {
            let at = |ix: &usize| self.history[*ix].1.updated_at.as_deref();
            at(b).cmp(&at(a))
        });
        past.truncate(PAST);
        let past = Rc::new((past, count));
        *self.lines.past.borrow_mut() = Some((filter.to_string(), past.clone()));
        past
    }

    /// The sections: Waiting for you, Working, Ready, Snoozed and Drafts (sessions outside any
    /// work area or group, and those a group lets go while they are Snoozed or Done), the work
    /// areas and groups with the rows they hold, then Ended. With text in the search only
    /// matching titles show, and a folded section or group holding one shows unfolded without
    /// changing its own state.
    fn render_sessions(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let filter = self.filter(cx);
        let filtering = !filter.is_empty();
        let listing = self.listing(&filter, cx);
        let nothing = listing.is_empty().then(|| match filtering {
            true => list_hint("sessions-no-match", "No sessions match", cx),
            false => list_hint("sessions-none", "No sessions yet", cx),
        });
        let drafts = |ixs: &[usize]| -> Vec<AnyElement> {
            (ixs.iter())
                .map(|&ix| self.draft_row(ix, &self.drafts[ix], cx).into_any_element())
                .collect()
        };
        let mut ungrouped: Vec<AnyElement> = Vec::new();
        let states = [
            ("needs", "sec-needs", "Waiting for you", &listing.asking[..]),
            ("working", "sec-working", "Working", &listing.starting),
            ("active", "sec-active", "Ready", &[]),
            ("snoozed", "sec-snoozed", "Snoozed", &[]),
        ];
        for (sessions, (key, id, label, sent)) in listing.nested.iter().zip(states) {
            if sessions.len() + sent.len() > 0 {
                // What the heading says: a session nested here in another state is not one more.
                let own = |row: &&NestedRow| place(self.sessions[row.ix].read(cx)).key() == key;
                let count = sessions.iter().filter(own).count() + sent.len();
                let rows = || {
                    let mut rows = self.session_lines(key, sessions, false, cx);
                    rows.extend(drafts(sent));
                    rows
                };
                let first = ungrouped.is_empty();
                ungrouped.push(self.section(key, id, label, Some(count), rows, first, cx));
            }
        }
        if !listing.drafts.is_empty() {
            let (count, first) = (Some(listing.drafts.len()), ungrouped.is_empty());
            let rows = || drafts(&listing.drafts);
            ungrouped.push(self.section("drafts", "sec-drafts", "Drafts", count, rows, first, cx));
        }
        let mut held = Vec::new();
        for Held {
            ix,
            count,
            needs,
            rows,
        } in &listing.areas
        {
            let area = &self.work_areas[*ix];
            let on = self.shown_area == Some(*ix);
            let collapsed = area.collapsed && !filtering;
            let header = self.work_area_row(*ix, area, *count, on, *needs, collapsed, cx);
            held.push(header.into_any_element());
            if !collapsed {
                held.extend(self.session_lines(&format!("area-{ix}"), rows, true, cx));
            }
        }
        for Held {
            ix,
            count,
            needs,
            rows,
        } in &listing.groups
        {
            let group = &self.groups[*ix];
            let collapsed = group.collapsed && !filtering;
            let header = self.group_header(*ix, group, *count, *needs, collapsed, cx);
            held.push(header.into_any_element());
            if !collapsed {
                held.extend(self.session_lines(&format!("group-{ix}"), rows, true, cx));
            }
        }
        let areas = (!held.is_empty()).then(|| {
            let (label, first) = ("Work areas and groups", ungrouped.is_empty());
            self.section("areas", "sec-areas", label, None, || held, first, cx)
        });
        let done = &listing.nested[Bucket::Done as usize];
        let past = &listing.past;
        let ended = (!done.is_empty() || past.1 > 0).then(|| {
            let rows = || {
                let mut rows = self.session_lines("done", done, false, cx);
                rows.extend(past.0.iter().map(|&ix| self.past_row(ix, cx)));
                rows.extend((past.1 > 0).then(|| self.show_all(cx)));
                rows
            };
            let first = ungrouped.is_empty() && areas.is_none();
            let own = |row: &&NestedRow| place(self.sessions[row.ix].read(cx)) == Bucket::Done;
            let count = Some(done.iter().filter(own).count() + past.1);
            self.section("done", "sec-done", "Ended", count, rows, first, cx)
        });
        v_flex()
            .size_full()
            .children(nothing)
            .child(
                // Sized to its rows; then it scrolls.
                v_flex()
                    .id("open-list")
                    .test_support()
                    .track_focus(self.lines.keys.body(cx))
                    .track_scroll(&self.lines.keys.scroll)
                    .min_h_0()
                    .overflow_y_scroll()
                    // The 1 px border below is the drop line's room.
                    .px(px(SIDE - 1.))
                    .pb(px(8.))
                    .child(
                        // A row dropped here leaves its group.
                        v_flex()
                            .id("open-ungrouped")
                            .border_1()
                            .border_color(gpui_kit::transparent_black())
                            .drag_over(light)
                            .on_drop(cx.listener(|this, dragged: &DraggedSession, _, cx| {
                                this.group_session(dragged, None, cx)
                            }))
                            .children(ungrouped)
                            .test_support(),
                    )
                    // As far in as the rows above, inside their drop line.
                    .children(
                        (areas.into_iter().chain(ended))
                            .map(|section| div().px(px(1.)).child(section)),
                    ),
            )
            .child(
                div()
                    .id("sessions-blank")
                    .flex_1()
                    .min_h_0()
                    .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            this.new_session(&NewSession, window, cx);
                        }
                    }))
                    .test_support(),
            )
    }

    /// A past session in "Ended": its title and how long ago it was. A click takes it up again;
    /// it drags to a pane as History's rows do.
    fn past_row(&self, ix: usize, cx: &Context<Self>) -> AnyElement {
        let summary = &self.history[ix].1;
        let title = history_title(summary).to_string();
        let date =
            (summary.updated_at.as_deref()).and_then(|at| relative_date(at, chrono::Utc::now()));
        let elsewhere = self.elsewhere.contains(&summary.id).then(|| {
            div()
                .id(("ended-elsewhere", ix))
                .flex_none()
                .aria_label("Open elsewhere")
                .tooltip(campo::tip("Open elsewhere"))
                .child(
                    Icon::new(Lucide::AppWindow)
                        .size(px(12.))
                        .text_color(aurora::nevoa(cx)),
                )
                .test_support()
        });
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::History(summary.clone()),
        };
        let (open, source) = (summary.clone(), summary.clone());
        let agent = self
            .default_agent()
            .filter(|agent| self.can_fork(agent, cx));
        let workspace = cx.weak_entity();
        let line = past_line(("ended", ix).into(), title.clone(), cx);
        (self.lines.keys)
            .at(line, format!("past-{}", summary.id), cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(aurora::tinta_2(cx))
                    .child(title),
            )
            .children(elsewhere)
            .children(date.map(|date| div().flex_none().text_size(fonts::ui(cx, 12.)).child(date)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.resume(&open, false, window, cx)
            }))
            .on_drag(dragged, DraggedSession::preview)
            // Registers the id so tests can find and drag it.
            .test_support()
            .context_menu(move |menu, _, _| {
                let (side, to_side) = (source.clone(), workspace.clone());
                let menu = menu
                    .dressed()
                    .row(
                        PopupMenuItem::new("Open to the side").on_click(move |_, window, cx| {
                            let open = |w: &mut Self, cx: &mut Context<Self>| {
                                w.resume(&side, true, window, cx)
                            };
                            to_side.update(cx, open).ok();
                        }),
                    );
                let Some(agent) = agent.clone() else {
                    return menu;
                };
                let (source, workspace) = (source.clone(), workspace.clone());
                menu.row(PopupMenuItem::new("Fork").on_click(move |_, window, cx| {
                    let (agent, id) = (agent.clone(), source.id.clone());
                    let (title, cwd) = (source.title.clone(), source.cwd.clone());
                    workspace
                        .update(cx, |w, cx| w.fork(agent, id, title, cwd, window, cx))
                        .ok();
                }))
            })
            .into_any_element()
    }

    /// Under the past sessions: all of them, in History.
    fn show_all(&self, cx: &Context<Self>) -> AnyElement {
        let line = past_line("ended-all".into(), "Show all".into(), cx);
        (self.lines.keys)
            .at(line, "past-all".into(), cx)
            .child("Show all")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.show_place(Place::History, window, cx)
            }))
            .test_support()
            .into_any_element()
    }

    /// A foldable section of the list: its header, then `rows`
    /// unless folded (a folded one never builds them). `key` is what `state.json` keeps; a filter
    /// with text unfolds it.
    #[allow(clippy::too_many_arguments)]
    fn section(
        &self,
        key: &'static str,
        id: &'static str,
        label: &'static str,
        count: Option<usize>,
        rows: impl FnOnce() -> Vec<AnyElement>,
        first: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let folded = self.folded.contains(key) && !self.filtering(cx);
        v_flex()
            .mt(px(if first { 4. } else { 16. }))
            .child(
                (self.lines.keys)
                    .at(section_header(id, label, count, folded, cx), id.into(), cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.fold(key, cx)))
                    .test_support(),
            )
            .when(!folded, |el| el.children(rows()))
            .into_any_element()
    }

    /// Folds section `key`, or unfolds it; not while the filter has text.
    pub(super) fn fold(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.filtering(cx) {
            return;
        }
        if !self.folded.remove(key) {
            self.folded.insert(key.to_string());
        }
        self.save_state(cx);
        cx.notify();
    }

    /// History's filter field, whose text narrows the list too: `campo::search_field` with its shortcut's cap.
    pub(super) fn filter_field(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let kbd = div()
            .flex_none()
            .px(px(4.))
            .rounded(px(5.))
            .border_1()
            .border_color(cx.theme().border)
            .text_size(fonts::ui(cx, 11.))
            .text_color(aurora::nevoa(cx))
            .child(SEARCH_KEY);
        campo::search_field(Lucide::ListFilter, &self.sessions_filter, window, cx)
            .id("sessions-filter")
            .flex_none()
            .mx(px(8.))
            .mb(px(8.))
            .child(kbd)
            .test_support()
    }

    /// The Sessions filter's text, lowercased: rows show when their title holds it.
    pub(super) fn filter(&self, cx: &App) -> String {
        self.sessions_filter.read(cx).value().to_lowercase()
    }

    /// The filter has text: the sections and groups show unfolded, and their toggles wait.
    pub(super) fn filtering(&self, cx: &App) -> bool {
        !self.sessions_filter.read(cx).value().is_empty()
    }

    /// ⌘⇧K: the list, with the caret in its search. History has the same search on its page, and
    /// with no project open it is the only one.
    pub(crate) fn filter_sessions(
        &mut self,
        _: &FilterSessions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.shown_place() {
            Place::History => self.show_place(Place::History, window, cx),
            Place::Home if self.tabs.active.is_none() => {
                self.show_place(Place::History, window, cx)
            }
            _ => self.show_list(window, cx),
        }
        self.sessions_filter
            .update(cx, |input, cx| input.focus(window, cx));
    }

    /// A section's lines: its sessions' rows, each followed by its question while it waits off
    /// screen, by its nested sessions, then by its subagent rows while the session shows them. Planned once per `key` until the workspace
    /// notifies; each line is a view of its own, so a chunk repaints one row and plans nothing.
    fn session_lines(
        &self,
        key: &str,
        rows: &[NestedRow],
        grouped: bool,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        // A section whose rows are not the ones it was planned for (a session came or went
        // without a notify in between) is planned again.
        let planned = self.lines.lines.borrow().get(key).cloned();
        let lines = match planned {
            Some((planned_for, lines)) if planned_for == rows => lines,
            _ => {
                // A question shows once: in "Waiting for you", or in the group that has it.
                let asks = grouped || key == "needs";
                let lines = Rc::new(self.plan_lines(rows, asks, grouped, cx));
                let entry = (rows.to_vec(), lines.clone());
                self.lines.lines.borrow_mut().insert(key.to_string(), entry);
                lines
            }
        };
        // The sections by state share a session's row: when its turn moves it from one to
        // another, its open menu and its focus stay.
        let of = if grouped { key } else { "state" };
        (lines.iter())
            .map(|line| self.slot(of, line.clone(), grouped, cx))
            .collect()
    }

    /// `line` as a view of its own, among those of `key`.
    fn slot(&self, key: &str, line: Line, grouped: bool, cx: &Context<Self>) -> AnyElement {
        let session = self.sessions.get(line.ix()).cloned();
        let name = line.name(session.as_ref().map(Entity::entity_id));
        RowSlot {
            name: format!("line-{key}-{name}").into(),
            workspace: cx.weak_entity(),
            height: line.height(self.tall()),
            line,
            grouped,
            epoch: self.lines.epoch.get(),
            session,
            keys: self.lines.keys.clone(),
        }
        .into_any_element()
    }

    /// The lines of a section, in the order they are drawn.
    fn plan_lines(
        &self,
        rows: &[NestedRow],
        asks: bool,
        grouped: bool,
        cx: &Context<Self>,
    ) -> Vec<Line> {
        #[cfg(test)]
        LINE_PLANS.with(|n| n.set(n.get() + 1));
        let now = cx.background_executor().now();
        let children = |ix: usize| {
            let s = self.sessions[ix].read(cx);
            match s.subagents_open {
                true => child_rows(&s.model, now, s.idle_open),
                false => Vec::new(),
            }
        };
        let mut seen: HashMap<usize, usize> = HashMap::new();
        let mut out = Vec::new();
        for entry in lay_out(rows, children) {
            match entry {
                Entry::Session(row) => {
                    let session = &self.sessions[row.ix];
                    let ask = (asks && !self.on_screen(session, cx))
                        .then(|| ask_of(session.read(cx)))
                        .flatten();
                    let width = self.lines.width.get();
                    let ask = ask
                        .map(|ask| AskLine::plan(&ask, &row, grouped, self.tall(), width, cx))
                        .map(|ask| Line::Ask(row.clone(), ask));
                    out.push(Line::Session(row, ask.is_some()));
                    out.extend(ask);
                }
                Entry::Child(parent, child, last) => {
                    let n = seen.entry(parent.ix).or_default();
                    let key = parent.ix * SUB_KEYS + *n;
                    *n += 1;
                    out.push(match child {
                        Child::Sub(id) => Line::Sub {
                            key,
                            parent,
                            id,
                            last,
                        },
                        Child::Fold(n) => Line::Fold {
                            key,
                            parent,
                            n,
                            last,
                        },
                    });
                }
            }
        }
        out
    }

    /// One planned line, drawn from the state as it is now.
    fn line_element(
        &self,
        line: &Line,
        grouped: bool,
        focus: &FocusHandle,
        cx: &Context<Self>,
    ) -> AnyElement {
        // A row view can repaint before the workspace re-plans a session that just left.
        let Some(session) = self.sessions.get(line.ix()) else {
            return div().into_any_element();
        };
        match line {
            Line::Session(row, asked) => self
                .open_row(session, grouped, row, *asked, focus, cx)
                .into_any_element(),
            Line::Ask(row, ask) => self.ask_row(row, *ask, session, grouped, cx),
            Line::Face(ix) => self.face_row(*ix, session, focus, cx),
            Line::Sub {
                key,
                parent,
                id,
                last,
            } => {
                let row = self.subagent_row(*key, parent, *last, session, id, grouped, cx);
                row.unwrap_or_else(|| div().into_any_element())
            }
            Line::Fold {
                key,
                parent,
                n,
                last,
            } => self.fold_row(*key, parent, *last, *n, session, grouped, cx),
        }
    }
}

/// A line of the past sessions.
fn past_line(id: ElementId, label: String, cx: &App) -> Stateful<Div> {
    let ring = cx.theme().ring;
    aurora::tab(false, cx)
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .focus_visible(move |el| el.border_color(ring))
        .h(px(PAST_ROW))
        .w_full()
        .min_w_0()
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(10.))
        .text_size(fonts::ui(cx, 13.))
}

/// The line in place of a list with nothing in it, on the headings' left edge.
pub(super) fn list_hint<T: Into<SharedString>>(
    id: &'static str,
    text: T,
    cx: &App,
) -> impl IntoElement + use<T> {
    let text: SharedString = text.into();
    div()
        .id(id)
        .px(px(SIDE + 11.))
        .py(px(6.))
        .text_size(fonts::ui(cx, 12.5))
        .text_color(aurora::nevoa(cx))
        .aria_label(text.clone())
        .child(text)
        .test_support()
}

/// The group a heading's chevron follows.
const HEADING_GROUP: &str = "section-heading";

/// A section's heading, 24 px: its name with `count` after it, and a chevron while it is folded or
/// under the pointer; the caller's click folds it.
pub(super) fn section_header(
    id: &'static str,
    name: &str,
    count: Option<usize>,
    folded: bool,
    cx: &App,
) -> Stateful<Div> {
    let ring = cx.theme().ring;
    let (icon, seen) = match folded {
        true => (IconName::ChevronRight, 1.),
        false => (IconName::ChevronDown, 0.),
    };
    let label = match count {
        Some(count) => format!("{name} {count}"),
        None => name.to_string(),
    };
    h_flex()
        .id(id)
        .group(HEADING_GROUP)
        .w_full()
        .min_w_0()
        .h(px(24.))
        .mb(px(2.))
        .gap(px(6.))
        .px(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .cursor_pointer()
        .text_size(fonts::ui(cx, 12.5))
        .text_color(aurora::nevoa(cx))
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_expanded(!folded)
        .focus_visible(move |el| el.border_color(ring))
        .child(div().min_w_0().truncate().child(label))
        .child(
            div()
                .flex_none()
                .opacity(seen)
                .group_hover(HEADING_GROUP, |el| el.opacity(1.))
                .child(Icon::new(icon).size(px(12.)).text_color(aurora::nevoa(cx))),
        )
}

/// Whether a row titled `title` shows for the lowercased `filter`; an empty one shows all.
pub(super) fn shows(filter: &str, title: &str) -> bool {
    filter.is_empty() || title.to_lowercase().contains(filter)
}
