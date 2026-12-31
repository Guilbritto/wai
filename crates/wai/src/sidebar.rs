//! The sidebar: the activity bar's panels (the open sessions with their status, the agent's
//! history, the project's files, search, the agents, then each running extension's panels).

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::{SessionSummary, SubagentState};
use wai_ext::PanelLocation;
pub use wai_settings::canonical;
use wai_settings::{CheckStatus, SessionGroup, WorkArea};

use crate::agents::AgentStatus;
use crate::app::{FilterSessions, NewSession, ToggleAgents, ToggleDone, ToggleSidebar};
use crate::appearance::fonts;
use crate::aurora;
use crate::bars::{HideEntry, hide_menu};
use crate::chat::model::{IDLE_AFTER, ScriptKind, Subagent};
use crate::chat::{ChatItem, ChatModel, ChatSession, DraftView, TurnState};
use crate::ext_host::PanelIcon;
use crate::lifecycle::{Lifecycle, Preset, preset_until};
use crate::pr::{RowPr, Tone};
use crate::settings_view::Section;
use crate::workspace::{Dragged, DraggedSession, MAX_PANES, Pane, Preview, Renamed, Workspace};

pub(crate) const ROW_HEIGHT: f32 = 28.;

/// The filter's shortcut, as its hint shows it.
const FILTER_KEY: &str = if cfg!(target_os = "macos") {
    "⌘K"
} else {
    "Ctrl+K"
};

/// The groups' swatches, in the order new groups take them.
pub(crate) const GROUP_COLORS: [fn(&App) -> Hsla; 6] = [
    aurora::tile_indigo,
    aurora::boreal,
    aurora::ceu,
    aurora::tile_pink,
    aurora::ambar,
    aurora::ok,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarTab {
    #[default]
    Sessions,
    History,
    Files,
    Search,
    Agents,
    /// An extension's panel, by its view. When the panel goes, the sessions show again.
    Panel(EntityId),
}

/// Each tab with its key (see `bars`), element id and label.
pub(crate) const TABS: [(SidebarTab, &str, &str, &str, Lucide); 5] = [
    (
        SidebarTab::Sessions,
        "wai.sessions",
        "tab-sessions",
        "Sessions",
        Lucide::MessagesSquare,
    ),
    (
        SidebarTab::History,
        "wai.history",
        "seg-history",
        "History",
        Lucide::RotateCcwClock,
    ),
    (
        SidebarTab::Files,
        "wai.files",
        "tab-files",
        "Files",
        Lucide::FolderTree,
    ),
    (
        SidebarTab::Search,
        "wai.search",
        "tab-search",
        "Search",
        Lucide::Search,
    ),
    (
        SidebarTab::Agents,
        "wai.agents",
        "tab-agents",
        "Agents",
        Lucide::Bot,
    ),
];

/// An extension panel's mark on the rail: the first letters of its first two words, else of its
/// one word.
pub(crate) fn initials(title: &str) -> String {
    let mut words = title.split_whitespace();
    let letters: String = match (words.next(), words.next()) {
        (Some(a), Some(b)) => a.chars().take(1).chain(b.chars().take(1)).collect(),
        (Some(a), None) => a.chars().take(2).collect(),
        _ => return "?".into(),
    };
    letters.to_uppercase()
}

/// What a session row says on its second line: one status, the highest that holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Detail {
    Doing(String),
    Edit {
        who: Option<String>,
        file: String,
    },
    Approval {
        who: Option<String>,
        title: String,
    },
    Question {
        who: Option<String>,
        text: String,
    },
    Finished(usize),
    /// A new worktree's setup script waits for the user's yes.
    Setup,
    PlanWritten,
    MarkedDone,
    Until(String),
    /// Where the session's pull request stands (`pr::row`).
    Pr(String),
    Idle,
    Exited,
    Draft,
}

/// The row's status: Done and Snoozed first, then approval, question, error, working, plan
/// written, finished (with `files` changed) and idle.
pub(crate) fn detail(m: &ChatModel, files: usize) -> Detail {
    match m.lifecycle {
        Lifecycle::Done => return Detail::MarkedDone,
        Lifecycle::Snoozed { until, .. } => {
            return Detail::Until(crate::lifecycle::row_until(until, now()));
        }
        Lifecycle::Active => {}
    }
    match &m.state {
        TurnState::Working => Detail::Doing(m.activity().unwrap_or_else(|| "Thinking…".into())),
        TurnState::NeedsYou => {
            let who = |id: &Option<String>| {
                let sub = m.subagents.iter().find(|s| Some(&s.id) == id.as_ref());
                sub.map(|s| s.title.clone())
            };
            let unprefixed = |text: &str, who: &Option<String>| match who {
                Some(name) => text
                    .strip_prefix(&format!("{name}: "))
                    .unwrap_or(text)
                    .to_string(),
                None => text.to_string(),
            };
            let permission = m.waiting.iter().find_map(|i| match i {
                ChatItem::Permission { request, .. } => Some(request),
                _ => None,
            });
            let question = m.waiting.iter().find_map(|i| match i {
                ChatItem::Question { request, .. } => Some(request),
                _ => None,
            });
            let setup = m
                .waiting
                .iter()
                .any(|i| matches!(i, ChatItem::ScriptAsk(a) if a.kind == ScriptKind::Setup));
            match (permission, question) {
                _ if setup => Detail::Setup,
                (Some(request), _) => {
                    let who = who(&request.subagent);
                    let files = m.items.iter().rev().find_map(|item| match item {
                        ChatItem::Tool(t) if t.id == request.tool_call_id => {
                            let paths: std::collections::HashSet<_> =
                                t.diffs.iter().map(|d| &d.path).collect();
                            Some(paths.len())
                        }
                        _ => None,
                    });
                    match &request.diff {
                        _ if files > Some(1) => Detail::Edit {
                            file: format!("{} files", files.unwrap_or_default()),
                            who,
                        },
                        Some(diff) => Detail::Edit {
                            file: (diff.path.file_name())
                                .map_or_else(String::new, |f| f.to_string_lossy().into_owned()),
                            who,
                        },
                        None => Detail::Approval {
                            title: unprefixed(&request.title, &who),
                            who,
                        },
                    }
                }
                (None, Some(request)) => {
                    let who = who(&request.subagent);
                    Detail::Question {
                        text: unprefixed(&request.message, &who),
                        who,
                    }
                }
                _ => Detail::Doing(m.activity().unwrap_or_default()),
            }
        }
        TurnState::Error(_) => Detail::Exited,
        TurnState::Idle if m.plan_written => Detail::PlanWritten,
        TurnState::Idle if m.done => Detail::Finished(files),
        TurnState::Idle => Detail::Idle,
    }
}

/// The row's second line: an Active or Done session with a pull request reads where it stands
/// (and a session snoozed until its checks finish); Working, Needs You and a timed snooze keep
/// `status`.
pub(crate) fn pr_line(status: &Detail, pr: Option<&wai_settings::PullRequest>) -> Detail {
    match (status, pr) {
        (
            Detail::Idle | Detail::Finished(_) | Detail::PlanWritten | Detail::MarkedDone,
            Some(pr),
        ) => Detail::Pr(crate::pr::row(pr).subtitle),
        (Detail::Until(_), Some(pr)) if pr.until_checks => Detail::Pr(crate::pr::row(pr).subtitle),
        _ => status.clone(),
    }
}

/// A row's status in plain words.
pub(crate) fn words(detail: &Detail) -> String {
    let lead = |who: &Option<String>, wants: String| match who {
        Some(name) => format!("{name} {wants}"),
        None => {
            let mut chars = wants.chars();
            chars
                .next()
                .map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
        }
    };
    match detail {
        Detail::Doing(text) => text.clone(),
        Detail::Edit { who, file } => lead(who, format!("wants to edit {file}")),
        Detail::Approval { who, title } => lead(who, format!("wants approval: {title}")),
        Detail::Question { who, text } => lead(who, format!("asks: {text}")),
        Detail::Finished(0) => "Finished".into(),
        Detail::Finished(1) => "Finished, 1 file changed".into(),
        Detail::Finished(n) => format!("Finished, {n} files changed"),
        Detail::Setup => "Waiting to run setup".into(),
        Detail::PlanWritten => "Plan written".into(),
        Detail::MarkedDone => "Marked as done".into(),
        Detail::Until(text) | Detail::Pr(text) => text.clone(),
        Detail::Idle => "Idle".into(),
        Detail::Exited => "Agent exited, restart to continue".into(),
        Detail::Draft => "Not started".into(),
    }
}

/// Where a session lists: its lifecycle first, then what it waits on or does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bucket {
    Needs,
    Working,
    Active,
    Snoozed,
    Done,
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
pub(crate) enum Rail {
    Gap,
    Line,
    End,
}

/// A row of a section and how it nests: its `depth`, a `rail` per level, whether its own
/// children hang from its glyph (`stem`), the session that opened it, and whether it is a
/// second row for a child that needs the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NestedRow {
    pub ix: usize,
    pub depth: usize,
    pub rails: Vec<Rail>,
    pub stem: bool,
    pub opener: Option<usize>,
    pub again: bool,
}

impl NestedRow {
    pub(crate) fn root(ix: usize) -> Self {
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
pub(crate) type Nesting = [Vec<NestedRow>; 5];

/// Ids of the second row of a child in Needs You start here, so they differ from its own row's.
pub(crate) const AGAIN: usize = 1 << 20;

/// Nests `list` (each session's index in `sessions` with its own bucket, roots in this order).
/// A session whose opener is not in `list` is a root; a child is drawn under its opener, in the
/// opener's section, after its siblings that were opened before it. A child that needs the user
/// (`needs`) and is not drawn in Needs You gets one more top-level row there.
pub(crate) fn nest(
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

/// A subagent row's height.
const SUB_ROW_HEIGHT: f32 = 24.;

/// Room for each session's subagent rows in the ids: `session * SUB_KEYS + n`.
pub(crate) const SUB_KEYS: usize = 1000;

/// How often a subagent row's age refreshes.
const AGE_EVERY: Duration = Duration::from_secs(30);

/// How faint an idle subagent's glyph is.
const IDLE_GLYPH_OPACITY: f32 = 0.6;

/// A line of a section as it is drawn: a session's row, a subagent's row under it, or the row
/// that folds its idle subagents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    Session(NestedRow),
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
}

impl Line {
    fn height(&self) -> f32 {
        match self {
            Line::Session(_) => 44.,
            _ => SUB_ROW_HEIGHT,
        }
    }

    /// What tells it apart from its section's other lines.
    fn name(&self) -> String {
        match self {
            Line::Session(row) => format!("s{}-{}", row.ix, row.again),
            Line::Sub { parent, id, .. } => format!("sub{}-{id}", parent.ix),
            Line::Fold { parent, .. } => format!("fold{}", parent.ix),
        }
    }
}

// How many times a section's lines were planned: the test of "a chunk plans none".
#[cfg(test)]
thread_local! {
    pub(crate) static LINE_PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The workspace's planned lines per section, and the count of its notifies they were planned in:
/// a notify clears them, a chunk (which notifies a row's own view) does not.
/// The rows a section was planned for, and the lines planned from them.
type Planned = (Vec<NestedRow>, Rc<Vec<Line>>);

#[derive(Default)]
pub(crate) struct LineCache {
    epoch: std::cell::Cell<u64>,
    lines: std::cell::RefCell<HashMap<String, Planned>>,
}

impl LineCache {
    pub(crate) fn clear(&self) {
        self.epoch.set(self.epoch.get() + 1);
        self.lines.borrow_mut().clear();
    }
}

/// A sidebar line as a view of its own. GPUI re-renders every ancestor of a view that notifies, so
/// a row that repaints for a subagent's chunk takes the workspace's render with it; the other
/// rows stay cached views and plan nothing again. A session's row also follows its session.
pub(crate) struct SidebarRow {
    workspace: WeakEntity<Workspace>,
    line: Line,
    grouped: bool,
    epoch: u64,
    _observe: Option<Subscription>,
}

impl SidebarRow {
    fn set(&mut self, line: &Line, grouped: bool, epoch: u64, cx: &mut Context<Self>) {
        let same = self.line == *line && self.grouped == grouped && self.epoch == epoch;
        if !same {
            (self.line, self.grouped, self.epoch) = (line.clone(), grouped, epoch);
            cx.notify();
        }
    }
}

impl Render for SidebarRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let (line, grouped) = (&self.line, self.grouped);
        // The cached slot is as wide as its column; so is the row when it is drawn afresh.
        let row = workspace.update(cx, |workspace, cx| {
            workspace.line_element(line, grouped, cx)
        });
        v_flex().w_full().child(row).into_any_element()
    }
}

/// Where a planned line goes: it finds (or makes) the line's `SidebarRow` and lays it out cached
/// at its height.
struct RowSlot {
    id: ElementId,
    workspace: WeakEntity<Workspace>,
    line: Line,
    grouped: bool,
    epoch: u64,
    session: Option<Entity<ChatSession>>,
}

impl IntoElement for RowSlot {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for RowSlot {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
    ) -> (LayoutId, AnyElement) {
        let view =
            window.with_element_state(id.unwrap(), |state: Option<Entity<SidebarRow>>, _| {
                let view = match state {
                    Some(view) => {
                        view.update(cx, |row, cx| {
                            row.set(&self.line, self.grouped, self.epoch, cx)
                        });
                        view
                    }
                    None => cx.new(|cx| SidebarRow {
                        workspace: self.workspace.clone(),
                        line: self.line.clone(),
                        grouped: self.grouped,
                        epoch: self.epoch,
                        _observe: (self.session.as_ref())
                            .map(|s| cx.observe(s, |_, _, cx| cx.notify())),
                    }),
                };
                (view.clone(), view)
            });
        let mut style = div().w_full().h(px(self.line.height()));
        let mut row = view.cached(style.style().clone()).into_any_element();
        (row.request_layout(window, cx), row)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        row: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        row.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        row: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        row.paint(window, cx);
    }
}

/// The geometry of a subagent row under `parent`: one step in, its rails those of the parent's
/// own (its level's line over once the parent is the last of its siblings) and one of its own.
fn child_geometry(key: usize, parent: &NestedRow, last: bool) -> NestedRow {
    let mut rails = parent.rails.clone();
    if let Some(own) = rails.last_mut().filter(|own| **own == Rail::End) {
        *own = Rail::Gap;
    }
    rails.push(if last { Rail::End } else { Rail::Line });
    NestedRow {
        ix: key,
        depth: parent.depth + 1,
        rails,
        stem: false,
        opener: Some(parent.ix),
        again: false,
    }
}

/// A subagent's age on its row: the time since it started, as a running clock.
pub(crate) fn sub_age(started: Instant, now: Instant) -> String {
    clock_age(now.saturating_duration_since(started))
}

/// A subagent row's detail and age as a view of its own: it observes its session, so a chunk
/// repaints this row alone, never the sidebar around it, and its timer refreshes the age.
pub(crate) struct SubagentLine {
    session: Entity<ChatSession>,
    id: String,
    /// The row's focus, so Tab reaches it and Enter or Space opens the subagent.
    focus: FocusHandle,
    /// The row's menu while Shift+F10 has it open (a right-click is the context menu's own).
    menu: Option<(Entity<PopupMenu>, Subscription)>,
    _observe: Subscription,
    _tick: Task<()>,
}

/// How a menu builds itself: the context menu's and Shift+F10's share it.
type MenuBuild = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// The priority of a popup's layer: over every row.
const POPUP_PRIORITY: usize = 100;

impl SubagentLine {
    pub(crate) fn new(session: &Entity<ChatSession>, id: String, cx: &mut Context<Self>) -> Self {
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(AGE_EVERY).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Self {
            session: session.clone(),
            id,
            focus: cx.focus_handle().tab_stop(true),
            menu: None,
            _observe: cx.observe(session, |_, _, cx| cx.notify()),
            _tick: tick,
        }
    }

    /// Opens the row's menu from the keyboard, under the row, with the focus in it.
    fn open_menu(&mut self, build: MenuBuild, window: &mut Window, cx: &mut Context<Self>) {
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| build(menu, window, cx));
        menu.focus_handle(cx).focus(window, cx);
        let closed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.menu = None;
            this.focus.focus(window, cx);
            cx.notify();
        });
        self.menu = Some((menu, closed));
        cx.notify();
    }

    /// The ids of the pieces a test looks for.
    pub(crate) fn element(&self, part: &str) -> SharedString {
        format!(
            "sub-{part}-{}-{}",
            self.session.entity_id().as_u64(),
            self.id
        )
        .into()
    }
}

impl Render for SubagentLine {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.session.read(cx);
        let Some(sub) = s.model.subagents.iter().find(|a| a.id == self.id) else {
            return div().into_any_element();
        };
        let name = match sub.title.is_empty() {
            false => sub.title.clone(),
            true => sub.kind.clone().unwrap_or_default(),
        };
        let detail = sub.detail(&s.model);
        let whole = match detail.is_empty() {
            true => name.clone(),
            false => format!("{name} - {detail}"),
        };
        let age = sub_age(sub.started, cx.background_executor().now());
        let hold = sub.state == SubagentState::NeedsYou;
        let (title_color, detail_color) = match hold {
            true => (aurora::brasa_text(cx), aurora::brasa_text(cx)),
            false => (aurora::tinta(cx), aurora::nevoa(cx)),
        };
        let title_weight = match hold {
            true => FontWeight::SEMIBOLD,
            false => FontWeight::NORMAL,
        };
        let tip = whole.clone();
        let menu = (self.menu.as_ref()).map(|(menu, _)| {
            deferred(
                anchored()
                    .snap_to_window_with_margin(px(8.))
                    .child(menu.clone()),
            )
            .with_priority(POPUP_PRIORITY)
        });
        h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .children(menu)
            .id(self.element("line"))
            .aria_label(whole.clone())
            .aria_description(whole)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .test_support()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .flex_none()
                            .max_w_full()
                            .truncate()
                            .text_color(title_color)
                            .font_weight(title_weight)
                            .child(name),
                    )
                    .when(!detail.is_empty(), |el| {
                        el.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(detail_color)
                                .child(format!(" - {detail}")),
                        )
                    }),
            )
            .child(
                div()
                    .id(self.element("age"))
                    .flex_none()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(aurora::nevoa(cx))
                    .aria_label(age.clone())
                    .test_support()
                    .child(age),
            )
            .into_any_element()
    }
}

/// How far each level of nesting steps in.
const NEST_STEP: f32 = 22.;

/// The ids and measures of a nested row's lines: those of a session row (44 px high, its tick at
/// 22 px) or of a subagent row (24 px high, its tick at mid-height).
struct LineKind {
    rail: &'static str,
    tick: &'static str,
    stem: &'static str,
    tick_top: f32,
    tick_w: f32,
    end_h: f32,
}

const SESSION_LINES: LineKind = LineKind {
    rail: "row-rail",
    tick: "row-tick",
    stem: "row-stem",
    tick_top: 22.,
    tick_w: 12.,
    end_h: 22.,
};

const SUBAGENT_LINES: LineKind = LineKind {
    rail: "sub-rail",
    tick: "sub-tick",
    stem: "sub-stem",
    tick_top: 12.,
    tick_w: 8.,
    end_h: 12.,
};

/// The lines that join a nested row to its opener (the mockup's `.lin-rail`, `.lin-tick` and
/// `.lin-stem`): a rail per level at `(level - 1) * 22 + 16`, the short one ending at the tick
/// 22 px from the row's top and 12 px wide, and the stem from the glyph at 32 px.
fn nest_lines(ix: usize, row: &NestedRow, cx: &App) -> Vec<AnyElement> {
    lines_of(&SESSION_LINES, ix, row, cx)
}

fn lines_of(kind: &LineKind, ix: usize, row: &NestedRow, cx: &App) -> Vec<AnyElement> {
    let color = aurora::nevoa(cx).alpha(0.45);
    // Offsets are from the row's outer edge; the row's 1 px border is inside it.
    let at = |v: f32| px(v - 1.);
    let line = |id: (&'static str, usize), level: usize| {
        div()
            .id(id)
            .absolute()
            .left(at(level as f32 * NEST_STEP + 16.))
            .w(px(1.))
            .bg(color)
            .test_support()
    };
    let mut lines = Vec::new();
    for (n, rail) in row.rails.iter().enumerate() {
        let rail_line = line((kind.rail, ix * 8 + n + 1), n).top(at(0.));
        match rail {
            Rail::Gap => {}
            Rail::Line => lines.push(rail_line.bottom(at(0.)).into_any_element()),
            Rail::End => lines.push(rail_line.h(px(kind.end_h)).into_any_element()),
        }
    }
    if row.depth > 0 {
        let tick = div()
            .id((kind.tick, ix))
            .absolute()
            .left(at((row.depth - 1) as f32 * NEST_STEP + 16.))
            .top(at(kind.tick_top))
            .w(px(kind.tick_w))
            .h(px(1.))
            .bg(color)
            .test_support();
        lines.push(tick.into_any_element());
    }
    if row.stem {
        let stem = line((kind.stem, ix), row.depth).top(at(32.)).bottom(at(0.));
        lines.push(stem.into_any_element());
    }
    lines
}

/// The context menu that is open: the row it belongs to (a menu of the snooze banner has none)
/// and the menu itself, so a menu replaced by another one is not taken for the closed one.
struct OpenMenu {
    row: Option<EntityId>,
    menu: EntityId,
}
impl Global for OpenMenu {}

/// Called by a menu's builder as it opens: the row outlines itself and the menu's highlight is
/// `boreal` (the theme's accent lent as the palette does; `Workspace::render` gives it back once
/// `menu_open` says no menu is left).
pub(crate) fn track_menu(row: Option<EntityId>, cx: &mut Context<PopupMenu>) {
    let menu = cx.entity_id();
    cx.set_global(OpenMenu { row, menu });
    crate::palette::blue_menu(cx);
    cx.subscribe_self(move |_, _: &DismissEvent, cx| {
        if cx.try_global::<OpenMenu>().is_some_and(|m| m.menu == menu) {
            cx.remove_global::<OpenMenu>();
        }
        cx.refresh_windows();
    })
    .detach();
    cx.refresh_windows();
}

pub(crate) fn menu_open(cx: &App) -> bool {
    cx.has_global::<OpenMenu>()
}

/// A row's frame while its context menu is open: a 2 px `boreal` outline in the row's corners.
fn menu_outline(ix: usize, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(("open-outline", ix))
        .aria_label("Menu open")
        .test_support()
        .absolute()
        .inset_0()
        .rounded(px(8.))
        .border_2()
        .border_color(aurora::boreal(cx))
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
pub(crate) fn child_count(m: &ChatModel) -> usize {
    match m.lifecycle {
        Lifecycle::Active => m.subagents.iter().filter(|a| a.live()).count(),
        _ => 0,
    }
}

/// The chip's dot while the rows are hidden: the most urgent child, NeedsYou then Running; none
/// when every child is idle.
pub(crate) fn chip_dot(m: &ChatModel, now: Instant) -> Option<SubagentState> {
    let live = || m.subagents.iter().filter(|a| a.live());
    match () {
        _ if !matches!(m.lifecycle, Lifecycle::Active) => None,
        _ if live().any(|a| a.state == SubagentState::NeedsYou) => Some(SubagentState::NeedsYou),
        _ if live().any(|a| !a.idle(now, IDLE_AFTER)) => Some(SubagentState::Running),
        _ => None,
    }
}

/// What a section lists: its sessions (nested ones too) and the drafts waiting on a question.
/// Subagent rows are not counted.
pub(crate) fn section_count(sessions: &[NestedRow], asking: usize) -> usize {
    sessions.len() + asking
}

/// One line of a section: a session's row, or a subagent row under it (the session's row as laid
/// out, the row, and whether it is the last one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    Session(NestedRow),
    Child(NestedRow, Child, bool),
}

/// A section's lines: each session's row, then its nested sessions (they are always shown), then its
/// subagent rows. A session with subagent rows hangs its stem from its glyph, and its last nested
/// session keeps its line going down to them.
pub(crate) fn lay_out(rows: &[NestedRow], children: impl Fn(usize) -> Vec<Child>) -> Vec<Entry> {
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

/// A history row's date, from the agent's RFC 3339 `updated_at`: its age as `short_age` gives
/// it, but a day old reads `yesterday`.
pub(crate) fn relative_date(updated_at: &str, now: DateTime<Utc>) -> Option<String> {
    let at = DateTime::parse_from_rfc3339(updated_at).ok()?;
    let age = (now - at.to_utc()).to_std().unwrap_or_default();
    Some(match age.as_secs() / 86_400 {
        1 => "yesterday".into(),
        _ => short_age(age),
    })
}

/// Whole units, rounded down: `45s`, `3m`, `2h`, `5d`.
pub(crate) fn short_age(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        3600..86_400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86_400),
    }
}

/// One cell of the History list.
enum HistoryEntry {
    Day {
        key: &'static str,
        label: &'static str,
        count: usize,
    },
    Row(usize),
}

/// A running turn's time as the mockup shows it: `0:42`, `12:08`; an hour or more as `short_age`.
pub(crate) fn clock_age(d: Duration) -> String {
    match d.as_secs() {
        s @ 0..3600 => format!("{}:{:02}", s / 60, s % 60),
        _ => short_age(d),
    }
}

impl Workspace {
    /// The history the sidebar lists: the project's sessions, or all of them.
    pub fn history_rows(&self) -> Vec<&SessionSummary> {
        self.history
            .iter()
            .filter(|(cwd, _)| self.all_projects || cwd.starts_with(&self.project))
            .map(|(_, summary)| summary)
            .collect()
    }

    /// Lists the default agent's sessions again: on `Ready`, after each turn and each new
    /// session, never on a timer. A newer refresh drops the one in flight.
    pub(crate) fn refresh_history(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.default_agent() else {
            return;
        };
        let ready = matches!(
            self.registry.read(cx).status(&agent),
            Some(AgentStatus::Ready(caps)) if caps.list_sessions
        );
        if !ready {
            return;
        }
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            return;
        };
        let claude = (agent == "claude").then(|| {
            let open: std::collections::HashSet<String> = (self.sessions.iter())
                .map(|s| s.read(cx))
                .filter(|s| s.agent == "claude")
                .map(|s| s.id.clone())
                .collect();
            (self.claude_home.clone(), self.quiet(), open)
        });
        self.history_task = Some(cx.spawn(async move |this, cx| {
            let sessions = match handle.list_sessions().await {
                Ok(sessions) => sessions,
                Err(e) => return eprintln!("wai: could not list {agent} sessions: {e}"),
            };
            // ponytail: stats ids × project dirs and runs ps once per refresh; read each projects dir once if it shows.
            let (rows, elsewhere) = cx
                .background_spawn(async move {
                    let ids: Vec<String> = match &claude {
                        Some((_, _, open)) => (sessions.iter())
                            .filter(|s| !open.contains(&s.id))
                            .map(|s| s.id.clone())
                            .collect(),
                        None => Vec::new(),
                    };
                    let found = match &claude {
                        Some((home, quiet, _)) => {
                            crate::elsewhere::open_elsewhere(home, &ids, quiet)
                        }
                        None => Default::default(),
                    };
                    let rows = sessions.into_iter().map(|s| (canonical(&s.cwd), s));
                    (rows.collect::<Vec<_>>(), found)
                })
                .await;
            this.update(cx, |this, cx| {
                let hidden = &this.hidden_sessions;
                this.history = rows
                    .into_iter()
                    .filter(|(_, row)| !hidden.contains(&row.id))
                    .collect();
                this.elsewhere = elsewhere;
                this.sync_drafts(cx);
                // R14: the saved state keeps no titles, so an untitled open session takes its
                // history title; a title the agent sends later still replaces it.
                for session in &this.sessions {
                    session.update(cx, |s, cx| {
                        if s.agent != agent || s.model.title.is_some() {
                            return;
                        }
                        let row = this.history.iter().find(|(_, row)| row.id == s.id);
                        if let Some((_, row)) = row {
                            s.model.title = row.title.clone();
                            cx.notify();
                        }
                    });
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// ⌘B, or a click on the selected rail icon: hides the sidebar, or shows it again. The main
    /// area and the sidebar never both go: hiding the sidebar brings a closed main area back.
    pub(crate) fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_hidden = !self.sidebar_hidden;
        if self.sidebar_hidden {
            self.main_closed = false;
            // The caret may have been in the sidebar.
            self.focus_pane(self.focused_pane, window, cx);
        }
        self.save_state(cx);
        cx.notify();
    }

    /// Selects `tab` and shows the sidebar.
    pub(crate) fn show_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        self.extensions_open = false;
        if tab != self.sidebar_tab {
            self.filter_open = false;
        }
        self.sidebar_tab = tab;
        if self.sidebar_hidden {
            self.sidebar_hidden = false;
            self.save_state(cx);
        }
        cx.notify();
    }

    /// The selected panel; the activity bar (`render_rail`) switches them.
    pub(crate) fn render_sidebar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let panels = self.ext_host.read(cx).panels();
        let shown = panels
            .iter()
            .find(|p| self.sidebar_tab == SidebarTab::Panel(p.view.entity_id()));
        let content = match self.sidebar_tab {
            SidebarTab::Panel(_) => div()
                .size_full()
                .children(shown.map(|p| p.view.clone()))
                .into_any_element(),
            SidebarTab::Sessions => self.render_sessions(cx).into_any_element(),
            SidebarTab::History => self.render_history(cx).into_any_element(),
            SidebarTab::Files => self.files.clone().into_any_element(),
            SidebarTab::Search => self.search.clone().into_any_element(),
            SidebarTab::Agents => self.render_agents(cx).into_any_element(),
        };
        let foot = self.ext_host.read(cx).panel_at(PanelLocation::SidebarFoot);
        // The views that list or find things share the foot and the Hide Sidebar button.
        let shared = matches!(
            self.sidebar_tab,
            SidebarTab::Sessions | SidebarTab::History | SidebarTab::Files | SidebarTab::Search
        );
        v_flex()
            .size_full()
            .relative()
            .when(!shared, |el| el.pb_2())
            .text_color(cx.theme().sidebar_foreground)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .debug_selector(|| "sidebar-body".into())
                    .child(content),
            )
            .children(shared.then(|| self.render_foot(cx)))
            .children(shared.then(|| {
                // On the title row's right end (`side_title` leaves it room).
                h_flex()
                    .absolute()
                    .top_0()
                    .right(px(8.))
                    .h(px(TOP_ROW))
                    .items_center()
                    .child(
                        Button::new("sidebar-hide")
                            .ghost()
                            .w(px(30.))
                            .h(px(30.))
                            .icon(Icon::new(Lucide::PanelLeft).size(px(16.)))
                            .tooltip("Hide Sidebar")
                            .accessibility_label("Hide Sidebar")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_sidebar(&ToggleSidebar, window, cx)
                            })),
                    )
            }))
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
    }

    /// The activity bar: one icon per panel, the sessions' badge counting those that need the
    /// user, then Extensions and Settings at the foot.
    pub(crate) fn render_rail(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let panels = self.ext_host.read(cx).rail_panels();
        let needs_you = (self.visible_sessions())
            .filter(|s| place(s.read(cx)) == Bucket::Needs)
            .count();
        let ring = theme.ring;
        let boreal = aurora::boreal(cx);
        let (idle, selected, accent) = (aurora::tinta_2(cx), aurora::tinta(cx), aurora::ceu(cx));
        let (fill, hover) = (theme.list_active, theme.list_hover);
        let item = |id: ElementId, label: SharedString, on: bool, mark: AnyElement| {
            // The selection's fill fades in under the glyph; with "Reduce motion" it just is.
            let selection = on.then(|| {
                // Over the focus ring's transparent border too: the fill is the item's whole box.
                let fill = (div().absolute())
                    .top(px(-1.))
                    .right(px(-1.))
                    .bottom(px(-1.))
                    .left(px(-1.))
                    .rounded(px(8.))
                    .bg(fill);
                match crate::motion::reduced() {
                    true => fill.into_any_element(),
                    false => fill
                        .with_animation(
                            (id.clone(), "selected"),
                            Animation::new(crate::motion::FADE).with_easing(ease_out_quint()),
                            |el, t| el.opacity(0.05 + 0.95 * t),
                        )
                        .into_any_element(),
                }
            });
            div()
                .id(id)
                .relative()
                .flex_none()
                .w_full()
                .h(px(50.))
                .rounded(px(8.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .cursor_pointer()
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .text_size(fonts::ui(cx, 11.))
                .aria_label(label.clone())
                .focus_visible(move |el| el.border_color(ring))
                // Focusable, and Enter or Space clicks it.
                .tab_index(0)
                .tooltip({
                    let label = label.clone();
                    move |window, cx| Tooltip::new(label.clone()).build(window, cx)
                })
                .map(|el| match on {
                    true => el.text_color(selected).font_weight(FontWeight::SEMIBOLD),
                    false => el.text_color(idle).hover(move |el| el.bg(hover)),
                })
                .children(selection)
                .child(div().text_color(if on { accent } else { idle }).child(mark))
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(fonts::ui(cx, 11.))
                        .child(label),
                )
        };
        let icon = |name: Lucide| Icon::new(name).size(px(20.));
        let tab_item = |tab: SidebarTab, id: ElementId, label: SharedString, body: AnyElement| {
            // History is the Sessions panel's other side.
            let on = !self.sidebar_hidden
                && !self.extensions_open
                && (self.sidebar_tab == tab
                    || (tab == SidebarTab::Sessions && self.sidebar_tab == SidebarTab::History));
            item(id, label, on, body)
                .role(Role::Tab)
                .aria_selected(on)
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    // As in VS Code: the selected tab's icon hides the sidebar, or shows it.
                    // A double click's second click shows it again.
                    let selected = this.sidebar_tab == tab && !this.extensions_open;
                    // A wide panel's icon goes back to the sessions it hides.
                    if selected && event.click_count() == 1 && this.wide_shown(cx) {
                        this.show_tab(SidebarTab::Sessions, cx);
                    } else if selected && (event.click_count() == 1 || this.sidebar_hidden) {
                        this.toggle_sidebar(&ToggleSidebar, window, cx);
                    } else {
                        this.show_tab(tab, cx);
                    }
                    if tab == SidebarTab::Search && !this.sidebar_hidden {
                        let focus = this.search.read(cx).query_focus(cx);
                        window.focus(&focus, cx);
                    }
                    // A double click on Sessions starts a new session.
                    if tab == SidebarTab::Sessions && event.click_count() > 1 {
                        this.new_session(&NewSession, window, cx);
                    }
                }))
                // Registers the id so tests can find and click it (a Button does it itself).
                .test_support()
        };
        let built_in = TABS
            .into_iter()
            // History is the Sessions panel's Open | History switch, not a rail item.
            .filter(|(tab, ..)| *tab != SidebarTab::History)
            .map(|(tab, key, id, label, name)| {
                // On the right, Agents is the inspector: its item shows or collapses it.
                if tab == SidebarTab::Agents && self.agents_right {
                    // Not selected: the sidebar's own view stays the selection.
                    let el = item(
                        id.into(),
                        label.into(),
                        false,
                        icon(name).into_any_element(),
                    )
                    .role(Role::Button)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.toggle_agents(&ToggleAgents, window, cx)
                    }))
                    .test_support();
                    return (key.to_string(), el.into_any_element());
                }
                let mut el = tab_item(tab, id.into(), label.into(), icon(name).into_any_element());
                if tab == SidebarTab::Sessions && needs_you > 0 {
                    let count = needs_you.to_string();
                    el = el.child(
                        div()
                            .id("sessions-badge")
                            .aria_label(count.clone())
                            .absolute()
                            .top(px(2.))
                            .right(px(9.))
                            .min_w(px(15.))
                            .h(px(15.))
                            .px(px(4.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(aurora::brasa(cx))
                            .text_color(aurora::on_boreal(cx))
                            .text_size(fonts::ui(cx, 10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(count)
                            .test_support(),
                    );
                }
                (key.to_string(), el.into_any_element())
            });
        // A sidebar panel is a tab; a main panel's button opens its pane, or focuses it, and is
        // shown selected while the pane is on screen. Its icon, else the title's initials.
        let extension = panels.iter().enumerate().map(|(ix, p)| {
            let title = p.title.clone();
            let on = match p.main() {
                true => (self.panes.iter())
                    .any(|pane| matches!(pane, Pane::Extension(v) if *v == p.view)),
                false => {
                    !self.sidebar_hidden
                        && self.sidebar_tab == SidebarTab::Panel(p.view.entity_id())
                }
            };
            let mark = match &p.icon {
                Some(PanelIcon::Lucide(name)) => icon(*name).into_any_element(),
                Some(PanelIcon::Svg(path)) => svg()
                    .external_path(path.clone())
                    .size(px(20.))
                    .text_color(if on { accent } else { idle })
                    .into_any_element(),
                None => div()
                    .id(("panel-initials", ix))
                    .test_support()
                    .size(px(20.))
                    .rounded(px(6.))
                    .border(px(1.5))
                    .border_color(if on { accent } else { idle })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(fonts::ui(cx, 11.))
                    .child(initials(&title))
                    .into_any_element(),
            };
            if !p.main() {
                let tab = SidebarTab::Panel(p.view.entity_id());
                let el = tab_item(tab, ("tab-panel", ix).into(), title.into(), mark);
                return (p.key(), el.into_any_element());
            }
            let view = p.view.clone();
            let el = item(("tab-panel", ix).into(), title.into(), on, mark)
                .role(Role::Button)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_panel(view.clone(), true, window, cx)
                }))
                .test_support();
            (p.key(), el.into_any_element())
        });
        let mut icons: HashMap<String, AnyElement> = built_in.chain(extension).collect();
        let entries: Vec<HideEntry> = (TABS.iter().skip(1))
            .filter(|(tab, ..)| *tab != SidebarTab::History)
            .map(|(_, key, _, label, _)| HideEntry {
                key: key.to_string(),
                label: (*label).into(),
                group: None,
            })
            .chain(panels.iter().map(|p| HideEntry {
                key: p.key(),
                label: p.title.clone().into(),
                group: Some(p.ext_name.clone()),
            }))
            .collect();
        let order = self.rail_keys(cx);
        let icons: Vec<(bool, AnyElement)> = (order.clone().into_iter())
            .filter(|key| key == "wai.sessions" || self.shown(key))
            .filter_map(|key| {
                let label = (entries.iter().find(|e| e.key == key))
                    .map_or_else(|| "Sessions".into(), |e| e.label.clone());
                let (drag, target) = (
                    RailDrag {
                        key: key.clone(),
                        label,
                    },
                    key.clone(),
                );
                let (over, order) = (key.clone(), order.clone());
                let el = icons.remove(&key)?;
                let extension = !key.starts_with("wai.");
                // The icon's border is the drop line, in the colour a drop zone's is: the bottom
                // one when dragged down, as the icon takes the target's place.
                Some((
                    extension,
                    div()
                        .id(SharedString::from(format!("rail-{key}")))
                        .flex_none()
                        .border_t_2()
                        .border_b_2()
                        // The borders take no room: the icons sit where they did.
                        .my(px(-2.))
                        .border_color(gpui_kit::transparent_black())
                        .on_drag(drag, |drag, offset, _, cx| {
                            cx.new(|_| Preview(drag.label.clone(), offset))
                        })
                        .drag_over(move |style, drag: &RailDrag, _, _| {
                            let at = |k: &str| order.iter().position(|o| o == k);
                            let line = boreal.alpha(0.45);
                            match (at(&drag.key), at(&over)) {
                                (Some(from), Some(to)) if from < to => {
                                    style.border_color(line).border_t_0().pt(px(2.))
                                }
                                (Some(from), Some(to)) if from > to => {
                                    style.border_color(line).border_b_0().pb(px(2.))
                                }
                                _ => style,
                            }
                        })
                        .on_drop(cx.listener(move |this, drag: &RailDrag, _, cx| {
                            this.move_rail(&drag.key, &target, cx)
                        }))
                        .child(el)
                        .into_any_element(),
                ))
            })
            .collect();
        // A hairline between the built-in items and the pinned extensions.
        let rule = aurora::borda_forte(cx);
        let mut icons_with_rule: Vec<AnyElement> = Vec::new();
        let (mut built_in_seen, mut ruled) = (false, false);
        for (extension, el) in icons {
            if extension && built_in_seen && !ruled {
                ruled = true;
                icons_with_rule.push(
                    div()
                        .id("rail-sep")
                        .flex_none()
                        .h(px(1.))
                        .mx(px(12.))
                        .my(px(4.))
                        .bg(rule)
                        .into_any_element(),
                );
            }
            built_in_seen |= !extension;
            icons_with_rule.push(el);
        }
        let icons = icons_with_rule;
        let (hidden, workspace) = (self.hidden_items.clone(), cx.entity().downgrade());
        let extensions_open = self.extensions_open;
        let foot = |id: &'static str, label: &'static str, name: Lucide, open: Option<Section>| {
            item(
                id.into(),
                label.into(),
                open.is_none() && extensions_open,
                icon(name).into_any_element(),
            )
            .role(Role::Button)
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| match open {
                    Some(section) => this.open_settings(section, None, window, cx),
                    None => {
                        this.show_extensions(window, cx);
                    }
                }),
            )
            .test_support()
        };
        // More: the same pin/hide menu as the rail's context menu, from a click; it looks like
        // the other items.
        let more = {
            let (entries, hidden, workspace) = (entries.clone(), hidden.clone(), workspace.clone());
            Button::new("rail-more")
                .ghost()
                .w_full()
                .h(px(50.))
                .p_0()
                .rounded(px(8.))
                .accessibility_label("More")
                .tooltip("More")
                .child(
                    v_flex()
                        .items_center()
                        .gap(px(2.))
                        .text_color(aurora::tinta_2(cx))
                        .text_size(fonts::ui(cx, 11.))
                        .child(icon(Lucide::Ellipsis))
                        .child(div().whitespace_nowrap().child("More")),
                )
                .dropdown_menu(move |menu, _, _| {
                    hide_menu(menu, &entries, &hidden, workspace.clone())
                })
        };
        // Whether the sidebar's content sits beside it: then a hairline divides the two.
        let divided = !self.sidebar_hidden || !self.main_shown(cx);
        v_flex()
            .id("rail")
            .debug_selector(|| "rail".into())
            .flex_none()
            .w(px(RAIL_WIDTH))
            .h_full()
            .px(px(8.))
            .pb(px(8.))
            .gap(px(2.))
            .when(divided, |el| {
                el.border_r_1().border_color(aurora::borda(cx))
            })
            // The gap below it is the top row's own.
            .child(div().mb(px(-2.)).child(rail_top(window)))
            .children(icons)
            .child(more)
            .child(div().flex_1())
            .child(foot(
                "sidebar-extensions",
                "Extensions",
                Lucide::Blocks,
                None,
            ))
            .child(foot(
                "topbar-settings",
                "Settings",
                Lucide::Settings,
                Some(Section::Ai),
            ))
            .test_support()
            .context_menu(move |menu, _, _| hide_menu(menu, &entries, &hidden, workspace.clone()))
    }

    /// The key of `tab`'s rail icon (`Sessions` included).
    pub(crate) fn tab_key(&self, tab: SidebarTab, cx: &App) -> Option<String> {
        match tab {
            SidebarTab::Panel(id) => (self.ext_host.read(cx).panels().iter())
                .find(|p| p.view.entity_id() == id)
                .map(|p| p.key()),
            _ => (TABS.iter())
                .find(|(t, ..)| *t == tab)
                .map(|(_, key, ..)| key.to_string()),
        }
    }

    /// The Sessions panel (the mockup's `.side-head` and `.side-scroll`): its title row and the
    /// Open | History switch, the filter while ⌘K opened it or it holds text, then the sections
    /// Needs You, Working, Active, Snoozed, Done and Drafts (sessions outside any work area or
    /// group, and those a group lets go while they are Snoozed or Done), then Work Areas and
    /// Groups with the rows they hold. A row keeps its index in `sessions`, whichever
    /// section draws it. With text in the filter only matching titles show, and a folded section
    /// or group holding one shows expanded without changing its own folded state.
    fn render_sessions(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let filter = self.filter(cx);
        let filtering = !filter.is_empty();
        let shown = |session: &Entity<ChatSession>| shows(&filter, session_title(session.read(cx)));
        // A group lists its Active members; a Snoozed or Done one leaves it for its own section
        // (a session in a work area stays in its area).
        let members = |group: Option<usize>| {
            (self.sessions.iter().enumerate()).filter(move |(_, session)| {
                let id = &session.read(cx).id;
                let parked = matches!(place(session.read(cx)), Bucket::Snoozed | Bucket::Done);
                !self.is_hidden(session)
                    && match group {
                        Some(_) => self.group_of(id) == group && !parked,
                        None => {
                            self.area_of(id).is_none() && (parked || self.group_of(id).is_none())
                        }
                    }
            })
        };
        let drafts: Vec<_> = (self.drafts.iter().enumerate())
            .filter(|(_, draft)| shows(&filter, &draft_title(draft, cx)))
            .collect();
        // Sessions outside any group or area, by lifecycle then status (each keeps its own
        // order, Snoozed by wake time), then Drafts.
        let mut by_state: [Vec<_>; 5] = Default::default();
        for (ix, session) in members(None).filter(|(_, session)| shown(session)) {
            by_state[place(session.read(cx)) as usize].push((ix, session));
        }
        by_state[Bucket::Snoozed as usize].sort_by_key(|(_, s)| match s.read(cx).model.lifecycle {
            Lifecycle::Snoozed { until, .. } => until,
            _ => i64::MAX,
        });
        // A starting draft that waits on a question sits in Needs You, like a session.
        let (asking, drafts): (Vec<_>, Vec<_>) = drafts.into_iter().partition(|(_, draft)| {
            (draft.read(cx).starting.as_ref())
                .is_some_and(|chat| *chat.read(cx).status() == TurnState::NeedsYou)
        });
        let mut matched = !asking.is_empty()
            || !drafts.is_empty()
            || by_state.iter().any(|rows| !rows.is_empty());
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
        let needs = |ix: usize| place(self.sessions[ix].read(cx)) == Bucket::Needs;
        let nested = nest(&list, opener, needs);
        let mut ungrouped: Vec<AnyElement> = Vec::new();
        let states = [
            ("needs", "sec-needs", "Needs You"),
            ("working", "sec-working", "Working"),
            ("active", "sec-active", "Active"),
            ("snoozed", "sec-snoozed", "Snoozed"),
            ("done", "sec-done", "Done"),
        ];
        for (sessions, (key, id, label)) in nested.iter().zip(states) {
            let asking = if key == "needs" { &asking[..] } else { &[] };
            if !sessions.is_empty() || !asking.is_empty() {
                let rows = || {
                    let open = self.session_lines(key, sessions, false, cx);
                    let waiting = (asking.iter())
                        .map(|(ix, d)| self.draft_row(*ix, d, cx).into_any_element());
                    open.into_iter().chain(waiting).collect()
                };
                let (count, first) = (section_count(sessions, asking.len()), ungrouped.is_empty());
                ungrouped.push(self.section(key, id, label, Some(count), rows, first, cx));
            }
        }
        if !drafts.is_empty() {
            let rows = || {
                (drafts.iter())
                    .map(|(ix, draft)| self.draft_row(*ix, draft, cx).into_any_element())
                    .collect()
            };
            let (count, first) = (Some(drafts.len()), ungrouped.is_empty());
            ungrouped.push(self.section("drafts", "sec-drafts", "Drafts", count, rows, first, cx));
        }
        let mut areas = Vec::new();
        for (ax, area) in self.work_areas.iter().enumerate() {
            let ids = self.area_now(ax, cx).panes;
            let all: Vec<_> = (ids.iter())
                .filter_map(|id| {
                    self.sessions
                        .iter()
                        .enumerate()
                        .find(|(_, s)| s.read(cx).id == *id)
                })
                .collect();
            let hits: Vec<_> = all.iter().filter(|(_, session)| shown(session)).collect();
            if filtering && hits.is_empty() {
                continue;
            }
            matched = true;
            let on = self.shown_area == Some(ax);
            let needs = (all.iter())
                .filter(|(_, s)| matches!(s.read(cx).status(), TurnState::NeedsYou))
                .count();
            let collapsed = area.collapsed && !filtering;
            let header = self.work_area_row(ax, area, all.len(), on, needs, collapsed, cx);
            areas.push(header.into_any_element());
            if !collapsed {
                let rows: Vec<_> = hits.iter().map(|(ix, _)| NestedRow::root(*ix)).collect();
                areas.extend(self.session_lines(&format!("area-{ax}"), &rows, true, cx));
            }
        }
        for (gx, group) in self.groups.iter().enumerate() {
            let all: Vec<_> = members(Some(gx)).collect();
            let hits: Vec<_> = all.iter().filter(|(_, session)| shown(session)).collect();
            if filtering && hits.is_empty() {
                continue;
            }
            matched = true;
            let needs = (all.iter())
                .filter(|(_, s)| matches!(s.read(cx).status(), TurnState::NeedsYou))
                .count();
            let collapsed = group.collapsed && !filtering;
            let header = self.group_header(gx, group, all.len(), needs, collapsed, cx);
            areas.push(header.into_any_element());
            if !collapsed {
                let list: Vec<_> = hits.iter().map(|(ix, _)| (*ix, Bucket::Active)).collect();
                let [_, _, rows, ..] = nest(&list, opener, |_| false);
                areas.extend(self.session_lines(&format!("group-{gx}"), &rows, true, cx));
            }
        }
        let no_match = filtering && !matched;
        let areas = (!areas.is_empty()).then(|| {
            self.section(
                "areas",
                "sec-areas",
                "Work Areas and Groups",
                None,
                || areas,
                ungrouped.is_empty(),
                cx,
            )
        });
        v_flex()
            .size_full()
            .child(side_title("Sessions", cx))
            .child(self.segmented(false, cx))
            .children((self.filter_open || filtering).then(|| self.filter_field(cx)))
            .children(no_match.then(|| no_match_hint(cx)))
            .child(
                // Sized to its rows; then it scrolls.
                v_flex()
                    .id("open-list")
                    .min_h_0()
                    .overflow_y_scroll()
                    // The 1 px border below is the drop line's room.
                    .px(px(7.))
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
                    .children(areas),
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

    /// A foldable section of the Sessions panel (the mockup's `.sec`): its header, then `rows`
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
            .when(!first, |el| el.mt(px(12.)))
            .child(
                section_header(id, label, count, folded, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.fold(key, cx)))
                    .test_support(),
            )
            .when(!folded, |el| el.children(rows()))
            .into_any_element()
    }

    /// Folds section `key`, or unfolds it; not while the filter has text.
    fn fold(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.filtering(cx) {
            return;
        }
        if !self.folded.remove(key) {
            self.folded.insert(key.to_string());
        }
        self.save_state(cx);
        cx.notify();
    }

    /// The panel foot every sidebar view shares (the mockup's `.side-foot`): New Session, its
    /// templates, and the menu of what the Sessions panel's title used to hold.
    fn render_foot(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let workspace = cx.entity().downgrade();
        let more = Button::new("sidebar-more")
            .ghost()
            .small()
            .icon(Lucide::Ellipsis)
            .tooltip("New Group, Collapse All")
            .accessibility_label("More: New Group, Collapse All")
            .dropdown_menu(move |menu, _, _| {
                let (group, area, collapse) =
                    (workspace.clone(), workspace.clone(), workspace.clone());
                menu.item(
                    PopupMenuItem::new("New Group").on_click(move |_, window, cx| {
                        group
                            .update(cx, |w, cx| {
                                w.show_tab(SidebarTab::Sessions, cx);
                                w.new_group(None, window, cx)
                            })
                            .ok();
                    }),
                )
                .item(
                    PopupMenuItem::new("New Work Area").on_click(move |_, window, cx| {
                        area.update(cx, |w, cx| {
                            w.show_tab(SidebarTab::Sessions, cx);
                            w.new_work_area(window, cx)
                        })
                        .ok();
                    }),
                )
                .item(
                    PopupMenuItem::new("Collapse All").on_click(move |_, _, cx| {
                        collapse
                            .update(cx, |w, cx| {
                                for group in &mut w.groups {
                                    group.collapsed = true;
                                }
                                for area in &mut w.work_areas {
                                    area.collapsed = true;
                                }
                                w.save_state(cx);
                                cx.notify();
                            })
                            .ok();
                    }),
                )
            });
        h_flex()
            .flex_none()
            .items_center()
            .p(px(8.))
            .gap(px(2.))
            .border_t_1()
            .border_color(aurora::borda(cx))
            .child(
                Button::new("sessions-new")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Plus).text_color(aurora::ceu(cx)))
                    .label("New Session")
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(aurora::tinta(cx))
                    .tooltip("New Session")
                    .on_click(
                        cx.listener(|this, _, window, cx| {
                            this.new_session(&NewSession, window, cx)
                        }),
                    ),
            )
            .children(self.templates_menu(cx))
            .child(div().flex_1())
            .child(more)
    }

    /// "New from template", while there are templates (an extension's too): the sessions foot's
    /// menu button.
    fn templates_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let templates = self.all_templates(cx);
        if templates.is_empty() {
            return None;
        }
        // One line each.
        let names: Vec<_> = (templates.iter())
            .map(|t| wai_ext::panel::clamp(&t.name, crate::palette::TITLE_CHARS))
            .collect();
        let workspace = cx.entity().downgrade();
        let menu = Button::new("sidebar-templates")
            .ghost()
            .small()
            .icon(Lucide::LayoutTemplate)
            .tooltip("New from template")
            .accessibility_label("New from template")
            .dropdown_menu(move |menu, _, _| {
                names.iter().enumerate().fold(menu, |menu, (ix, name)| {
                    let workspace = workspace.clone();
                    menu.item(
                        PopupMenuItem::new(name.clone()).on_click(move |_, window, cx| {
                            workspace
                                .update(cx, |w, cx| w.start_template(ix, window, cx))
                                .ok();
                        }),
                    )
                })
            });
        Some(
            div()
                .debug_selector(|| "sidebar-templates".into())
                .child(menu),
        )
    }

    /// The Open | History switch under a panel's title: a capsule track, the shown side raised.
    fn segmented(&self, history: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        // The selected side is the raised sheet (`paper-3`) on the capsule track.
        let (track, raised) = (aurora::vidro(cx), aurora::noite_2(cx));
        let (on, off, ring) = (aurora::tinta(cx), aurora::nevoa(cx), cx.theme().ring);
        let side = |id: &'static str, label: &'static str, tab: SidebarTab, shown: bool| {
            div()
                .id(id)
                .flex_1()
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .cursor_pointer()
                .text_size(fonts::ui(cx, 12.))
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(shown)
                .focus_visible(move |el| el.border_color(ring))
                // Focusable, and Enter or Space clicks it.
                .tab_index(0)
                .map(|el| match shown {
                    true => el
                        .bg(raised)
                        .text_color(on)
                        .font_weight(FontWeight::SEMIBOLD),
                    false => el.text_color(off),
                })
                .child(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show_tab(tab, cx)))
                .test_support()
        };
        h_flex()
            .flex_none()
            .ml(px(16.))
            .mr(px(8.))
            .mb(px(8.))
            .p(px(2.))
            .gap(px(2.))
            .rounded_full()
            .bg(track)
            .child(side("seg-open", "Open", SidebarTab::Sessions, !history))
            .child(side("seg-history", "History", SidebarTab::History, history))
    }

    /// The filter field the Sessions and History panels share (the mockup's `.field`).
    fn filter_field(&self, cx: &App) -> impl IntoElement + use<> {
        let faint = faint(cx);
        let kbd = div()
            .px(px(4.))
            .rounded(px(5.))
            .border_1()
            .border_color(cx.theme().border)
            .text_size(fonts::ui(cx, 11.))
            .text_color(faint)
            .child(FILTER_KEY);
        h_flex()
            .id("sessions-filter")
            .mx(px(8.))
            .mb(px(8.))
            .h(px(28.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(8.))
            .bg(aurora::vidro(cx))
            .border_1()
            .border_color(aurora::borda_forte(cx))
            .child(
                Icon::new(Lucide::ListFilter)
                    .size(px(14.))
                    .text_color(aurora::nevoa(cx)),
            )
            .child(
                Input::new(&self.sessions_filter)
                    .appearance(false)
                    .small()
                    .flex_1(),
            )
            .child(kbd)
            .test_support()
    }

    /// The Sessions filter's text, lowercased: rows show when their title holds it.
    fn filter(&self, cx: &App) -> String {
        self.sessions_filter.read(cx).value().to_lowercase()
    }

    /// The filter has text: the sections and groups show unfolded, and their toggles wait.
    fn filtering(&self, cx: &App) -> bool {
        !self.sessions_filter.read(cx).value().is_empty()
    }

    /// The History rows the filter leaves.
    fn listed_history(&self, cx: &App) -> Vec<&SessionSummary> {
        let filter = self.filter(cx);
        let mut rows = self.history_rows();
        rows.retain(|row| shows(&filter, history_title(row)));
        rows
    }

    /// ⌘K: shows the Sessions panel with the caret in its filter.
    pub(crate) fn filter_sessions(
        &mut self,
        _: &FilterSessions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_settings(window, cx);
        self.show_tab(SidebarTab::Sessions, cx);
        self.filter_open = true;
        self.sessions_filter
            .update(cx, |input, cx| input.focus(window, cx));
    }

    /// The group holding session `id`.
    fn group_of(&self, id: &str) -> Option<usize> {
        let holds = |group: &SessionGroup| group.sessions.iter().any(|s| s == id);
        self.groups.iter().position(holds)
    }

    /// Takes session `id` out of its group and its work area.
    pub(crate) fn ungroup(&mut self, id: &str) {
        for group in &mut self.groups {
            group.sessions.retain(|s| s != id);
        }
        for area in &mut self.work_areas {
            area.panes.retain(|s| s != id);
        }
    }

    /// An open session dropped on group `to`'s header joins it; dropped on the ungrouped rows
    /// (`None`), it leaves its group.
    fn group_session(
        &mut self,
        dragged: &DraggedSession,
        to: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if let Dragged::Open(session) = &dragged.source {
            let id = session.read(cx).id.clone();
            self.move_to_group(&id, to, cx);
        }
    }

    /// An open session dropped on `target`'s row takes its place and joins its group: from above
    /// it lands after it, from below before it. The Agents cards and the saved state follow.
    fn reorder(
        &mut self,
        dragged: &DraggedSession,
        target: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Dragged::Open(session) = &dragged.source else {
            return;
        };
        if let Some(area) = self.area_of(&target.read(cx).id) {
            self.add_to_area(area, session, window, cx);
            return;
        }
        let at = |s: &Entity<ChatSession>| self.sessions.iter().position(|x| x == s);
        let (Some(from), Some(to)) = (at(session), at(target)) else {
            return;
        };
        if from == to {
            return;
        }
        let moved = self.sessions.remove(from);
        self.sessions.insert(to, moved);
        self.sync_agents(cx);
        let (id, group) = (
            session.read(cx).id.clone(),
            self.group_of(&target.read(cx).id),
        );
        self.move_to_group(&id, group, cx);
    }

    /// Session `id` joins group `to`, leaving the one it was in; `None` only takes it out.
    fn move_to_group(&mut self, id: &str, to: Option<usize>, cx: &mut Context<Self>) {
        self.ungroup(id);
        if let Some(group) = to.and_then(|ix| self.groups.get_mut(ix)) {
            group.sessions.push(id.to_string());
        }
        self.save_state(cx);
        cx.notify();
    }

    /// A group named "New group" at the end of the list, holding session `with` if given, its
    /// name being typed.
    fn new_group(&mut self, with: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = with {
            self.ungroup(id);
        }
        self.groups.push(SessionGroup {
            name: "New group".into(),
            collapsed: false,
            sessions: with.map(str::to_string).into_iter().collect(),
            color: (self.groups.len() % GROUP_COLORS.len()) as u8,
        });
        self.save_state(cx);
        self.rename(Renamed::Group(self.groups.len() - 1), window, cx);
    }

    /// Deletes group `ix`; its sessions stay open, in no group.
    fn delete_group(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.renaming = None;
        self.groups.remove(ix);
        self.save_state(cx);
        cx.notify();
    }

    /// A work area named "New work area" at the end of the list, its name being typed. It stays
    /// hidden until clicked.
    fn new_work_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.work_areas.push(WorkArea {
            name: "New work area".into(),
            ..Default::default()
        });
        self.save_state(cx);
        self.rename(Renamed::Area(self.work_areas.len() - 1), window, cx);
    }

    /// Deletes work area `ix`; its sessions stay open, back in the Open list. Panes stay as they are.
    fn delete_work_area(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.renaming = None;
        self.shown_area = match self.shown_area {
            Some(shown) if shown == ix => None,
            Some(shown) if shown > ix => Some(shown - 1),
            other => other,
        };
        self.work_areas.remove(ix);
        self.save_state(cx);
        cx.notify();
    }

    /// Turns a session's title or a group's name into an input holding it: Enter, or the focus
    /// leaving, renames; Esc does not.
    fn rename(&mut self, what: Renamed, window: &mut Window, cx: &mut Context<Self>) {
        let value = match &what {
            Renamed::Session(session) => {
                let title = session.read(cx).model.named_title();
                title.unwrap_or_default().to_string()
            }
            Renamed::Group(ix) => self.groups[*ix].name.clone(),
            Renamed::Area(ix) => self.work_areas[*ix].name.clone(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.end_rename(true, window, cx),
            InputEvent::Blur => this.commit_rename(cx),
            _ => {}
        });
        self.renaming = Some((what, input, events));
        cx.notify();
    }

    /// Enter (`commit`) or Esc in the input: the focus goes back to the focused pane.
    fn end_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        match commit {
            true => self.commit_rename(cx),
            false => self.renaming = None,
        }
        self.focus_pane(self.focused_pane, window, cx);
    }

    /// A session takes the typed name; an empty one, or the agent's title unchanged, gives it
    /// the agent's title back. A group keeps its name when the typed one is empty.
    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some((what, input, _)) = self.renaming.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        match what {
            Renamed::Session(session) => session.update(cx, |s, cx| {
                let new = !name.is_empty() && s.model.title.as_ref() != Some(&name);
                s.rename(new.then_some(name), cx)
            }),
            Renamed::Group(ix) => {
                if let Some(group) = self.groups.get_mut(ix).filter(|_| !name.is_empty()) {
                    group.name = name;
                }
            }
            Renamed::Area(ix) => {
                if let Some(area) = self.work_areas.get_mut(ix).filter(|_| !name.is_empty()) {
                    area.name = name;
                }
            }
        }
        self.save_state(cx);
        cx.notify();
    }

    /// The input of `what` while it is renamed.
    fn renaming(&self, what: &Renamed) -> Option<Input> {
        let (renamed, input, _) = self.renaming.as_ref()?;
        (renamed == what).then(|| Input::new(input).xsmall().flex_1())
    }

    /// A group's header (the mockup's `.grp`): its chevron, swatch, name and session count, and
    /// while collapsed an amber `● N` for those that need you; its menu renames or deletes it. An
    /// open session dropped on it joins the group.
    fn group_header(
        &self,
        ix: usize,
        group: &SessionGroup,
        count: usize,
        needs: usize,
        collapsed: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let chevron = match collapsed {
            true => IconName::ChevronRight,
            false => IconName::ChevronDown,
        };
        let input = self.renaming(&Renamed::Group(ix));
        let name = group.name.clone();
        let swatch = GROUP_COLORS[group.color as usize % GROUP_COLORS.len()](cx);
        let (faint, warn) = (faint(cx), theme.warning);
        let workspace = cx.entity().downgrade();
        h_flex()
            .id(("group-row", ix))
            .w_full()
            .h(px(28.))
            .pl(px(2.))
            .pr(px(8.))
            .gap(px(2.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .child(
                Button::new(("group-toggle", ix))
                    .ghost()
                    .xsmall()
                    .icon(chevron)
                    .accessibility_label(match collapsed {
                        true => "Expand group",
                        false => "Collapse group",
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.filtering(cx) {
                            return;
                        }
                        this.groups[ix].collapsed = !this.groups[ix].collapsed;
                        this.save_state(cx);
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .id(("group", ix))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(4.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .aria_label(format!("{name}, {count}"))
                    .drag_over(light)
                    .on_drop(cx.listener(move |this, dragged: &DraggedSession, _, cx| {
                        this.group_session(dragged, Some(ix), cx)
                    }))
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_rename(false, window, cx)
                    }))
                    .child(Icon::new(Lucide::Folder).size(px(14.)).text_color(swatch))
                    .map(|el| match input {
                        Some(input) => el.child(input),
                        None => el
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(faint)
                                    .child(count.to_string()),
                            )
                            .children((collapsed && needs > 0).then(|| {
                                let text = format!("● {needs}");
                                div()
                                    .id(("group-needs", ix))
                                    .flex_none()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(warn)
                                    .aria_label(text.clone())
                                    .child(text)
                                    .test_support()
                            }))
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                if event.click_count() > 1 {
                                    this.rename(Renamed::Group(ix), window, cx)
                                }
                            })),
                    })
                    // Registers the id so tests can find it and drop on it.
                    .test_support(),
            )
            .context_menu(move |menu, _, _| {
                let (rename, delete) = (workspace.clone(), workspace.clone());
                menu.item(
                    PopupMenuItem::new("Rename group").on_click(move |_, window, cx| {
                        rename
                            .update(cx, |w, cx| w.rename(Renamed::Group(ix), window, cx))
                            .ok();
                    }),
                )
                .item(
                    PopupMenuItem::new("Delete group").on_click(move |_, _, cx| {
                        delete.update(cx, |w, cx| w.delete_group(ix, cx)).ok();
                    }),
                )
            })
    }

    /// A work area's row, built like `group_header`: its chevron, then `▥`, its name and session
    /// count, and while hidden an amber `● N` for those that need you. A click shows the area, a
    /// double click renames it; an open session dropped on it joins it.
    #[allow(clippy::too_many_arguments)]
    fn work_area_row(
        &self,
        ix: usize,
        area: &WorkArea,
        count: usize,
        shown: bool,
        needs: usize,
        collapsed: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let chevron = match collapsed {
            true => IconName::ChevronRight,
            false => IconName::ChevronDown,
        };
        let input = self.renaming(&Renamed::Area(ix));
        let name = area.name.clone();
        let (faint, warn) = (faint(cx), cx.theme().warning);
        let workspace = cx.entity().downgrade();
        h_flex()
            .id(("work-area-row", ix))
            .w_full()
            .h(px(28.))
            .pl(px(2.))
            .pr(px(8.))
            .gap(px(2.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .child(
                Button::new(("work-area-toggle", ix))
                    .ghost()
                    .xsmall()
                    .icon(chevron)
                    .accessibility_label(match collapsed {
                        true => "Expand work area",
                        false => "Collapse work area",
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.filtering(cx) {
                            return;
                        }
                        this.work_areas[ix].collapsed = !this.work_areas[ix].collapsed;
                        this.save_state(cx);
                        cx.notify();
                    })),
            )
            .child(
                aurora::tab(shown, cx)
                    .id(("work-area", ix))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(4.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .aria_label(format!("{name}, {count}"))
                    .aria_selected(shown)
                    .drag_over(light)
                    .on_drop(
                        cx.listener(move |this, dragged: &DraggedSession, window, cx| {
                            if let Dragged::Open(session) = &dragged.source {
                                this.add_to_area(ix, session, window, cx);
                            }
                        }),
                    )
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_rename(false, window, cx)
                    }))
                    .child(
                        Icon::new(Lucide::LayoutPanelLeft)
                            .size(px(14.))
                            .text_color(aurora::ceu(cx)),
                    )
                    .map(|el| match input {
                        Some(input) => el.child(input),
                        None => el
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(faint)
                                    .child(count.to_string()),
                            )
                            .children((!shown && needs > 0).then(|| {
                                let text = format!("● {needs}");
                                div()
                                    .id(("work-area-needs", ix))
                                    .flex_none()
                                    .text_size(fonts::ui(cx, 11.))
                                    .text_color(warn)
                                    .aria_label(text.clone())
                                    .child(text)
                                    .test_support()
                            }))
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                match event.click_count() {
                                    1 => this.show_area(ix, None, window, cx),
                                    _ => this.rename(Renamed::Area(ix), window, cx),
                                }
                            })),
                    })
                    .test_support(),
            )
            .context_menu(move |menu, _, _| {
                let (rename, delete) = (workspace.clone(), workspace.clone());
                menu.item(
                    PopupMenuItem::new("Rename work area").on_click(move |_, window, cx| {
                        rename
                            .update(cx, |w, cx| w.rename(Renamed::Area(ix), window, cx))
                            .ok();
                    }),
                )
                .item(
                    PopupMenuItem::new("Delete work area").on_click(move |_, _, cx| {
                        delete.update(cx, |w, cx| w.delete_work_area(ix, cx)).ok();
                    }),
                )
            })
    }

    /// The History panel: its title and switch, the shared filter, the All projects row, then
    /// the agent's sessions the filter leaves by day (each day foldable), lazily, or the hint to
    /// choose an AI.
    fn render_history(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        // Every row the filter leaves brings its day's header.
        let entries = self.history_entries(cx);
        let all = h_flex().px(px(16.)).pb(px(8.)).child(
            Switch::new("all-projects")
                .xsmall()
                .label("All projects")
                .checked(self.all_projects)
                .on_click(cx.listener(|this, all: &bool, _, cx| {
                    this.all_projects = *all;
                    cx.notify();
                })),
        );
        v_flex()
            .size_full()
            .child(side_title("Sessions", cx))
            .child(self.segmented(true, cx))
            .child(self.filter_field(cx))
            .child(all)
            .children((self.filtering(cx) && entries.is_empty()).then(|| no_match_hint(cx)))
            .map(|el| match self.default_agent() {
                None => el.child(
                    div()
                        .id("history-hint")
                        .p_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Choose an AI in Settings to see its history.")
                        .test_support(),
                ),
                // Only the visible rows render: an agent can hold thousands of sessions.
                Some(_) => el.child(
                    uniform_list(
                        "history",
                        entries.len(),
                        cx.processor(move |this, range: Range<usize>, _, cx| {
                            let rows = this.listed_history(cx);
                            range
                                .map(|ix| match &entries[ix] {
                                    HistoryEntry::Day { key, label, count } => {
                                        this.day_header(key, label, *count, cx).into_any_element()
                                    }
                                    HistoryEntry::Row(ix) => {
                                        this.history_row(*ix, rows[*ix], cx).into_any_element()
                                    }
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .px(px(8.)),
                ),
            })
    }

    /// The history list's cells: each day's header (`Today`, `Yesterday`, `Last Week`, `Earlier`)
    /// with its count, then its rows unless folded. A row's number is its place in
    /// `listed_history`.
    fn history_entries(&self, cx: &App) -> Vec<HistoryEntry> {
        let (rows, now) = (self.listed_history(cx), Utc::now());
        let unfolded = self.filtering(cx);
        let day = |row: &SessionSummary| {
            let days = (row.updated_at.as_deref())
                .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                .map(|at| (now - at.to_utc()).num_days());
            match days {
                Some(..1) => ("h-today", "Today"),
                Some(1) => ("h-yesterday", "Yesterday"),
                Some(2..=7) => ("h-week", "Last Week"),
                _ => ("h-earlier", "Earlier"),
            }
        };
        let mut entries: Vec<HistoryEntry> = Vec::new();
        let (mut last, mut header) = (None, 0);
        for (ix, row) in rows.iter().enumerate() {
            let (key, label) = day(row);
            if last != Some(key) {
                (last, header) = (Some(key), entries.len());
                entries.push(HistoryEntry::Day {
                    key,
                    label,
                    count: 0,
                });
            }
            if let HistoryEntry::Day { count, .. } = &mut entries[header] {
                *count += 1;
            }
            if unfolded || !self.folded.contains(key) {
                entries.push(HistoryEntry::Row(ix));
            }
        }
        entries
    }

    /// A day's header cell: as tall as a row, the header at its foot, so the list stays uniform.
    fn day_header(
        &self,
        key: &'static str,
        label: &'static str,
        count: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let folded = self.folded.contains(key) && !self.filtering(cx);
        v_flex().h(px(44.)).justify_end().pb(px(2.)).child(
            section_header(key, label, Some(count), folded, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.fold(key, cx)))
                .test_support(),
        )
    }

    /// An open session's row (the mockup's `.r2`): the status dot, its title and how long it has
    /// been in its state (a turn: since it started), then what it does; Open to the side and ×
    /// show on hover. A group's rows sit further in, and a child's `row` further still, with the
    /// lines that join it to its opener.
    /// A section's lines: its sessions' rows, each followed by its nested sessions and then by its
    /// subagent rows while the session shows them. Planned once per `key` until the workspace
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
                let lines = Rc::new(self.plan_lines(rows, cx));
                let entry = (rows.to_vec(), lines.clone());
                self.lines.lines.borrow_mut().insert(key.to_string(), entry);
                lines
            }
        };
        let (workspace, epoch) = (cx.weak_entity(), self.lines.epoch.get());
        let slot = |line: &Line| {
            let session = match line {
                Line::Session(row) => self.sessions.get(row.ix).cloned(),
                _ => None,
            };
            RowSlot {
                id: format!("line-{key}-{}", line.name()).into(),
                workspace: workspace.clone(),
                line: line.clone(),
                grouped,
                epoch,
                session,
            }
            .into_any_element()
        };
        lines.iter().map(slot).collect()
    }

    /// The lines of a section, in the order they are drawn.
    fn plan_lines(&self, rows: &[NestedRow], cx: &Context<Self>) -> Vec<Line> {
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
                Entry::Session(row) => out.push(Line::Session(row)),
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
    fn line_element(&self, line: &Line, grouped: bool, cx: &Context<Self>) -> AnyElement {
        // A row view can repaint before the workspace re-plans a session that just left.
        let ix = match line {
            Line::Session(row) => row.ix,
            Line::Sub { parent, .. } | Line::Fold { parent, .. } => parent.ix,
        };
        if ix >= self.sessions.len() {
            return div().into_any_element();
        }
        match line {
            Line::Session(row) => {
                let session = &self.sessions[row.ix];
                self.open_row(session, grouped, row, cx).into_any_element()
            }
            Line::Sub {
                key,
                parent,
                id,
                last,
            } => {
                let session = &self.sessions[parent.ix];
                let row = self.subagent_row(*key, parent, *last, session, id, grouped, cx);
                row.unwrap_or_else(|| div().into_any_element())
            }
            Line::Fold {
                key,
                parent,
                n,
                last,
            } => {
                let session = &self.sessions[parent.ix];
                self.fold_row(*key, parent, *last, *n, session, grouped, cx)
            }
        }
    }

    /// The row that folds a session's idle subagents: a dim ring, "<N> idle" and a chevron; a click
    /// shows or hides the idle rows, and the session remembers it.
    #[allow(clippy::too_many_arguments)]
    fn fold_row(
        &self,
        key: usize,
        parent: &NestedRow,
        last: bool,
        n: usize,
        session: &Entity<ChatSession>,
        grouped: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let open = session.read(cx).idle_open;
        let row = child_geometry(key, parent, last);
        let lines = lines_of(&SUBAGENT_LINES, key, &row, cx);
        let name = format!("{} {n} idle subagents", if open { "Hide" } else { "Show" });
        let chevron = match open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        };
        let session = session.clone();
        aurora::tab(false, cx)
            .id(("sub-fold", key))
            .relative()
            .h(px(SUB_ROW_HEIGHT))
            .px(px(8.))
            .pl(px(8. + NEST_STEP * row.depth as f32))
            .ml(px(if grouped { 16. } else { 0. }))
            .gap(px(8.))
            .rounded(px(8.))
            .text_size(fonts::ui(cx, 12.))
            .children(lines)
            .child(
                SubGlyph::Fold
                    .draw(key, &self.spinning, cx)
                    .id(("sub-fold-glyph", key))
                    .test_support(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(aurora::nevoa(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{n} idle")),
            )
            .child(
                div()
                    .id(("sub-fold-chevron", key))
                    .flex_none()
                    .child(
                        Icon::new(chevron)
                            .size(px(12.))
                            .text_color(aurora::nevoa(cx)),
                    )
                    .test_support(),
            )
            .aria_label(name)
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                session.update(cx, |s, cx| {
                    let (subs, idle) = (s.subagents_open, !s.idle_open);
                    s.set_rows_open(subs, idle, cx)
                });
                cx.notify();
            }))
            .test_support()
            .into_any_element()
    }

    /// The chip at the right of a session row that has subagent rows: a dot for the most urgent
    /// one and "+N" while they are hidden, then the chevron that shows or hides them.
    fn child_chip(
        &self,
        session: &Entity<ChatSession>,
        ix: usize,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let s = session.read(cx);
        let n = child_count(&s.model);
        if n == 0 {
            return None;
        }
        let open = s.subagents_open;
        let dot = chip_dot(&s.model, cx.background_executor().now()).filter(|_| !open);
        let dot = dot.map(|state| {
            let (name, color) = match state {
                SubagentState::NeedsYou => ("Needs you", aurora::brasa(cx)),
                _ => ("Running", aurora::ceu(cx)),
            };
            div()
                .id(("open-dot", ix))
                .flex_none()
                .size(px(6.))
                .rounded_full()
                .bg(color)
                .aria_label(name)
                .test_support()
        });
        let count = (!open).then(|| {
            div()
                .id(("open-more", ix))
                .aria_label(format!("+{n}"))
                .child(format!("+{n}"))
                .test_support()
        });
        let chevron = match open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        };
        let name = format!(
            "{} {n} subagent{}",
            if open { "Hide" } else { "Show" },
            if n == 1 { "" } else { "s" }
        );
        let session = session.clone();
        Some(
            h_flex()
                .id(("open-chip", ix))
                .flex_none()
                .items_center()
                .gap(px(4.))
                .px(px(4.))
                .rounded(px(4.))
                .text_size(fonts::ui(cx, 11.))
                .text_color(aurora::nevoa(cx))
                .hover(|el| el.bg(cx.theme().list_hover))
                .aria_label(name)
                .child(
                    div()
                        .id(("open-chevron", ix))
                        .flex_none()
                        .child(Icon::new(chevron).size(px(12.)))
                        .test_support(),
                )
                .children(dot)
                .children(count)
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    session.update(cx, |s, cx| {
                        let (subs, idle) = (!s.subagents_open, s.idle_open);
                        s.set_rows_open(subs, idle, cx)
                    });
                    cx.notify();
                }))
                .test_support(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    /// A subagent's row under its session's: the state's glyph, its title and detail, its age; the
    /// lines join it to the session at 22 px a step.
    fn subagent_row(
        &self,
        key: usize,
        parent: &NestedRow,
        last: bool,
        session: &Entity<ChatSession>,
        id: &str,
        grouped: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let s = session.read(cx);
        let sub = s.model.subagents.iter().find(|a| a.id == id)?;
        let line = s.sub_lines.get(id)?.clone();
        let idle = sub.idle(cx.background_executor().now(), IDLE_AFTER);
        let kind = SubGlyph::of(sub.state, idle);
        let (name, glyph) = (kind.name(), kind.draw(key, &self.spinning, cx));
        let row = child_geometry(key, parent, last);
        let lines = lines_of(&SUBAGENT_LINES, key, &row, cx);
        let focus = line.read(cx).focus.clone();
        let (open, menu_session, id) = (session.clone(), session.clone(), id.to_string());
        let (menu_id, workspace) = (id.clone(), cx.entity().downgrade());
        let build: MenuBuild = Rc::new(move |menu, window, cx| {
            let Some(w) = workspace.upgrade() else {
                return menu;
            };
            track_menu(None, cx);
            Workspace::subagent_menu(menu, &w, &menu_session, &menu_id, window, cx)
        });
        let (keyed, shown) = (build.clone(), line.clone());
        Some(
            aurora::tab(false, cx)
                .id(("sub-row", key))
                .role(Role::Button)
                // Focusable, and Enter or Space clicks it.
                .tab_index(0)
                .relative()
                .h(px(SUB_ROW_HEIGHT))
                .px(px(8.))
                .pl(px(8. + NEST_STEP * row.depth as f32))
                .ml(px(if grouped { 16. } else { 0. }))
                .gap(px(8.))
                .rounded(px(8.))
                .text_size(fonts::ui(cx, 12.))
                .children(lines)
                .child(
                    glyph
                        .id(("sub-glyph", key))
                        .aria_label(name)
                        .aria_description(name)
                        .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
                        .test_support(),
                )
                .child(line)
                .aria_label(sub.title.clone())
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_subagent(&open, &id, window, cx)
                }))
                .test_support()
                .track_focus(&focus)
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "f10" && event.keystroke.modifiers.shift {
                        cx.stop_propagation();
                        let build = keyed.clone();
                        shown.update(cx, |line, cx| line.open_menu(build, window, cx));
                    }
                })
                .context_menu(move |menu, window, cx| build(menu, window, cx))
                .into_any_element(),
        )
    }

    fn open_row(
        &self,
        session: &Entity<ChatSession>,
        grouped: bool,
        row: &NestedRow,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let ix = row.ix + if row.again { AGAIN } else { 0 };
        let started_by = (row.opener)
            .map(|o| format!("Started by {}", session_title(self.sessions[o].read(cx))));
        let lines = nest_lines(ix, row, cx);
        let theme = cx.theme();
        let s = session.read(cx);
        let status = detail(&s.model, s.changed_files().len());
        let glyph = match s.in_terminal() {
            true => (terminal_glyph(cx).id(("open-terminal", ix)))
                .aria_label("In the terminal")
                .test_support()
                .into_any_element(),
            false => {
                let (name, glyph) = row_glyph(&status, s.status(), &self.spinning, cx);
                (glyph.id(("open-glyph", ix)))
                    .aria_label(name)
                    .test_support()
                    .into_any_element()
            }
        };
        let agent = s.agent.clone();
        let row_pr = s.pr.as_ref().map(crate::pr::row);
        let title = session_title(s).to_string();
        // ponytail: repainted by the sessions' own ticks, so an idle row's time moves only when
        // something else repaints; a 1 s timer while any row shows a time if that matters.
        let age = s.since.map(|since| match s.status() {
            TurnState::Working | TurnState::NeedsYou => {
                clock_age(s.turn_started().unwrap_or(since).elapsed())
            }
            _ => short_age(since.elapsed()),
        });
        let detail = line_two(("open-detail", ix), pr_line(&status, s.pr.as_ref()), cx);
        // Review keeps the row of the session it reviews marked while it has the focus.
        let active = match &self.panes[self.focused_pane] {
            Pane::Review(review) => review.read(cx).session() == Some(session),
            pane => pane.session() == Some(session),
        };
        let outlined = cx
            .try_global::<OpenMenu>()
            .is_some_and(|m| m.row == Some(session.entity_id()));
        let (open, side, end) = (session.clone(), session.clone(), session.clone());
        let menu_session = session.clone();
        let workspace = cx.entity().downgrade();
        let input = self.renaming(&Renamed::Session(session.clone()));
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::Open(session.clone()),
        };
        let (over, target) = (session.clone(), session.clone());
        let fg = theme.foreground;
        let renamed = input.is_some();
        let browser = self.browsers.contains_key(&session.entity_id()).then(|| {
            div()
                .id(("open-browser", ix))
                .flex_none()
                .aria_label("Has a browser")
                .child(
                    Icon::new(Lucide::Globe)
                        .size(px(12.))
                        .text_color(theme.muted_foreground),
                )
        });
        let line_one = h_flex()
            .gap(px(4.))
            .map(|el| match input {
                Some(input) => el.child(input),
                None => el.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(fonts::ui(cx, 13.))
                        .line_height(px(18.))
                        .text_color(fg)
                        .font_weight(title_weight(&status))
                        .child(title.clone()),
                ),
            })
            .children(browser);
        let age = age.map(|age| {
            div()
                .id(("open-age", ix))
                .aria_label(age.clone())
                .child(age)
                .test_support()
        });
        let meta = meta(age, agent, ("open-agent", ix), row_pr, cx);
        let chip = (!row.again)
            .then(|| self.child_chip(session, ix, cx))
            .flatten();
        two_line_row(active, grouped, cx)
            .pl(px(8. + NEST_STEP * row.depth as f32))
            .children(lines)
            .id(("open-row", ix))
            // Another open row dropped here takes this one's place.
            .drag_over(
                move |style, dragged: &DraggedSession, _, cx| match &dragged.source {
                    Dragged::Open(s) if *s != over => aurora::drop_target(style, cx),
                    _ => style,
                },
            )
            .on_drop(
                cx.listener(move |this, dragged: &DraggedSession, window, cx| {
                    this.reorder(dragged, &target, window, cx)
                }),
            )
            .child(
                h_flex()
                    .id(("open", ix))
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .child(glyph)
                    .child(v_flex().flex_1().min_w_0().child(line_one).child(detail))
                    .children(chip)
                    .child(meta)
                    .when_some(started_by, |el, text| {
                        el.aria_description(text.clone())
                            .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
                    })
                    .aria_label(title)
                    .aria_selected(active)
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_rename(false, window, cx)
                    }))
                    // A second click renames.
                    .when(!renamed, |el| {
                        el.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            match event.click_count() {
                                1 => this.show(open.clone(), false, window, cx),
                                _ => this.rename(Renamed::Session(open.clone()), window, cx),
                            }
                        }))
                        .on_drag(dragged, DraggedSession::preview)
                    })
                    // Registers the id so tests can find and drag it.
                    .test_support(),
            )
            .child(
                hover_chip()
                    .when(self.panes.len() < MAX_PANES, |el| {
                        el.child(side_button(("open-side", ix)).on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.show(side.clone(), true, window, cx)
                            },
                        )))
                    })
                    .child(
                        chip_button(("open-close", ix), IconName::Close, "Archive").on_click(
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_session(&end, window, cx)
                            }),
                        ),
                    ),
            )
            .when(outlined, |row| row.child(menu_outline(ix, cx)))
            .test_support()
            .context_menu(move |menu, window, cx| {
                let Some(w) = workspace.upgrade() else {
                    return menu;
                };
                track_menu(Some(menu_session.entity_id()), cx);
                Workspace::session_menu(menu, &w, &menu_session, window, cx)
            })
    }

    /// A click on a subagent's row: its session shows (unless a pane already has it) and the
    /// drawer opens on the subagent.
    fn open_subagent(
        &mut self,
        session: &Entity<ChatSession>,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.panes.iter().any(|p| p.session() == Some(session)) {
            self.show(session.clone(), false, window, cx);
        }
        let id = id.to_string();
        session.update(cx, |s, cx| s.open_drawer(Some(id), cx));
    }

    /// A subagent row's menu: Open, and the session's own menu under Session.
    fn subagent_menu(
        menu: PopupMenu,
        workspace: &Entity<Self>,
        session: &Entity<ChatSession>,
        id: &str,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let (open, id) = (session.clone(), id.to_string());
        let (w, session) = (workspace.clone(), session.clone());
        menu.item(item(workspace, "Open", move |w, window, cx| {
            w.open_subagent(&open, &id, window, cx)
        }))
        .submenu_with_icon(None, "Session", window, cx, move |menu, window, cx| {
            Workspace::session_menu(menu, &w, &session, window, cx)
        })
    }

    /// A draft's row: a pencil in a ring, "New session" and `Not started` (once it sends, its session's
    /// dot and line); × discards it.
    fn draft_row(
        &self,
        ix: usize,
        draft: &Entity<DraftView>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let active = self.panes[self.focused_pane].draft() == Some(draft);
        let (open, end) = (draft.clone(), draft.clone());
        let starting = draft.read(cx).starting.as_ref().map(|chat| chat.read(cx));
        let title = draft_title(draft, cx);
        let glyph = match starting {
            Some(s) => status_glyph(s.status(), s.model.done, &self.spinning, cx),
            None => draft_glyph(cx),
        };
        let line = match starting {
            Some(s) => line_two(
                ("draft-detail", ix),
                detail(&s.model, s.changed_files().len()),
                cx,
            ),
            None => line_two(("draft-detail", ix), Detail::Draft, cx),
        };
        let title_color = match starting {
            Some(_) => theme.foreground,
            None => theme.muted_foreground,
        };
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::Draft(draft.clone()),
        };
        let agent = draft.read(cx).agent.clone();
        two_line_row(active, false, cx)
            .id(("draft-row", ix))
            .child(
                h_flex()
                    .id(("draft", ix))
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .child(glyph)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(fonts::ui(cx, 13.))
                                    .line_height(px(18.))
                                    .text_color(title_color)
                                    .child(title.clone()),
                            )
                            .child(line),
                    )
                    .child(meta(None::<Div>, agent, ("draft-agent", ix), None, cx))
                    .aria_label(title)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_draft(open.clone(), window, cx)
                    }))
                    .on_drag(dragged, DraggedSession::preview)
                    // Registers the id so tests can find and drag it.
                    .test_support(),
            )
            .child(hover_chip().child(
                chip_button(("draft-close", ix), IconName::Close, "Discard draft").on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_draft(&end, window, cx)
                    }),
                ),
            ))
    }

    /// An open session's menu: snooze, done and archive, then rename, fork, and moving it between
    /// groups.
    fn session_menu(
        menu: PopupMenu,
        workspace: &Entity<Self>,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let this = workspace.read(cx);
        let (names, can_fork_here) = (
            this.groups
                .iter()
                .map(|g| g.name.clone())
                .collect::<Vec<_>>(),
            this.can_fork(&session.read(cx).agent, cx),
        );
        let current = this.group_of(&session.read(cx).id);
        let s = session.read(cx);
        let (lifecycle, waiting, can_done) = (
            s.model.lifecycle,
            matches!(s.model.state, TurnState::NeedsYou),
            Workspace::can_be_done(s),
        );
        let (agent, id, cwd) = (s.agent.clone(), s.id.clone(), s.cwd.clone());
        let agent_id = agent.clone();
        let title = s.model.shown_title().map(str::to_string);
        let renamed = session.clone();
        let menu = if waiting {
            menu.item(
                PopupMenuItem::new("Snooze")
                    .icon(Lucide::Clock)
                    .disabled(true),
            )
        } else {
            let (workspace, session) = (workspace.clone(), session.clone());
            menu.submenu_with_icon(
                Some(Lucide::Clock.into()),
                "Snooze",
                window,
                cx,
                move |menu, _, cx| snooze_menu(menu, &workspace, &session, now(), cx),
            )
        };
        let menu = menu
            .when(matches!(lifecycle, Lifecycle::Snoozed { .. }), |menu| {
                let session = session.clone();
                menu.item(item(workspace, "Wake Now", move |w, _, cx| {
                    w.wake(&session, cx)
                }))
            })
            .item({
                let session = session.clone();
                let done = matches!(lifecycle, Lifecycle::Done);
                item(
                    workspace,
                    if done {
                        "Mark as Active"
                    } else {
                        "Mark as Done"
                    },
                    move |w, window, cx| {
                        if done {
                            w.wake(&session, cx)
                        } else {
                            w.mark_done(&session, window, cx)
                        }
                    },
                )
                .icon(Lucide::CircleCheck)
                .disabled(!done && !can_done)
                .action(Box::new(ToggleDone))
            })
            .item({
                let session = session.clone();
                item(workspace, "Archive", move |w, window, cx| {
                    w.close_session(&session, window, cx)
                })
                .icon(Lucide::Archive)
            })
            .separator()
            .item({
                let session = session.clone();
                item(workspace, "Open to the Side", move |w, window, cx| {
                    w.show(session.clone(), true, window, cx)
                })
                .icon(Lucide::PanelRight)
            })
            .item(
                item(workspace, "Rename…", move |w, window, cx| {
                    w.rename(Renamed::Session(renamed.clone()), window, cx)
                })
                .icon(Lucide::Pencil),
            )
            .when(can_fork_here, |menu| {
                let (id, cwd) = (id.clone(), cwd.clone());
                menu.item(
                    item(workspace, "Fork", move |w, window, cx| {
                        let (agent, id, title) = (agent.clone(), id.clone(), title.clone());
                        w.fork(agent, id, title, cwd.clone(), window, cx)
                    })
                    .icon(Lucide::GitFork),
                )
            })
            .when(agent_id == "claude", |menu| {
                let session = session.clone();
                menu.item(
                    item(workspace, "Continue in terminal", move |w, window, cx| {
                        w.continue_in_terminal(&session, window, cx)
                    })
                    .icon(Lucide::SquareTerminal),
                )
            })
            .separator();
        let menu = names
            .iter()
            .enumerate()
            .filter(|(ix, _)| Some(*ix) != current)
            .fold(menu, |menu, (ix, name)| {
                let id = id.clone();
                let label = format!("Move to {name}");
                menu.item(
                    item(workspace, label, move |w, _, cx| {
                        w.move_to_group(&id, Some(ix), cx)
                    })
                    .icon(Lucide::FolderInput),
                )
            });
        let new = id.clone();
        menu.item(
            item(
                workspace,
                "New group with this session",
                move |w, window, cx| w.new_group(Some(&new), window, cx),
            )
            .icon(Lucide::FolderPlus),
        )
        .when(current.is_some(), |menu| {
            menu.item(
                item(workspace, "Remove from group", move |w, _, cx| {
                    w.move_to_group(&id, None, cx)
                })
                .icon(Lucide::FolderMinus),
            )
        })
    }

    /// A History row (the mockup's `.r1`): ↺, the title and how long ago it was updated; Open to
    /// the side shows on hover.
    fn history_row(
        &self,
        ix: usize,
        summary: &SessionSummary,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let title = history_title(summary).to_string();
        let date = (summary.updated_at.as_deref()).and_then(|at| relative_date(at, Utc::now()));
        let (open, side, source) = (summary.clone(), summary.clone(), summary.clone());
        let workspace = cx.entity().downgrade();
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::History(summary.clone()),
        };
        let forkable = self
            .default_agent()
            .is_some_and(|agent| self.can_fork(&agent, cx));
        let elsewhere = self.elsewhere.contains(&summary.id)
            && self.session("claude", &summary.id, cx).is_none();
        let agent = self.default_agent().unwrap_or_default();
        let glyph = match elsewhere {
            true => ring_glyph(cx).child(
                Icon::new(Lucide::AppWindow)
                    .size(px(11.))
                    .text_color(aurora::nevoa(cx)),
            ),
            false => ring_glyph(cx).child(
                Icon::new(Lucide::Clock)
                    .size(px(11.))
                    .text_color(aurora::nevoa(cx)),
            ),
        };
        let line = match elsewhere {
            true => div()
                .id(("history-elsewhere", ix))
                .aria_label("Open elsewhere")
                .child("Open elsewhere")
                .test_support()
                .into_any_element(),
            false => div()
                .child(
                    (summary.cwd.file_name())
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                )
                .into_any_element(),
        };
        two_line_row(false, false, cx)
            .id(("history-row", ix))
            // A list's row is laid out on its own: without a width it takes its title's.
            .w_full()
            .h(px(44.))
            .child(
                h_flex()
                    .id(("history", ix))
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .aria_label(title.clone())
                    .child(glyph)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(fonts::ui(cx, 13.))
                                    .line_height(px(18.))
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(fonts::ui(cx, 11.))
                                    .line_height(px(15.))
                                    .text_color(aurora::nevoa(cx))
                                    .child(line),
                            ),
                    )
                    .child(meta(date, agent, ("history-agent", ix), None, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.resume(&open, false, window, cx)
                    }))
                    .on_drag(dragged, DraggedSession::preview)
                    // Registers the id so tests can find and drag it.
                    .test_support(),
            )
            .when(self.panes.len() < MAX_PANES, |el| {
                el.child(
                    hover_chip().child(side_button(("history-side", ix)).on_click(cx.listener(
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.resume(&side, true, window, cx)
                        },
                    ))),
                )
            })
            .context_menu(move |menu, _, _| {
                let (workspace, source) = (workspace.clone(), source.clone());
                menu.when(forkable, |menu| {
                    menu.item(PopupMenuItem::new("Fork").on_click(move |_, window, cx| {
                        let (id, title, cwd) =
                            (source.id.clone(), source.title.clone(), source.cwd.clone());
                        workspace
                            .update(cx, |w, cx| {
                                let Some(agent) = w.default_agent() else {
                                    return;
                                };
                                w.fork(agent, id, title, cwd, window, cx)
                            })
                            .ok();
                    }))
                })
            })
    }
}

/// A panel's title row (the mockup's `.ptitle`); the caller appends its buttons. GPUI has no
/// letter spacing, so the mockup's 0.07 em tracking is left out.
pub(crate) fn panel_title(label: &str, cx: &App) -> Div {
    h_flex()
        .items_center()
        .gap_1()
        .h(px(TOP_ROW))
        .flex_none()
        .pl(px(16.))
        .pr(px(8.))
        .text_size(fonts::ui(cx, 15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(aurora::tinta(cx))
        .child(div().flex_1().child(label.to_string()))
}

/// A sidebar view's title row: `panel_title` with room at the right for the Hide Sidebar button.
pub(crate) fn side_title(label: &str, cx: &App) -> Div {
    panel_title(label, cx).pr(px(46.))
}

/// The rail's width, its divider included.
pub(crate) const RAIL_WIDTH: f32 = 72.;

/// The height of the window's top row: the rail's gap for the traffic lights, the sidebar's
/// header and the toolbar share it.
pub(crate) const TOP_ROW: f32 = 44.;

/// The rail's first row: on macOS the traffic lights sit over it, and it moves the window.
/// Off macOS (and in full screen) there are no traffic lights, and the native title bar owns the
/// window controls, so only the top inset stays.
fn rail_top(window: &Window) -> impl IntoElement + use<> {
    if !cfg!(target_os = "macos") || window.is_fullscreen() {
        return div().h(px(8.)).into_any_element();
    }
    TitleBar::new()
        .pl_0()
        .h(px(TOP_ROW))
        .bg(gpui_kit::transparent_black())
        .into_any_element()
}

/// The line a filter that matches nothing shows.
fn no_match_hint(cx: &App) -> impl IntoElement + use<> {
    div()
        .id("sessions-no-match")
        .px(px(8.))
        .py(px(4.))
        .text_size(fonts::ui(cx, 11.))
        .text_color(faint(cx))
        .aria_label("No sessions match")
        .child("No sessions match")
        .test_support()
}

/// Faint text: counts, times, the filter's key (the mockup's `--dim`).
fn faint(cx: &App) -> Hsla {
    aurora::nevoa_2(cx)
}

/// A Sessions section's header (the mockup's `.sec-head`): chevron and name at the left, `count`
/// at the right, 12 px 600 muted; the caller's click folds it.
fn section_header(
    id: &'static str,
    name: &str,
    count: Option<usize>,
    folded: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (muted, ring) = (aurora::nevoa(cx), theme.ring);
    let chevron = match folded {
        true => IconName::ChevronRight,
        false => IconName::ChevronDown,
    };
    let label = match count {
        Some(count) => format!("{name} {count}"),
        None => name.to_string(),
    };
    h_flex()
        .id(id)
        .w_full()
        .min_w_0()
        .gap(px(4.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(8.))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .cursor_pointer()
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(muted)
        .role(Role::Button)
        .aria_label(label)
        .aria_expanded(!folded)
        .focus_visible(move |el| el.border_color(ring))
        // Focusable, and Enter or Space clicks it.
        .tab_index(0)
        .child(Icon::new(chevron).size(px(11.)).text_color(muted))
        .child(div().min_w_0().truncate().child(name.to_string()))
        .child(div().flex_1())
        .children(count.map(|count| {
            div()
                .flex_none()
                .font_weight(FontWeight::NORMAL)
                .child(count.to_string())
        }))
}

/// A session's state as a glyph (the mockup's `.st`, 18 px): a spinner while it works, a hand on
/// an orange disc while it needs the user, a check on a green one when done, a cross on a red
/// one when it failed, a bare ring when it has not run.
pub(crate) fn status_glyph(
    state: &TurnState,
    done: bool,
    spinning: &Entity<Spinning>,
    cx: &App,
) -> Div {
    let disc = |fill, name| disc_glyph(fill, name, cx);
    match state {
        TurnState::Working => glyph_box().child(spinning.clone()),
        TurnState::NeedsYou => disc(aurora::brasa(cx), Lucide::Hand),
        TurnState::Error(_) => disc(aurora::erro(cx), Lucide::X),
        TurnState::Idle if done => disc(aurora::ok(cx), Lucide::Check),
        TurnState::Idle => ring_glyph(cx),
    }
}

/// A session row's glyph and its name: the lifecycle and the turn's outcome first (a clock when
/// Snoozed, an outlined check when Done, a document when a plan is written, a filled check when
/// finished), else the turn's state.
pub(crate) fn row_glyph(
    detail: &Detail,
    state: &TurnState,
    spinning: &Entity<Spinning>,
    cx: &App,
) -> (&'static str, Div) {
    let mark = |name, color| Icon::new(name).size(px(11.)).text_color(color);
    match detail {
        Detail::Until(_) => (
            "Snoozed",
            glyph_box().child(
                Icon::new(Lucide::Clock)
                    .size(px(16.))
                    .text_color(aurora::nevoa(cx)),
            ),
        ),
        Detail::MarkedDone => (
            "Done",
            glyph_box().child(
                Icon::new(Lucide::CircleCheck)
                    .size(px(16.))
                    .text_color(aurora::ok(cx)),
            ),
        ),
        Detail::Question { .. } => (
            "Question",
            disc_glyph(aurora::brasa(cx), Lucide::MessageCircleQuestionMark, cx),
        ),
        Detail::PlanWritten => (
            "Plan written",
            ring_glyph(cx).child(mark(Lucide::FileText, aurora::nevoa(cx))),
        ),
        Detail::Finished(_) => (
            "Finished",
            status_glyph(&TurnState::Idle, true, spinning, cx),
        ),
        _ => {
            let name = match state {
                TurnState::Working => "Working",
                TurnState::NeedsYou => "Needs you",
                TurnState::Error(_) => "Error",
                TurnState::Idle => "Idle",
            };
            (name, status_glyph(state, false, spinning, cx))
        }
    }
}

/// Only a row waiting on an approval or a question has a semibold title.
pub(crate) fn title_weight(detail: &Detail) -> FontWeight {
    match detail {
        Detail::Edit { .. } | Detail::Approval { .. } | Detail::Question { .. } => {
            FontWeight::SEMIBOLD
        }
        _ => FontWeight::NORMAL,
    }
}

/// What a subagent row's glyph draws: the one mapping from state to glyph, colour role and
/// opacity, used by the subagent rows and the fold row alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SubGlyph {
    /// The spinner in the running colour.
    Spinner,
    /// The hand on the signal colour.
    Hand,
    /// A ring with a dot at its centre.
    Idle,
    /// The fold row's: the idle ring, muted.
    Fold,
}

impl SubGlyph {
    pub(crate) fn of(state: SubagentState, idle: bool) -> Self {
        match state {
            SubagentState::NeedsYou => Self::Hand,
            _ if idle => Self::Idle,
            _ => Self::Spinner,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Spinner => "Running",
            Self::Hand => "Needs you",
            Self::Idle | Self::Fold => "Idle",
        }
    }

    pub(crate) fn opacity(self) -> f32 {
        match self {
            Self::Fold => IDLE_GLYPH_OPACITY,
            _ => 1.,
        }
    }

    /// The palette role that colours it: the spinner, the disc or the ring.
    pub(crate) fn tone(self, cx: &App) -> Hsla {
        match self {
            Self::Spinner => aurora::ceu(cx),
            Self::Hand => aurora::brasa(cx),
            Self::Idle | Self::Fold => aurora::borda_forte(cx),
        }
    }

    pub(crate) fn draw(self, key: usize, spinning: &Entity<Spinning>, cx: &App) -> Div {
        let mark = |id: &'static str| div().id((id, key)).test_support();
        match self {
            Self::Spinner => glyph_box().child(mark("sub-glyph-spinner").child(spinning.clone())),
            Self::Hand => disc_glyph(self.tone(cx), Lucide::Hand, cx),
            Self::Idle | Self::Fold => glyph_box()
                .border_1()
                .border_color(self.tone(cx))
                .opacity(self.opacity())
                .child(
                    mark("sub-glyph-dot")
                        .size(px(7.))
                        .rounded_full()
                        .bg(aurora::nevoa(cx)),
                ),
        }
    }
}

/// A status glyph's mark on a `fill` disc.
pub(crate) fn disc_glyph(fill: Hsla, name: Lucide, cx: &App) -> Div {
    let mark = Icon::new(name)
        .size(px(11.))
        .text_color(aurora::on_boreal(cx));
    glyph_box().bg(fill).child(mark)
}

/// The working spinner as a view of its own: each frame of its turn redraws only it, not the
/// workspace around it. One serves every glyph; no two of them may share a parent element id.
pub(crate) struct Spinning;

impl Render for Spinning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Spinner::new().xsmall().color(aurora::ceu(cx))
    }
}

/// A draft's glyph: a pencil in a ring.
pub(crate) fn draft_glyph(cx: &App) -> Div {
    ring_glyph(cx).child(
        Icon::new(Lucide::Pencil)
            .size(px(11.))
            .text_color(aurora::nevoa(cx)),
    )
}

/// A session in the terminal's glyph: a terminal in a ring.
pub(crate) fn terminal_glyph(cx: &App) -> Div {
    ring_glyph(cx).child(
        Icon::new(Lucide::SquareTerminal)
            .size(px(11.))
            .text_color(aurora::nevoa(cx)),
    )
}

fn ring_glyph(cx: &App) -> Div {
    glyph_box().border_1().border_color(aurora::borda_forte(cx))
}

pub(crate) fn glyph_box() -> Div {
    div()
        .flex_none()
        .size(px(18.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
}

/// The group the rows' hover chips follow.
const ROW_GROUP: &str = "session-row";

/// A session or draft row (the mockup's `.srow`): 44 px, 8 px corners, 4 × 8 px padding; a
/// group's rows sit 16 px further in.
fn two_line_row(active: bool, grouped: bool, cx: &App) -> Div {
    aurora::tab(active, cx)
        .group(ROW_GROUP)
        .relative()
        .items_center()
        .min_h(px(44.))
        .py(px(4.))
        .px(px(8.))
        .ml(px(if grouped { 16. } else { 0. }))
        .rounded(px(8.))
        .text_size(fonts::ui(cx, 13.))
}

/// A row's buttons (`chip_button`) over its meta column, at its right end and shown while the row
/// is hovered (the mockup's `.hover-actions` in place of `.s-meta`). Transparent otherwise, they
/// stay in place for the screen reader. They lie over the row's own click: each stops it.
fn hover_chip() -> Div {
    h_flex()
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(8.))
        .items_center()
        .gap(px(2.))
}

/// A row's time over its agent, or over its pull request's tag (the mockup's `.s-meta`), hidden
/// while the row's buttons show.
fn meta(
    time: Option<impl IntoElement>,
    agent: String,
    id: (&'static str, usize),
    pr: Option<RowPr>,
    cx: &App,
) -> Div {
    let agent = wai_settings::agent_label(&agent);
    let second = match pr {
        Some(pr) => pr_tag(&pr, id.1, cx).into_any_element(),
        None => div()
            .id(id)
            .aria_label(agent.clone())
            .test_support()
            .max_w_full()
            .truncate()
            .child(agent)
            .into_any_element(),
    };
    v_flex()
        .flex_none()
        .items_end()
        .max_w(px(64.))
        .text_size(fonts::ui(cx, 11.))
        .line_height(px(15.))
        .text_color(aurora::nevoa(cx))
        .group_hover(ROW_GROUP, |style| style.opacity(0.))
        .children(time)
        .child(second)
}

/// The pull-request icon and "#N" (the merge icon once merged), red, green or grey by its tone.
/// The tone is in the id so a test can tell them apart.
fn pr_tag(pr: &RowPr, ix: usize, cx: &App) -> impl IntoElement + use<> {
    let (id, color) = match pr.tone {
        Tone::Red => ("open-pr-red", aurora::erro(cx)),
        Tone::Green => ("open-pr-green", aurora::ok(cx)),
        Tone::Grey => ("open-pr-grey", aurora::nevoa(cx)),
    };
    let icon = match pr.merged_icon {
        true => Lucide::GitMerge,
        false => Lucide::GitPullRequest,
    };
    let said = match pr.merged_icon {
        true => format!("{}, merged", pr.tag),
        false => pr.tag.clone(),
    };
    h_flex()
        .id((id, ix))
        .aria_label(said)
        .test_support()
        .gap(px(2.))
        .px(px(4.))
        .rounded(px(4.))
        .bg(color.opacity(0.12))
        .text_color(color)
        .child(Icon::new(icon).size(px(10.)).text_color(color))
        .child(pr.tag.clone())
}

/// A hover chip's button: invisible until its row is hovered, or the keyboard focuses it.
fn chip_button(id: impl Into<ElementId>, icon: IconName, tip: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(icon)
        .tooltip(tip)
        .accessibility_label(tip)
        .opacity(0.)
        .group_hover(ROW_GROUP, |style| style.opacity(1.))
        .focus_visible(|style| style.opacity(1.))
}

/// A row's second line (11 px, muted; orange while it waits on the user): what the session does.
/// Its accessible name is the whole line.
fn line_two(id: impl Into<ElementId>, detail: Detail, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let hold = matches!(
        detail,
        Detail::Edit { .. } | Detail::Approval { .. } | Detail::Question { .. } | Detail::Setup
    );
    let text = words(&detail).replace('\n', " ");
    h_flex()
        .id(id)
        .gap(px(6.))
        .text_size(fonts::ui(cx, 11.))
        .line_height(px(15.))
        .text_color(match hold {
            true => aurora::brasa_text(cx),
            false => theme.muted_foreground,
        })
        .aria_label(text.clone())
        .child(div().min_w_0().truncate().child(text))
        .test_support()
}

pub(crate) fn session_title(s: &ChatSession) -> &str {
    s.model.shown_title().unwrap_or("New session")
}

pub(crate) fn draft_title(draft: &Entity<DraftView>, cx: &App) -> String {
    let starting = draft.read(cx).starting.as_ref().map(|chat| chat.read(cx));
    let title = starting.and_then(|s| s.model.shown_title());
    title.unwrap_or("New session").to_string()
}

fn history_title(summary: &SessionSummary) -> &str {
    summary.title.as_deref().unwrap_or(&summary.id)
}

/// Whether a row titled `title` shows for the lowercased `filter`; an empty one shows all.
fn shows(filter: &str, title: &str) -> bool {
    filter.is_empty() || title.to_lowercase().contains(filter)
}

pub(crate) fn row(active: bool, cx: &App) -> Div {
    aurora::tab(active, cx)
        .w_full()
        .h(px(ROW_HEIGHT))
        .pl_3()
        .pr_1()
        .gap_1()
        .rounded(px(10.))
        .text_sm()
}

/// A rail icon in the middle of a drag.
struct RailDrag {
    key: String,
    label: SharedString,
}

/// A group's header, or the rows outside any group, while an open session is dragged over it:
/// lit as a pane is.
fn light(
    style: StyleRefinement,
    dragged: &DraggedSession,
    _: &mut Window,
    cx: &mut App,
) -> StyleRefinement {
    match dragged.source {
        Dragged::Open(_) => aurora::drop_target(style, cx),
        _ => style,
    }
}

/// The Snooze presets with their label, the time it shows at the row's end, and whether each
/// still lies ahead at `now`.
fn snooze_presets(
    now: chrono::DateTime<chrono::Local>,
) -> [(Preset, &'static str, Option<&'static str>, bool); 4] {
    [
        (Preset::Hour, "For 1 Hour", None),
        (Preset::Evening, "Until This Evening", Some("18:00")),
        (Preset::Tomorrow, "Until Tomorrow", Some("9:00")),
        (Preset::Monday, "Until Monday", Some("9:00")),
    ]
    .map(|(preset, label, time)| (preset, label, time, preset_until(preset, now).is_some()))
}

/// The wall clock the row menu and the Snooze presets read; a test pins it.
pub(crate) fn now() -> chrono::DateTime<chrono::Local> {
    #[cfg(test)]
    if let Some(at) = tests::CLOCK.with(|c| c.get()) {
        return at;
    }
    chrono::Local::now()
}

/// A preset row: its name at the start, its time in the muted colour at the end. The inner node
/// carries the row's accessible name, as a plain item would.
fn timed_item(name: &'static str, time: Option<&'static str>) -> PopupMenuItem {
    let said = time.map_or(name.to_string(), |t| format!("{name} {t}"));
    PopupMenuItem::element(move |_, cx| {
        h_flex()
            .id(SharedString::from(said.clone()))
            .test_support()
            .role(Role::MenuItem)
            .aria_label(said.clone())
            .flex_1()
            .justify_between()
            .gap_3()
            .child(name)
            .children(time.map(|t| div().text_color(aurora::nevoa(cx)).child(t)))
    })
}

/// "Until Checks Finish": disabled, with `why` as its tooltip, when it cannot apply.
fn until_checks_item(why: Option<&'static str>) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        h_flex()
            .id("Until Checks Finish")
            .test_support()
            .role(Role::MenuItem)
            .aria_label("Until Checks Finish")
            .flex_1()
            .when_some(why, |el, why| {
                el.aria_description(why)
                    .tooltip(move |window, cx| Tooltip::new(why).build(window, cx))
            })
            .child("Until Checks Finish")
    })
}

/// The Snooze submenu: the presets, then Custom… (the banner reuses it).
pub(crate) fn snooze_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    now: chrono::DateTime<chrono::Local>,
    cx: &App,
) -> PopupMenu {
    let why = match &session.read(cx).pr {
        None => Some("Needs a pull request"),
        Some(pr) if !pr.checks.iter().any(|c| c.status == CheckStatus::Running) => {
            Some("No checks running")
        }
        Some(_) => None,
    };
    let menu = snooze_presets(now)
        .into_iter()
        .fold(menu, |menu, (preset, name, time, ahead)| {
            let (session, workspace) = (session.clone(), workspace.downgrade());
            menu.item(
                timed_item(name, time)
                    .on_click(move |_, _, cx| {
                        if let Some(at) = preset_until(preset, self::now()) {
                            workspace
                                .update(cx, |w, cx| w.snooze(&session, at.timestamp(), cx))
                                .ok();
                        }
                    })
                    .disabled(!ahead),
            )
        });
    let menu = {
        let (session, workspace) = (session.clone(), workspace.downgrade());
        menu.item(
            until_checks_item(why)
                .on_click(move |_, _, cx| {
                    workspace
                        .update(cx, |w, cx| w.snooze_until_checks(&session, cx))
                        .ok();
                })
                .disabled(why.is_some()),
        )
        .separator()
    };
    let session = session.clone();
    let workspace = workspace.downgrade();
    menu.item(timed_item("Custom…", None).on_click(move |_, window, cx| {
        workspace
            .update(cx, |w, cx| w.custom_snooze(&session, window, cx))
            .ok();
    }))
}

/// A menu item that runs `f` on the workspace.
fn item(
    workspace: &Entity<Workspace>,
    label: impl Into<SharedString>,
    f: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> PopupMenuItem {
    let workspace = workspace.downgrade();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        workspace.update(cx, |w, cx| f(w, window, cx)).ok();
    })
}

fn side_button(id: impl Into<ElementId>) -> Button {
    chip_button(id, IconName::PanelRightOpen, "Open to the side")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::SidebarTab;
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{
        ElementId, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
        VisualTestContext, point, px, size,
    };
    use wai_agent::{SessionEvent, SessionSummary};
    use wai_settings::{AppState, SessionGroup, Settings, WorkArea};

    use std::time::{Duration, Instant};

    thread_local! {
        pub(super) static CLOCK: std::cell::Cell<Option<chrono::DateTime<chrono::Local>>> =
            const { std::cell::Cell::new(None) };
    }

    /// Pins the clock the menus and words read to Wed 2030-07-17 at `h:m`, local time.
    pub(crate) fn pin_clock(h: u32, m: u32) -> chrono::DateTime<chrono::Local> {
        use chrono::TimeZone as _;
        let at = chrono::Local
            .with_ymd_and_hms(2030, 7, 17, h, m, 0)
            .unwrap();
        CLOCK.with(|c| c.set(Some(at)));
        at
    }

    use super::{
        Detail, TurnState, detail, initials, relative_date, short_age, title_weight, words,
    };
    use crate::agents::RegistryEvent;
    use crate::chat::{ChatModel, ChatSession};
    use crate::lifecycle::{Lifecycle, Preset};
    use crate::workspace::Workspace;
    use crate::workspace::tests::{
        click, drag_to_pane, fake_settings, history_settings, launch, load_history, menu_item,
        open, open_at, question, reveal, start_now, wait_until,
    };
    use wai_agent::{ChoiceKind, PermissionChoice, PermissionRequest};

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

    #[test]
    fn detail_says_what_the_session_does() {
        let mut m = ChatModel::default();
        assert_eq!(detail(&m, 0), Detail::Idle);
        m.done = true;
        assert_eq!(detail(&m, 0), Detail::Finished(0));
        m.state = TurnState::Working;
        assert_eq!(detail(&m, 0), Detail::Doing("Thinking…".into()));
        m.on_permission(PermissionRequest {
            id: 1,
            session: "s".into(),
            tool_call_id: "t".into(),
            title: "Write notes.md".into(),
            diff: None,
            options: vec![PermissionChoice {
                id: "y".into(),
                name: "Yes".into(),
                kind: ChoiceKind::AllowOnce,
            }],
            subagent: None,
        });
        let approval = Detail::Approval {
            who: None,
            title: "Write notes.md".into(),
        };
        assert_eq!(detail(&m, 0), approval);
        assert_eq!(words(&approval), "Wants approval: Write notes.md");
        m.waiting.clear();
        assert_eq!(detail(&m, 0), Detail::Doing("Waiting for you…".into()));
        m.state = TurnState::Error("exit 1".into());
        assert_eq!(detail(&m, 0), Detail::Exited);
    }

    /// History has its own tab: its rows and the "All projects" switch show only there.
    #[gpui_kit::test]
    fn history_has_its_own_tab(cx: &mut TestAppContext) {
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
        assert_eq!(label("seg-history", cx).as_deref(), Some("History"));
        press("seg-history", cx);
        assert!(shown("all-projects".into(), cx));
        assert!(shown(("history-side", 0usize).into(), cx));
        press("tab-files", cx);
        assert!(!shown("all-projects".into(), cx));
    }

    #[gpui_kit::test]
    fn initials_by_characters(_cx: &mut TestAppContext) {
        let words = ["My cards", "Routines", "Rotinas", "日本語", "", "a b c"];
        let got = words.map(initials);
        assert_eq!(got, ["MC", "RO", "RO", "日本", "?", "AB"]);
    }

    /// The Sessions icon's badge counts the sessions that wait for the user.
    #[gpui_kit::test]
    fn rail_badge_counts_needs_you(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
        assert_eq!(label("sessions-badge", cx), None);
        start_now(&workspace, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        assert_eq!(label("sessions-badge", cx), None);
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "needs you", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        cx.run_until_parked();
        assert_eq!(label("sessions-badge", cx).as_deref(), Some("1"));
    }

    /// The rail's foot opens Settings, and the Extensions stage view.
    #[gpui_kit::test]
    fn rail_foot_opens_settings(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        let shown = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| w.settings_view().is_some())
        };
        press("topbar-settings", cx);
        assert!(shown(cx));
        cx.simulate_keystrokes("escape");
        assert!(!shown(cx));
        // Extensions is a stage view with its rail item selected, not a settings page.
        press("sidebar-extensions", cx);
        assert!(!shown(cx));
        assert!(workspace.read_with(cx, |w, _| w.extensions_open));
    }

    #[gpui_kit::test]
    fn history_hint_without_default(cx: &mut TestAppContext) {
        let settings = Settings {
            default_agent: None,
            ..Default::default()
        };
        let (_workspace, cx) = open(cx, settings);
        press("seg-history", cx);
        let hint = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("history-hint")
        });
        assert!(hint.is_some());
    }

    /// A click on the Sessions tab only shows it; a double click opens a draft.
    #[gpui_kit::test]
    fn double_click_on_sessions_tab_opens_a_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        press("tab-sessions", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.drafts.len()), 0);

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click("tab-sessions", cx);
        });
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.drafts.len(), 1);
            assert!(w.sessions.is_empty());
        });
    }

    /// A double click under the open rows opens a draft; one on a History row only opens that row.
    #[gpui_kit::test]
    fn double_click_on_the_empty_panel_opens_a_draft(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(1));
        load_history(&workspace, 1, cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click("sessions-blank", cx);
        });
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.drafts.len(), 1);
            assert!(w.sessions.is_empty());
        });

        press("seg-history", cx);
        cx.update(|window, cx| window.double_click(("history", 0usize), cx));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.sessions.len(), 1, "the row resumed");
            assert_eq!(w.drafts.len(), 1, "and opened no draft");
        });
    }

    #[gpui_kit::test]
    fn draft_row_shows_and_discards(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let dialog =
            |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
        cx.simulate_keystrokes("secondary-n");
        assert_eq!(label(("draft", 0usize), cx).as_deref(), Some("New session"));

        start_now(&workspace, cx);
        workspace.read_with(cx, |w, _| assert!(w.panes[0].draft().is_none()));
        press(("draft", 0usize), cx);
        workspace.read_with(cx, |w, _| assert!(w.panes[0].draft().is_some()));

        reveal(("draft-close", 0usize), cx);
        press(("draft-close", 0usize), cx);
        workspace.read_with(cx, |w, _| assert!(w.drafts.is_empty()));
        assert!(!dialog(cx));

        cx.simulate_keystrokes("secondary-n");
        cx.simulate_input("x");
        reveal(("draft-close", 0usize), cx);
        press(("draft-close", 0usize), cx);
        cx.update(|window, _| window.find_by_label("Discard this draft?"));
        press("cancel", cx);
        workspace.read_with(cx, |w, _| assert_eq!(w.drafts.len(), 1));

        reveal(("draft-close", 0usize), cx);
        press(("draft-close", 0usize), cx);
        press("confirm", cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert!(w.panes[0].draft().is_none());
        });
    }

    #[gpui_kit::test]
    fn draft_drags_to_the_right_edge(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_keystrokes("secondary-n secondary-n");
        let from = center_of(("draft", 0usize), cx);
        drag_to_pane(from, 0, 0.9, cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 2);
            assert_eq!(w.panes[1].draft(), Some(&w.drafts[0]));
            assert_eq!(w.focused_pane, 1);
        });
    }

    #[gpui_kit::test]
    fn session_rows_keep_their_indexes_next_to_drafts(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        cx.simulate_keystrokes("secondary-n");
        let title = session.read_with(cx, |s, _| s.model.shown_title().map(str::to_string));
        assert_eq!(
            label(("open", 0usize), cx),
            Some(title.unwrap_or("New session".into()))
        );
        assert!(label(("draft", 0usize), cx).is_some());
    }

    /// A workspace with `n` sessions open, resumed from the history: "Session 0", "Session 1"…
    pub(crate) fn with_sessions(
        n: usize,
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(n));
        for row in load_history(&workspace, n, cx) {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&row, false, window, cx)));
        }
        cx.run_until_parked();
        (workspace, cx)
    }

    fn press(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        });
        cx.run_until_parked();
    }

    /// Picks `item` in the footer's menu.
    fn footer_item(item: &str, cx: &mut VisualTestContext) {
        press("sidebar-more", cx);
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            let menu: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
            let found = window.find_all_by_label(item);
            let inside = |label: &&gpui_kit::test::ElementSnapshot| {
                menu.iter().any(|m| label.path().starts_with(m.path()))
            };
            found
                .iter()
                .find(inside)
                .expect("a menu item")
                .bounds()
                .center()
        });
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
    }

    /// Types `text` over what the focused input holds (a rename selects it all), then `key`.
    fn type_name(text: &str, key: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("backspace");
        cx.simulate_input(text);
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
    }

    pub(crate) fn label(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Option<String> {
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let found = window.try_find(id)?;
            Some(found.label().unwrap_or_default().to_string())
        })
    }

    fn center_of(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Point<Pixels> {
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().center()
        })
    }

    /// Drags the element `from` onto the element `to`, each event in its own update.
    fn drag(from: impl Into<ElementId>, to: impl Into<ElementId>, cx: &mut VisualTestContext) {
        let (from, to) = (center_of(from, cx), center_of(to, cx));
        let none = Modifiers::none();
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        for at in [from + point(px(8.), px(0.)), to] {
            cx.simulate_mouse_move(at, MouseButton::Left, none);
            cx.update(|window, cx| window.render_frame(cx));
        }
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        cx.run_until_parked();
    }

    fn open_row(ix: usize) -> ElementId {
        ("open", ix).into()
    }

    fn group(ix: usize) -> ElementId {
        ("group", ix).into()
    }

    fn work_area(ix: usize) -> ElementId {
        ("work-area", ix).into()
    }

    fn area(name: &str, panes: &[&Entity<ChatSession>], cx: &mut VisualTestContext) -> WorkArea {
        WorkArea {
            name: name.into(),
            panes: panes
                .iter()
                .map(|s| s.read_with(cx, |s, _| s.id.clone()))
                .collect(),
            ..Default::default()
        }
    }

    fn set_areas(w: &Entity<Workspace>, areas: Vec<WorkArea>, cx: &mut VisualTestContext) {
        w.update(cx, |w, cx| {
            w.work_areas = areas;
            cx.notify()
        });
    }

    fn areas(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<WorkArea> {
        w.read_with(cx, |w, _| w.work_areas.clone())
    }

    fn on_screen(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<Option<String>> {
        w.read_with(cx, |w, cx| {
            let id = |p: &crate::workspace::Pane| p.session().map(|s| s.read(cx).id.clone());
            w.panes.iter().map(id).collect()
        })
    }

    fn y_of(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Pixels {
        center_of(id, cx).y
    }

    #[gpui_kit::test]
    fn work_areas_are_created_and_renamed(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let before = on_screen(&workspace, cx);
        footer_item("New Work Area", cx);
        let new = WorkArea {
            name: "New work area".into(),
            ..Default::default()
        };
        assert_eq!(areas(&workspace, cx), std::slice::from_ref(&new));
        assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
        assert_eq!(workspace.read_with(cx, |w, _| w.shown_area), None);
        assert_eq!(on_screen(&workspace, cx), before);
        type_name("Evolution BB", "enter", cx);
        assert_eq!(label(work_area(0), cx).as_deref(), Some("Evolution BB, 0"));

        menu_item(work_area(0), "Rename work area", cx);
        type_name("", "enter", cx);
        assert_eq!(areas(&workspace, cx)[0].name, "Evolution BB");
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click(work_area(0), cx);
        });
        cx.run_until_parked();
        type_name("Later", "escape", cx);
        assert_eq!(areas(&workspace, cx)[0].name, "Evolution BB");
    }

    /// A session in the terminal sits in Done, whatever its closed chat last said, with a
    /// terminal for its glyph.
    #[cfg(unix)] // `cat` is the shell
    #[gpui_kit::test]
    fn a_session_in_the_terminal_sits_in_done_with_a_terminal_mark(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent and the shell are real processes
        let (workspace, cx) = crate::workspace::tests::fake_claude(cx, "");
        let session = start_now(&workspace, cx);
        menu_item(("open", 0usize), "Continue in terminal", cx);
        session.update(cx, |s, _| s.model.state = TurnState::Working);

        assert_eq!(label("sec-active", cx).as_deref(), Some("Active 1"));
        assert!(label("sec-working", cx).is_none());
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find_by_label("In the terminal").is_some());
        });
    }

    #[gpui_kit::test]
    fn rows_drag_onto_a_work_area_and_back(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        let s = workspace.read_with(cx, |w, _| w.sessions.clone());
        set_areas(&workspace, vec![area("A", &[], cx)], cx);
        let ids = |cx: &mut VisualTestContext, ix: &[usize]| -> Vec<String> {
            ix.iter()
                .map(|&i| s[i].read_with(cx, |s, _| s.id.clone()))
                .collect()
        };
        drag(open_row(0), work_area(0), cx);
        assert_eq!(areas(&workspace, cx)[0].panes, ids(cx, &[0]));
        assert_eq!(label(work_area(0), cx).as_deref(), Some("A, 1"));
        let row = y_of(open_row(0), cx);
        assert!(row > y_of(work_area(0), cx));
        drag(open_row(1), open_row(0), cx);
        assert_eq!(areas(&workspace, cx)[0].panes, ids(cx, &[0, 1]));
        drag(open_row(0), "open-ungrouped", cx);
        assert_eq!(areas(&workspace, cx)[0].panes, ids(cx, &[1]));
        assert_eq!(label("sec-active", cx).as_deref(), Some("Active 2"));
    }

    #[gpui_kit::test]
    fn clicking_a_work_area_shows_it(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        let s = workspace.read_with(cx, |w, _| w.sessions.clone());
        let id = |cx: &mut VisualTestContext, i: usize| s[i].read_with(cx, |s, _| s.id.clone());
        let (a, b) = (area("A", &[&s[0], &s[1]], cx), area("B", &[&s[2]], cx));
        set_areas(&workspace, vec![a, b], cx);
        press(work_area(0), cx);
        assert_eq!(
            on_screen(&workspace, cx),
            [Some(id(cx, 0)), Some(id(cx, 1))]
        );
        let selected = |i: usize, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(work_area(i)).selected()
            })
        };
        assert_eq!(selected(0, cx), Some(true));
        assert_eq!(selected(1, cx), Some(false));
        // A session's row shows it alone, even in an area; the area's row shows the area.
        press(open_row(2), cx);
        assert_eq!(on_screen(&workspace, cx), [Some(id(cx, 2))]);
        assert_eq!(workspace.read_with(cx, |w, _| w.shown_area), None);
        assert_eq!(selected(0, cx), Some(false));
        press(open_row(0), cx);
        assert_eq!(on_screen(&workspace, cx), [Some(id(cx, 0))]);
        press(work_area(0), cx);
        assert_eq!(
            on_screen(&workspace, cx),
            [Some(id(cx, 0)), Some(id(cx, 1))]
        );
        assert_eq!(selected(0, cx), Some(true));
    }

    #[gpui_kit::test]
    fn a_hidden_work_area_says_who_needs_you(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
        let s0 = start_now(&workspace, cx);
        let s1 = start_now(&workspace, cx);
        let (a, b) = (area("A", &[&s0], cx), area("B", &[&s1], cx));
        set_areas(&workspace, vec![a, b], cx);
        press(work_area(0), cx);
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        press(work_area(1), cx);
        wait_until(cx, "needs you", |cx| {
            s0.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        assert_eq!(
            label(("work-area-needs", 0usize), cx).as_deref(),
            Some("● 1")
        );
        assert_eq!(label(("work-area-needs", 1usize), cx), None);
        press(work_area(0), cx);
        assert_eq!(label(("work-area-needs", 0usize), cx), None);
    }

    #[gpui_kit::test]
    fn a_work_area_folds_and_deletes(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        let s = workspace.read_with(cx, |w, _| w.sessions.clone());
        let (a, b) = (area("A", &[&s[0]], cx), area("B", &[&s[1]], cx));
        set_areas(&workspace, vec![a, b.clone()], cx);
        press(("work-area-toggle", 0usize), cx);
        assert!(areas(&workspace, cx)[0].collapsed);
        assert_eq!(label(open_row(0), cx), None);
        press(("work-area-toggle", 0usize), cx);
        assert!(label(open_row(0), cx).is_some());
        press(work_area(1), cx);
        menu_item(work_area(0), "Delete work area", cx);
        assert_eq!(areas(&workspace, cx), [b]);
        assert_eq!(workspace.read_with(cx, |w, _| w.shown_area), Some(0));
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 3);
        assert!(label(open_row(0), cx).is_some());
        assert_eq!(
            on_screen(&workspace, cx),
            [Some(s[1].read_with(cx, |s, _| s.id.clone()))]
        );
    }

    #[gpui_kit::test]
    fn filter_finds_sessions_in_work_areas(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        let s = workspace.read_with(cx, |w, _| w.sessions.clone());
        let a = WorkArea {
            collapsed: true,
            ..area("A", &[&s[0]], cx)
        };
        set_areas(&workspace, vec![a], cx);
        cx.simulate_keystrokes("secondary-k");
        cx.simulate_input("SESSION 0");
        cx.run_until_parked();
        assert!(label(open_row(0), cx).is_some());
        assert!(label(work_area(0), cx).is_some());
        cx.simulate_keystrokes("escape");
        cx.simulate_input("zzz");
        cx.run_until_parked();
        assert_eq!(label(work_area(0), cx), None);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(areas(&workspace, cx)[0].collapsed);
        assert_eq!(label(open_row(0), cx), None);
    }

    /// Each group's name, collapsed state and sessions (its colour left at 0).
    fn groups(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<SessionGroup> {
        let groups = workspace.read_with(cx, |w, _| w.groups.clone());
        groups
            .into_iter()
            .map(|g| SessionGroup { color: 0, ..g })
            .collect()
    }

    fn colors(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<u8> {
        workspace.read_with(cx, |w, _| w.groups.iter().map(|g| g.color).collect())
    }

    fn named(name: &str, sessions: &[&str]) -> SessionGroup {
        SessionGroup {
            name: name.into(),
            collapsed: false,
            sessions: sessions.iter().map(|s| s.to_string()).collect(),
            color: 0,
        }
    }

    /// The user's name for a session shows on its Open row, its pane's header and its Agents
    /// card; Esc keeps the old one, an empty one gives the agent's title back, and a title the
    /// agent sends does not replace it.
    #[gpui_kit::test]
    fn rename_session(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        let name = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.model.name.clone());
        assert_eq!(label(open_row(0), cx).as_deref(), Some("Session 0"));

        menu_item(open_row(0), "Rename…", cx);
        type_name("Mine", "enter", cx);
        assert_eq!(name(cx).as_deref(), Some("Mine"));
        assert_eq!(label(open_row(0), cx).as_deref(), Some("Mine"));
        let header = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("topbar-title").label().map(str::to_string)
        });
        assert_eq!(header.as_deref(), Some("Mine"));
        press("tab-agents", cx);
        let card = label(("agent-card", 0usize), cx).unwrap();
        assert!(card.starts_with("Mine"), "{card:?}");
        press("tab-sessions", cx);

        // The agent's title is kept, under the user's name.
        let registry = workspace.read_with(cx, |w, _| w.registry.clone());
        let (agent, id) = session.read_with(cx, |s, _| (s.agent.clone(), s.id.clone()));
        registry.update(cx, |_, cx| {
            cx.emit(RegistryEvent::Session {
                agent,
                session: id,
                event: SessionEvent::Title("From the agent".into()),
            })
        });
        cx.run_until_parked();
        let title = session.read_with(cx, |s, _| s.model.title.clone());
        assert_eq!(title.as_deref(), Some("From the agent"));
        assert_eq!(label(open_row(0), cx).as_deref(), Some("Mine"));

        // A double click renames too; Esc leaves the name as it was.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click(open_row(0), cx);
        });
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
        type_name("Other", "escape", cx);
        assert!(workspace.read_with(cx, |w, _| w.renaming.is_none()));
        assert_eq!(name(cx).as_deref(), Some("Mine"));

        menu_item(open_row(0), "Rename…", cx);
        type_name("", "enter", cx);
        assert_eq!(name(cx), None);
        assert_eq!(label(open_row(0), cx).as_deref(), Some("From the agent"));
    }

    /// New group, rename, collapse and delete; deleting a group keeps its sessions open.
    #[gpui_kit::test]
    fn groups_are_created_renamed_collapsed_and_deleted(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
            w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
        });

        footer_item("New Group", cx);
        assert_eq!(groups(&workspace, cx), [named("New group", &[])]);
        assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
        type_name("Review", "enter", cx);
        assert_eq!(groups(&workspace, cx), [named("Review", &[])]);
        assert_eq!(label(group(0), cx).as_deref(), Some("Review, 0"));

        // Renamed from its menu and by a double click; an empty name keeps the old one.
        menu_item(group(0), "Rename group", cx);
        type_name("Later", "enter", cx);
        assert_eq!(groups(&workspace, cx), [named("Later", &[])]);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click(group(0), cx);
        });
        cx.run_until_parked();
        type_name("", "enter", cx);
        menu_item(group(0), "Rename group", cx);
        type_name("Gone", "escape", cx);
        assert_eq!(groups(&workspace, cx), [named("Later", &[])]);

        // A row keeps its index in a group; collapsed, the group hides it.
        drag(open_row(1), group(0), cx);
        assert_eq!(groups(&workspace, cx), [named("Later", &[&ids[1]])]);
        assert_eq!(label(group(0), cx).as_deref(), Some("Later, 1"));
        assert!(label(open_row(1), cx).is_some());
        press(("group-toggle", 0usize), cx);
        assert!(groups(&workspace, cx)[0].collapsed);
        assert!(label(open_row(1), cx).is_none());
        assert!(label(open_row(0), cx).is_some(), "ungrouped rows stay");
        press(("group-toggle", 0usize), cx);
        assert!(label(open_row(1), cx).is_some());

        menu_item(group(0), "Delete group", cx);
        assert_eq!(groups(&workspace, cx), []);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 2);
        assert!(label(open_row(1), cx).is_some());
    }

    /// A row's menu moves its session into a group, into a new group, and out; rows and group
    /// headers carry no inline rename, fork or delete buttons.
    #[gpui_kit::test]
    fn row_menu_groups_sessions(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
            w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
        });
        footer_item("New Group", cx);
        type_name("A", "enter", cx);

        menu_item(open_row(0), "Move to A", cx);
        assert_eq!(groups(&workspace, cx), [named("A", &[&ids[0]])]);
        menu_item(open_row(1), "New group with this session", cx);
        assert!(workspace.read_with(cx, |w, _| w.renaming.is_some()));
        type_name("B", "enter", cx);
        assert_eq!(
            groups(&workspace, cx),
            [named("A", &[&ids[0]]), named("B", &[&ids[1]])]
        );
        menu_item(open_row(0), "Move to B", cx);
        assert_eq!(
            groups(&workspace, cx),
            [named("A", &[]), named("B", &[&ids[1], &ids[0]])]
        );
        menu_item(open_row(0), "Remove from group", cx);
        assert_eq!(
            groups(&workspace, cx),
            [named("A", &[]), named("B", &[&ids[1]])]
        );

        press("seg-history", cx);
        assert!(label(("history", 0usize), cx).is_some());
        assert!(
            label(("history-fork", 0usize), cx).is_none(),
            "Fork is inline"
        );
        press("tab-sessions", cx);
        for id in [
            ElementId::from(("open-rename", 0usize)),
            ("open-fork", 0usize).into(),
            ("group-rename", 0usize).into(),
            ("group-delete", 0usize).into(),
        ] {
            assert!(label(id.clone(), cx).is_none(), "{id:?} is inline");
        }
    }

    /// A row dropped on a group's header joins that group only; dropped on the ungrouped rows,
    /// it leaves. Ending a session takes it out of its group, which stays.
    #[gpui_kit::test]
    fn rows_drag_into_and_out_of_groups(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
            w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
        });
        for name in ["A", "B"] {
            footer_item("New Group", cx);
            type_name(name, "enter", cx);
        }

        drag(open_row(0), group(0), cx);
        assert_eq!(
            groups(&workspace, cx),
            [named("A", &[&ids[0]]), named("B", &[])]
        );
        drag(open_row(0), group(1), cx);
        assert_eq!(
            groups(&workspace, cx),
            [named("A", &[]), named("B", &[&ids[0]])]
        );
        drag(open_row(1), group(1), cx);
        drag(open_row(0), "open-ungrouped", cx);
        assert_eq!(
            groups(&workspace, cx),
            [named("A", &[]), named("B", &[&ids[1]])]
        );

        reveal(("open-close", 1usize), cx);
        press(("open-close", 1usize), cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 1);
        assert_eq!(groups(&workspace, cx), [named("A", &[]), named("B", &[])]);
    }

    /// An open row dropped on another takes its place (after it from above, before it from
    /// below) and joins its group; the Agents cards follow the order.
    #[gpui_kit::test]
    fn rows_reorder_by_dragging(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        let ids: Vec<String> = workspace.read_with(cx, |w, cx| {
            w.sessions.iter().map(|s| s.read(cx).id.clone()).collect()
        });
        let order = |cx: &mut VisualTestContext| -> Vec<String> {
            (0..3).map(|ix| label(open_row(ix), cx).unwrap()).collect()
        };

        drag(open_row(0), open_row(2), cx);
        assert_eq!(order(cx), ["Session 1", "Session 2", "Session 0"]);
        press("tab-agents", cx);
        let card = label(("agent-card", 0usize), cx).unwrap();
        assert!(card.starts_with("Session 1"), "{card:?}");
        press("tab-sessions", cx);

        drag(open_row(2), open_row(0), cx);
        assert_eq!(order(cx), ["Session 0", "Session 1", "Session 2"]);

        footer_item("New Group", cx);
        type_name("A", "enter", cx);
        menu_item(open_row(2), "Move to A", cx);
        drag(open_row(0), open_row(2), cx);
        assert_eq!(order(cx), ["Session 1", "Session 2", "Session 0"]);
        assert_eq!(groups(&workspace, cx), [named("A", &[&ids[2], &ids[0]])]);
    }

    /// A session's name and the groups are kept in `state.json` and come back on a relaunch.
    #[gpui_kit::test]
    fn names_and_groups_survive_a_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        start_now(&workspace, cx);

        menu_item(open_row(0), "Rename…", cx);
        type_name("Mine", "enter", cx);
        footer_item("New Group", cx);
        type_name("Review", "enter", cx);
        drag(open_row(0), group(0), cx);
        press(("group-toggle", 0usize), cx);

        let review = SessionGroup {
            collapsed: true,
            ..named("Review", &["fake-1"])
        };
        let state = AppState::load(&path);
        assert_eq!(state.open_sessions[0].name.as_deref(), Some("Mine"));
        assert_eq!(state.groups, std::slice::from_ref(&review));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        assert_eq!(groups(&workspace, cx), std::slice::from_ref(&review));
        let name = workspace.read_with(cx, |w, cx| w.sessions[0].read(cx).model.name.clone());
        assert_eq!(name.as_deref(), Some("Mine"));
        assert_eq!(label(group(0), cx).as_deref(), Some("Review, 1"));
        let state = AppState::load(&path);
        assert_eq!(state.open_sessions[0].name.as_deref(), Some("Mine"));
        assert_eq!(state.groups, std::slice::from_ref(&review));
    }

    /// A row's second line follows the running tool, then says Done; its time shows once the
    /// state first changed.
    #[gpui_kit::test]
    fn rows_say_what_sessions_do(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--steps 1 --chunk-delay-ms 300"));
        let session = start_now(&workspace, cx);
        assert_eq!(label(("open-age", 0usize), cx), None);
        assert_eq!(label(("open-detail", 0usize), cx).as_deref(), Some("Idle"));
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        let doing = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| s.model.activity().unwrap_or_default())
        };
        wait_until(cx, "the tool", |cx| doing(cx).starts_with("Read"));
        let (detail, doing) = cx.update(|window, cx| {
            window.render_frame(cx);
            let detail = window
                .find(("open-detail", 0usize))
                .label()
                .map(str::to_string);
            (detail.unwrap(), session.read(cx).model.activity().unwrap())
        });
        assert!(detail.starts_with(&doing), "{detail:?} for {doing:?}");
        assert!(label(("open-age", 0usize), cx).is_some());
        wait_until(cx, "the turn's end", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
        });
        assert_eq!(
            label(("open-detail", 0usize), cx).as_deref(),
            Some("Finished")
        );
    }

    /// A collapsed group counts its sessions that wait for the user; expanded, its rows say it.
    #[gpui_kit::test]
    fn collapsed_group_says_who_needs_you(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
        let session = start_now(&workspace, cx);
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "needs you", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        let detail = label(("open-detail", 0usize), cx).unwrap();
        assert_eq!(detail, "Wants to edit notes.md");
        menu_item(open_row(0), "New group with this session", cx);
        type_name("Mine", "enter", cx);
        assert_eq!(label(("group-needs", 0usize), cx), None);
        press(("group-toggle", 0usize), cx);
        assert_eq!(label(("group-needs", 0usize), cx).as_deref(), Some("● 1"));
        press(("group-toggle", 0usize), cx);
        assert_eq!(label(("group-needs", 0usize), cx), None);
    }

    /// The filter narrows Open and History to matching titles and shows matching groups
    /// expanded; Esc clears it and every group is folded as it was. History shares it.
    #[gpui_kit::test]
    fn filter_narrows_open_and_history(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        for name in ["A", "B"] {
            footer_item("New Group", cx);
            type_name(name, "enter", cx);
        }
        menu_item(open_row(0), "Move to A", cx);
        menu_item(open_row(2), "Move to B", cx);
        press(("group-toggle", 0usize), cx);
        let before = groups(&workspace, cx);
        let open = |cx: &mut VisualTestContext| -> Vec<String> {
            (0..3).filter_map(|ix| label(open_row(ix), cx)).collect()
        };
        let tab = |tab: SidebarTab, cx: &mut VisualTestContext| {
            workspace.update(cx, |w, cx| {
                w.sidebar_tab = tab;
                cx.notify();
            })
        };
        // Switched without a click, so the filter keeps the focus.
        let history = |cx: &mut VisualTestContext| -> Vec<String> {
            tab(SidebarTab::History, cx);
            let rows = (0..3usize)
                .filter_map(|ix| label(("history", ix), cx))
                .collect();
            tab(SidebarTab::Sessions, cx);
            rows
        };
        assert_eq!(open(cx), ["Session 1", "Session 2"]);

        cx.simulate_keystrokes("secondary-k");
        cx.simulate_input("SESSION 0");
        assert_eq!(open(cx), ["Session 0"], "its group shows expanded");
        assert_eq!(history(cx), ["Session 0"]);
        assert_eq!(label(group(1), cx), None, "a group with no match hides");
        assert_eq!(label("sessions-no-match", cx), None);

        cx.simulate_keystrokes("escape");
        assert_eq!(open(cx), ["Session 1", "Session 2"]);
        cx.simulate_input("zzz");
        assert_eq!(open(cx), Vec::<String>::new());
        assert_eq!(history(cx), Vec::<String>::new());
        let none = label("sessions-no-match", cx);
        assert_eq!(none.as_deref(), Some("No sessions match"));

        cx.simulate_keystrokes("escape");
        assert_eq!(groups(&workspace, cx), before);
        assert_eq!(open(cx), ["Session 1", "Session 2"]);
        assert_eq!(history(cx).len(), 3);
        assert_eq!(label("sessions-no-match", cx), None);
    }

    /// While the filter has text, folded Open shows its matches and a group's chevron does
    /// nothing; cleared, each is as folded as before.
    #[gpui_kit::test]
    fn filter_unfolds_sections_without_changing_them(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        footer_item("New Group", cx);
        type_name("A", "enter", cx);
        menu_item(open_row(1), "Move to A", cx);
        press("sec-areas", cx);
        let state = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| {
                (w.folded.contains("areas"), w.groups[0].collapsed)
            })
        };
        assert_eq!(state(cx), (true, false));

        cx.simulate_keystrokes("secondary-k");
        cx.simulate_input("session 1");
        assert_eq!(label(open_row(1), cx).as_deref(), Some("Session 1"));
        press(("group-toggle", 0usize), cx);
        assert_eq!(label(open_row(1), cx).as_deref(), Some("Session 1"));
        assert_eq!(state(cx), (true, false), "nothing written while filtering");

        cx.simulate_keystrokes("escape");
        assert_eq!(label(open_row(1), cx), None);
    }

    /// Dragging an icon onto another puts it there, and a relaunch keeps the order.
    #[gpui_kit::test]
    fn rail_reorders_by_drag_and_survives_a_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let order = ["wai.search", "wai.sessions", "wai.files", "wai.agents"];
        cx.executor().allow_parking();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        drag("tab-search", "tab-sessions", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.rail_order.clone()), order);
        assert!(center_of("tab-search", cx).y < center_of("tab-sessions", cx).y);

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        assert_eq!(workspace.read_with(cx, |w, cx| w.rail_keys(cx)), order);
        assert!(center_of("tab-search", cx).y < center_of("tab-sessions", cx).y);
    }

    /// Dragging down puts the icon in the target's place.
    #[gpui_kit::test]
    fn rail_reorders_downward(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        drag("tab-sessions", "tab-files", cx);
        assert_eq!(
            workspace.read_with(cx, |w, _| w.rail_order.clone()),
            ["wai.files", "wai.sessions", "wai.search", "wai.agents"]
        );
    }

    /// Open folds, and stays folded on a relaunch, as the groups keep their colours.
    #[gpui_kit::test]
    fn sections_fold_and_survive_a_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        start_now(&workspace, cx);
        for name in ["A", "B"] {
            footer_item("New Group", cx);
            type_name(name, "enter", cx);
        }
        let folded = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| w.folded.contains("active"))
        };
        assert!(!folded(&workspace, cx));
        assert!(label(open_row(0), cx).is_some());
        press("sec-active", cx);
        assert!(label(open_row(0), cx).is_none());
        assert!(
            label(group(0), cx).is_some(),
            "groups are their own section"
        );
        assert!(folded(&workspace, cx));
        assert!(AppState::load(&path).folded_sections.contains("active"));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        assert!(folded(&workspace, cx));
        assert_eq!(colors(&workspace, cx), [0, 1]);
        assert_eq!(
            label(("open-age", 0usize), cx),
            None,
            "a restored session has no time"
        );
    }

    /// Hiding Files in the rail's menu removes its icon, and a relaunch keeps it hidden.
    #[gpui_kit::test]
    fn rail_icons_hide_and_survive_a_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        use crate::workspace::tests::menu_item;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        cx.executor().allow_parking();
        let (_workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        assert_eq!(label("tab-files", cx).as_deref(), Some("Files"));
        menu_item("rail", "Files", cx);
        assert_eq!(label("tab-files", cx), None);
        assert!(AppState::load(&path).hidden.contains("wai.files"));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        assert_eq!(label("tab-files", cx), None);
        menu_item("rail", "Files", cx);
        assert_eq!(label("tab-files", cx).as_deref(), Some("Files"));
    }

    #[gpui_kit::test]
    fn hiding_the_selected_tab_shows_sessions(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        click("tab-files", cx);
        assert_eq!(
            workspace.read_with(cx, |w, _| w.sidebar_tab),
            SidebarTab::Files
        );
        workspace.update(cx, |w, cx| w.toggle_hidden("wai.files", cx));
        assert_eq!(
            workspace.read_with(cx, |w, _| w.sidebar_tab),
            SidebarTab::Sessions
        );
    }

    /// A History row spans the panel: a short title's row reaches its right edge, and a title
    /// wider than the panel truncates, leaving Open to the side inside it.
    #[gpui_kit::test]
    fn history_rows_span_the_panel(cx: &mut TestAppContext) {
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
        press("seg-history", cx);
        let sidebar = cx.debug_bounds("sidebar").unwrap();
        reveal(("history-side", 0usize), cx);
        let (side, short) = cx.update(|window, cx| {
            window.render_frame(cx);
            let side = window.find(("history-side", 0usize));
            assert!(side.visible(), "Open to the side is drawn");
            (side.bounds(), window.find(("history", 1usize)).bounds())
        });
        assert!(side.right() <= sidebar.right(), "{side:?} in {sidebar:?}");
        assert!(
            short.right() > sidebar.right() - px(24.),
            "{short:?} in {sidebar:?}"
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
        press("seg-history", cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("history-side", 0usize)).is_some());
            assert!(
                window.try_find(("history-side", 79usize)).is_none(),
                "the last history row is not drawn until scrolled to"
            );
        });
    }

    /// A row's hover buttons stay invisible until the row is hovered, and one reached with Tab
    /// shows: the keyboard never lands on a button it cannot see.
    #[gpui_kit::test]
    fn hover_buttons_show_on_hover_and_keyboard_focus(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_sessions(1, cx);
        let close = ElementId::from(("open-close", 0usize));
        let button = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(close.clone())
            })
        };
        assert!(!button(cx).visible(), "hidden until hovered");
        cx.update(|window, cx| window.hover(open_row(0), cx));
        assert!(button(cx).visible(), "shown on hover");
        cx.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::none());
        assert!(!button(cx).visible());

        cx.simulate_keystrokes("secondary-k");
        for _ in 0..100 {
            if button(cx).focused() == Some(true) {
                break;
            }
            cx.simulate_keystrokes("tab");
        }
        let focused = button(cx);
        assert_eq!(focused.focused(), Some(true), "Tab reaches Archive");
        assert!(focused.visible(), "shown while focused: {focused:?}");
    }

    #[gpui_kit::test]
    fn new_groups_take_the_next_colour(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, Settings::default());
        for name in ["A", "B", "C"] {
            footer_item("New Group", cx);
            type_name(name, "enter", cx);
        }
        assert_eq!(colors(&workspace, cx), [0, 1, 2]);
    }

    /// Groups saved before swatches all load as colour 0: the first launch spreads them over the
    /// cycle.
    #[gpui_kit::test]
    fn groups_saved_without_colours_take_the_cycle(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            groups: vec![named("A", &[]), named("B", &[]), named("C", &[])],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let (workspace, cx) = open_at(cx, Settings::default(), Some(path));
        launch(&workspace, cx);
        assert_eq!(colors(&workspace, cx), [0, 1, 2]);
    }

    /// `n` resumed sessions, once their resume turns are over.
    fn with_idle(n: usize, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = with_sessions(n, cx);
        wait_until(cx, "the resumes to end", |cx| {
            workspace.read_with(cx, |w, cx| {
                (w.sessions.iter()).all(|s| s.read(cx).model.state == TurnState::Idle)
            })
        });
        (workspace, cx)
    }

    fn snoozed(until: i64) -> Lifecycle {
        Lifecycle::Snoozed { until, at: 0 }
    }

    /// Puts session `ix` in `lifecycle` with the turn in `state`.
    fn park(
        workspace: &Entity<Workspace>,
        ix: usize,
        lifecycle: Lifecycle,
        state: TurnState,
        cx: &mut VisualTestContext,
    ) {
        let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
        session.update(cx, |s, cx| {
            s.model.state = state;
            s.set_lifecycle(lifecycle, cx);
        });
        cx.run_until_parked();
    }

    const SECTIONS: [&str; 5] = [
        "sec-needs",
        "sec-working",
        "sec-active",
        "sec-snoozed",
        "sec-done",
    ];

    /// The section headings on screen, top to bottom.
    fn listing(cx: &mut VisualTestContext) -> Vec<&'static str> {
        let mut shown = Vec::new();
        for id in SECTIONS {
            if label(id, cx).is_some() {
                shown.push((y_of(id, cx), id));
            }
        }
        shown.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        shown.into_iter().map(|(_, id)| id).collect()
    }

    /// The section holding session `ix`'s row: the last heading above it.
    fn section_of(ix: usize, cx: &mut VisualTestContext) -> &'static str {
        let row = y_of(open_row(ix), cx);
        let mut above = Vec::new();
        for id in SECTIONS {
            if label(id, cx).is_some() {
                let y = y_of(id, cx);
                if y < row {
                    above.push((y, id));
                }
            }
        }
        above.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        above.last().unwrap().1
    }

    #[gpui_kit::test]
    fn inbox_sections_in_order(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(5, cx);
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        park(&workspace, 1, Lifecycle::Active, TurnState::Working, cx);
        park(&workspace, 2, Lifecycle::Active, TurnState::Idle, cx);
        park(&workspace, 3, snoozed(100), TurnState::Idle, cx);
        park(&workspace, 4, Lifecycle::Done, TurnState::Idle, cx);
        cx.simulate_keystrokes("secondary-n");
        assert_eq!(listing(cx), SECTIONS);
        let drafts = y_of("sec-drafts", cx);
        assert!(drafts > y_of("sec-done", cx), "Drafts follow Done");
    }

    #[gpui_kit::test]
    fn inbox_a_snoozed_session_lists_in_snoozed(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
        park(&workspace, 1, snoozed(200), TurnState::Working, cx);
        assert_eq!(label("sec-snoozed", cx).as_deref(), Some("Snoozed 2"));
        assert_eq!(listing(cx), ["sec-snoozed"]);
    }

    #[gpui_kit::test]
    fn inbox_a_done_session_lists_in_done(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
        assert_eq!(label("sec-done", cx).as_deref(), Some("Done 1"));
        assert_eq!(section_of(0, cx), "sec-done");
    }

    #[gpui_kit::test]
    fn inbox_needs_you_holds_approvals_questions_and_errors(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        park(
            &workspace,
            1,
            Lifecycle::Active,
            TurnState::Error("boom".into()),
            cx,
        );
        assert_eq!(label("sec-needs", cx).as_deref(), Some("Needs You 2"));
        assert_eq!(listing(cx), ["sec-needs"]);
    }

    #[gpui_kit::test]
    fn inbox_working_holds_busy_sessions(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(&workspace, 0, Lifecycle::Active, TurnState::Working, cx);
        assert_eq!(label("sec-working", cx).as_deref(), Some("Working 1"));
        assert_eq!(section_of(0, cx), "sec-working");
    }

    #[gpui_kit::test]
    fn inbox_active_holds_idle_sessions(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
        assert_eq!(label("sec-active", cx).as_deref(), Some("Active 1"));
        assert_eq!(section_of(0, cx), "sec-active");
    }

    fn group_all(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        workspace.update(cx, |w, cx| {
            let ids = w.sessions.iter().map(|s| s.read(cx).id.clone()).collect();
            w.groups.push(named("G", &[]));
            w.groups[0].sessions = ids;
            cx.notify();
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn inbox_parked_sessions_leave_their_group(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(3, cx);
        group_all(&workspace, cx);
        park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
        park(&workspace, 1, Lifecycle::Done, TurnState::Idle, cx);
        assert_eq!(section_of(0, cx), "sec-snoozed");
        assert_eq!(section_of(1, cx), "sec-done");
        let header = y_of(group(0), cx);
        assert!(y_of(open_row(0), cx) < header && y_of(open_row(1), cx) < header);
        assert!(y_of(open_row(2), cx) > header, "an Active member stays");
    }

    #[gpui_kit::test]
    fn inbox_an_active_session_returns_to_its_group(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        group_all(&workspace, cx);
        park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
        assert!(y_of(open_row(0), cx) < y_of(group(0), cx));
        park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
        assert!(y_of(open_row(0), cx) > y_of(group(0), cx));
        assert_eq!(label("sec-snoozed", cx), None);
    }

    #[gpui_kit::test]
    fn inbox_snoozed_sorts_by_wake_time(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(3, cx);
        park(&workspace, 0, snoozed(300), TurnState::Idle, cx);
        park(&workspace, 1, snoozed(100), TurnState::Idle, cx);
        park(&workspace, 2, snoozed(200), TurnState::Idle, cx);
        let mut rows = [0, 1, 2].map(|ix| (y_of(open_row(ix), cx), ix));
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert_eq!(rows.map(|(_, ix)| ix), [1, 2, 0]);
    }

    #[gpui_kit::test]
    fn inbox_active_and_snoozed_folds_survive_a_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        start_now(&workspace, cx);
        start_now(&workspace, cx);
        park(&workspace, 1, snoozed(100), TurnState::Idle, cx);
        press("sec-active", cx);
        press("sec-snoozed", cx);
        assert!(label(open_row(0), cx).is_none());
        assert!(label(open_row(1), cx).is_none());
        let saved = AppState::load(&path).folded_sections;
        assert!(saved.contains("active") && saved.contains("snoozed"));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
        launch(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.folded.contains("active") && w.folded.contains("snoozed"));
        });
    }

    #[gpui_kit::test]
    fn inbox_empty_sections_have_no_heading(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_idle(1, cx);
        assert_eq!(listing(cx), ["sec-active"]);
    }

    #[gpui_kit::test]
    fn inbox_work_area_sessions_stay_in_their_area(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        let first = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        let a = area("A", &[&first], cx);
        set_areas(&workspace, vec![a], cx);
        park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
        assert_eq!(label("sec-snoozed", cx), None);
        assert!(y_of(open_row(0), cx) > y_of(work_area(0), cx));
    }

    pub(crate) fn request(title: &str, diff: bool, subagent: Option<&str>) -> PermissionRequest {
        PermissionRequest {
            id: 1,
            session: "s".into(),
            tool_call_id: "t".into(),
            title: title.into(),
            diff: diff.then(|| wai_agent::FileDiff {
                path: "src/notes.md".into(),
                old_text: None,
                new_text: String::new(),
            }),
            options: vec![],
            subagent: subagent.map(str::to_string),
        }
    }

    pub(crate) fn asking(message: &str) -> wai_agent::QuestionRequest {
        wai_agent::QuestionRequest {
            id: 2,
            session: "s".into(),
            message: message.into(),
            fields: vec![],
            subagent: None,
        }
    }

    pub(crate) fn row_words(ix: usize, cx: &mut VisualTestContext) -> String {
        label(("open-detail", ix), cx).unwrap()
    }

    #[test]
    fn inbox_row_status_follows_the_ladder() {
        let mut m = ChatModel::default();
        assert_eq!(detail(&m, 0), Detail::Idle);
        m.done = true;
        assert_eq!(detail(&m, 3), Detail::Finished(3));
        m.plan_written = true;
        assert_eq!(detail(&m, 3), Detail::PlanWritten);
        m.state = TurnState::Working;
        assert!(matches!(detail(&m, 3), Detail::Doing(_)));
        m.state = TurnState::Error("exit 1".into());
        assert_eq!(detail(&m, 3), Detail::Exited);
        m.state = TurnState::Idle;
        m.on_question(asking("Which one?"));
        assert!(matches!(detail(&m, 3), Detail::Question { .. }));
        m.on_permission(request("Run ls", false, None));
        assert!(
            matches!(detail(&m, 3), Detail::Approval { .. }),
            "approval first"
        );
        m.state = TurnState::Idle;
        m.lifecycle = Lifecycle::Snoozed { until: 1, at: 0 };
        assert!(matches!(detail(&m, 3), Detail::Until(_)));
        m.lifecycle = Lifecycle::Done;
        assert_eq!(detail(&m, 3), Detail::MarkedDone);
    }

    #[gpui_kit::test]
    fn inbox_row_reads_wants_to_edit_file(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
        let session = start_now(&workspace, cx);
        cx.simulate_input("edit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "needs you", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        assert_eq!(row_words(0, cx), "Wants to edit notes.md");
    }

    #[test]
    fn inbox_row_reads_wants_to_edit_n_files() {
        use crate::chat::{ChatItem, ToolItem};
        use wai_agent::ToolStatus;
        let diff = |path: &str| wai_agent::FileDiff {
            path: path.into(),
            old_text: None,
            new_text: String::new(),
        };
        let tool = |diffs: Vec<wai_agent::FileDiff>| {
            ChatItem::Tool(ToolItem {
                id: "t".into(),
                title: "Edit".into(),
                kind: "edit".into(),
                status: ToolStatus::InProgress,
                text: String::new(),
                diffs,
                locations: vec![],
                first_sight: vec![],
                expanded: false,
                subagent: None,
            })
        };
        let mut m = ChatModel::default();
        m.items.push(tool(vec![diff("a.rs"), diff("b.rs")]));
        m.on_permission(request("Edit", true, None));
        assert_eq!(words(&detail(&m, 0)), "Wants to edit 2 files");
        m.waiting.clear();
        m.items = vec![tool(vec![diff("src/notes.md")])];
        m.on_permission(request("Edit", true, None));
        assert_eq!(words(&detail(&m, 0)), "Wants to edit notes.md");
    }

    #[test]
    fn inbox_row_reads_wants_approval_title() {
        let mut m = ChatModel::default();
        m.on_permission(request("Run ls", false, None));
        assert_eq!(words(&detail(&m, 0)), "Wants approval: Run ls");
    }

    #[gpui_kit::test]
    fn inbox_row_reads_asks_question(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--ask-question"));
        let session = start_now(&workspace, cx);
        let question = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| match s.model.waiting.first() {
                Some(crate::chat::ChatItem::Question { request, .. }) => {
                    Some(request.message.clone())
                }
                _ => None,
            })
        };
        cx.simulate_input("ask");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the question", |cx| question(cx).is_some());
        let asked = question(cx).unwrap();
        assert_eq!(
            row_words(0, cx),
            format!("Asks: {}", asked.replace('\n', " "))
        );
    }

    #[gpui_kit::test]
    fn inbox_row_leads_with_the_subagent(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--subagent --ask-permission"));
        let session = start_now(&workspace, cx);
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the subagent's request", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        let row = row_words(0, cx);
        assert!(
            row.starts_with("Explore the code wants to edit "),
            "{row:?}"
        );

        let who = Some("Explore".to_string());
        let approval = Detail::Approval {
            who: who.clone(),
            title: "Run ls".into(),
        };
        let question = Detail::Question {
            who,
            text: "Which?".into(),
        };
        assert_eq!(words(&approval), "Explore wants approval: Run ls");
        assert_eq!(words(&question), "Explore asks: Which?");
    }

    #[gpui_kit::test]
    fn inbox_row_names_the_agent_by_its_display_name(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, cx| {
            s.agent = "claude".into();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(label(("open-agent", 0usize), cx).as_deref(), Some("Claude"));
    }

    /// Links session `ix` to a pull request #`number` after `edit`.
    fn link_pr(
        workspace: &Entity<Workspace>,
        ix: usize,
        number: u64,
        edit: impl FnOnce(&mut wai_settings::PullRequest),
        cx: &mut VisualTestContext,
    ) {
        let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
        let mut pr = wai_settings::PullRequest {
            number,
            ..Default::default()
        };
        edit(&mut pr);
        session.update(cx, |s, cx| s.set_pr(Some(pr), cx));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn cpr_row_shows_the_pr_tag_in_place_of_the_agent(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        assert_eq!(label(("open-agent", 0usize), cx).as_deref(), Some("fake"));
        link_pr(&workspace, 0, 42, |_| {}, cx);
        assert_eq!(label(("open-pr-grey", 0usize), cx).as_deref(), Some("#42"));
        assert_eq!(label(("open-agent", 0usize), cx), None, "in place of");
        assert_eq!(
            label(("open-agent", 1usize), cx).as_deref(),
            Some("fake"),
            "a session without one keeps the agent's name"
        );
    }

    #[gpui_kit::test]
    fn cpr_row_tag_takes_its_tone(cx: &mut TestAppContext) {
        use wai_settings::{Check, CheckStatus, PrState};
        let (workspace, cx) = with_idle(4, cx);
        let check = |status| Check {
            name: "ci".into(),
            status,
            started: None,
            finished: None,
            link: String::new(),
        };
        link_pr(
            &workspace,
            0,
            1,
            |p| p.checks = vec![check(CheckStatus::Failed)],
            cx,
        );
        link_pr(&workspace, 1, 2, |p| p.conflict = true, cx);
        link_pr(&workspace, 2, 3, |p| p.state = PrState::Merged, cx);
        link_pr(&workspace, 3, 4, |p| p.state = PrState::Closed, cx);
        assert_eq!(label(("open-pr-red", 0usize), cx).as_deref(), Some("#1"));
        assert_eq!(label(("open-pr-red", 1usize), cx).as_deref(), Some("#2"));
        assert_eq!(
            label(("open-pr-green", 2usize), cx).as_deref(),
            Some("#3, merged")
        );
        assert_eq!(label(("open-pr-grey", 3usize), cx).as_deref(), Some("#4"));
    }

    #[gpui_kit::test]
    fn cpr_active_row_reads_the_pr_subtitle(cx: &mut TestAppContext) {
        use wai_settings::{Check, CheckStatus, PrReview};
        let (workspace, cx) = with_idle(5, cx);
        let check = |status| Check {
            name: "ci".into(),
            status,
            started: None,
            finished: None,
            link: String::new(),
        };
        link_pr(&workspace, 0, 10, |p| p.conflict = true, cx);
        link_pr(
            &workspace,
            1,
            11,
            |p| p.checks = vec![check(CheckStatus::Failed)],
            cx,
        );
        link_pr(
            &workspace,
            2,
            12,
            |p| p.review = PrReview::ChangesRequested { by: "ana".into() },
            cx,
        );
        link_pr(
            &workspace,
            3,
            13,
            |p| p.checks = vec![check(CheckStatus::Running)],
            cx,
        );
        link_pr(&workspace, 4, 14, |_| {}, cx);
        let words: Vec<_> = (0..5).map(|ix| row_words(ix, cx)).collect();
        assert_eq!(
            words,
            [
                "Conflict on #10",
                "Checks failed on #11",
                "Changes requested on #12",
                "Checks running on #13",
                "Waiting on review"
            ]
        );
    }

    #[gpui_kit::test]
    fn cpr_working_or_needs_you_keep_their_subtitle(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        link_pr(&workspace, 0, 10, |p| p.conflict = true, cx);
        link_pr(&workspace, 1, 11, |p| p.conflict = true, cx);
        let session = |ix: usize, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| w.sessions[ix].clone())
        };
        session(0, cx).update(cx, |s, cx| {
            s.model.state = TurnState::Working;
            cx.notify();
        });
        session(1, cx).update(cx, |s, cx| {
            s.model.state = TurnState::Error("boom".into());
            cx.notify();
        });
        cx.run_until_parked();
        let (a, b) = (row_words(0, cx), row_words(1, cx));
        assert_eq!(a, "Thinking…", "working keeps R-01's words");
        assert_eq!(b, "Agent exited, restart to continue");
    }

    #[gpui_kit::test]
    fn cpr_done_row_reads_merged_or_closed(cx: &mut TestAppContext) {
        use wai_settings::PrState;
        let (workspace, cx) = with_idle(2, cx);
        link_pr(&workspace, 0, 40, |p| p.state = PrState::Merged, cx);
        link_pr(&workspace, 1, 41, |p| p.state = PrState::Closed, cx);
        park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
        park(&workspace, 1, Lifecycle::Done, TurnState::Idle, cx);
        let mut words = vec![row_words(0, cx), row_words(1, cx)];
        words.sort();
        assert_eq!(words, ["Closed #41", "Merged in #40"]);
    }

    fn row_outlined(ix: usize, cx: &mut VisualTestContext) -> bool {
        label(("open-outline", ix), cx).is_some()
    }

    #[gpui_kit::test]
    fn inbox_row_under_an_open_menu_has_an_outline(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_idle(2, cx);
        assert!(!row_outlined(0, cx));
        open_menu(open_row(0), cx);
        assert!(row_outlined(0, cx));
        assert!(!row_outlined(1, cx), "only the row the menu belongs to");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!row_outlined(0, cx));
    }

    #[gpui_kit::test]
    fn inbox_row_menu_highlight_is_boreal(cx: &mut TestAppContext) {
        use gpui_kit::component::{ActiveTheme as _, Theme};
        let (_workspace, cx) = with_idle(1, cx);
        let accent = cx.update(|_, cx| (cx.theme().tokens.accent, cx.theme().accent_foreground));
        let lent = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let on = crate::appearance::colors::Palette::global(cx).on_boreal;
                let theme = Theme::global(cx);
                (*theme.tokens.accent == crate::aurora::boreal(cx)) && theme.accent_foreground == on
            })
        };
        assert!(!lent(cx));
        open_menu(open_row(0), cx);
        assert!(lent(cx), "the menu's highlight reads the accent");
        click_entry("Snooze", cx);
        assert!(lent(cx), "the Snooze submenu too");
        cx.simulate_keystrokes("escape escape");
        cx.run_until_parked();
        assert!(!lent(cx));
        let back = cx.update(|_, cx| (cx.theme().tokens.accent, cx.theme().accent_foreground));
        assert_eq!(back, accent, "given back once the menu closes");
    }

    #[gpui_kit::test]
    fn inbox_row_reads_agent_exited(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(
            &workspace,
            0,
            Lifecycle::Active,
            TurnState::Error("exit 1".into()),
            cx,
        );
        assert_eq!(row_words(0, cx), "Agent exited, restart to continue");
    }

    #[gpui_kit::test]
    fn inbox_row_reads_finished_with_files(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        let flags = |files: &[&std::path::Path]| {
            let edits = files.iter().map(|f| format!("--edit {}", f.display()));
            edits.collect::<Vec<_>>().join(" ")
        };
        let (workspace, cx) = open(cx, fake_settings(&flags(&[&a, &b])));
        let session = start_now(&workspace, cx);
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the first request", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        while session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou) {
            click("perm-allow_once", cx);
            wait_until(cx, "the next step", |cx| {
                session.read_with(cx, |s, _| s.model.state != TurnState::NeedsYou)
                    || !session.read_with(cx, |s, _| s.model.waiting.is_empty())
            });
        }
        wait_until(cx, "the turn's end", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
        });
        assert_eq!(row_words(0, cx), "Finished, 2 files changed");
        assert_eq!(words(&Detail::Finished(1)), "Finished, 1 file changed");
        assert_eq!(words(&Detail::Finished(2)), "Finished, 2 files changed");
    }

    #[gpui_kit::test]
    fn inbox_row_reads_finished(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the turn's end", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
        });
        assert_eq!(row_words(0, cx), "Finished");
    }

    #[gpui_kit::test]
    fn inbox_row_reads_plan_written(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, cx| {
            s.model.done = true;
            s.model.plan_written = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(row_words(0, cx), "Plan written");
    }

    #[gpui_kit::test]
    fn inbox_row_reads_what_the_agent_does(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings("--steps 1 --chunk-delay-ms 300"));
        let session = start_now(&workspace, cx);
        cx.simulate_input("go");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the tool", |cx| {
            let doing = session.read_with(cx, |s, _| s.model.activity().unwrap_or_default());
            doing.starts_with("Read")
        });
        let doing = session.read_with(cx, |s, _| s.model.activity().unwrap());
        assert!(row_words(0, cx).starts_with(&doing));
    }

    #[gpui_kit::test]
    fn inbox_row_reads_idle(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_idle(1, cx);
        assert_eq!(row_words(0, cx), "Idle");
    }

    #[gpui_kit::test]
    fn inbox_done_row_reads_marked_as_done(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
        assert_eq!(row_words(0, cx), "Marked as done");
    }

    #[gpui_kit::test]
    fn inbox_snoozed_row_reads_until(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let until = crate::lifecycle::unix_now() + 3600;
        park(&workspace, 0, snoozed(until), TurnState::Idle, cx);
        let want = crate::lifecycle::row_until(until, chrono::Local::now());
        assert_eq!(row_words(0, cx), want);
        assert!(want.starts_with("Until "));
    }

    #[gpui_kit::test]
    fn inbox_each_status_has_its_glyph(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        let glyph = |cx: &mut VisualTestContext| label(("open-glyph", 0usize), cx).unwrap();
        let flags = |done: bool, plan: bool, cx: &mut VisualTestContext| {
            session.update(cx, |s, _| {
                s.model.done = done;
                s.model.plan_written = plan;
            });
        };
        for (state, name) in [
            (TurnState::Working, "Working"),
            (TurnState::NeedsYou, "Needs you"),
            (TurnState::Error("exit 1".into()), "Error"),
            (TurnState::Idle, "Idle"),
        ] {
            park(&workspace, 0, Lifecycle::Active, state, cx);
            assert_eq!(glyph(cx), name);
        }
        flags(true, false, cx);
        park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
        assert_eq!(glyph(cx), "Finished");
        flags(true, true, cx);
        park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
        assert_eq!(glyph(cx), "Plan written");
        flags(false, false, cx);
        session.update(cx, |s, _| {
            s.model.on_permission(request("Run ls", false, None))
        });
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        assert_eq!(glyph(cx), "Needs you", "an approval keeps the hand");
        session.update(cx, |s, _| {
            s.model.waiting.clear();
            s.model.on_question(asking("Which?"));
        });
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        assert_eq!(glyph(cx), "Question", "a question has its own glyph");
        session.update(cx, |s, _| s.model.waiting.clear());
        park(&workspace, 0, snoozed(i64::MAX), TurnState::Idle, cx);
        assert_eq!(glyph(cx), "Snoozed");
        park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
        assert_eq!(glyph(cx), "Done");
    }

    #[test]
    fn inbox_only_waiting_titles_are_semibold() {
        use gpui_kit::FontWeight;
        let mut waiting = ChatModel::default();
        waiting.on_permission(request("Run ls", false, None));
        let mut edit = ChatModel::default();
        edit.on_permission(request("Write", true, None));
        let mut asking_model = ChatModel::default();
        asking_model.on_question(asking("Which?"));
        for m in [&waiting, &edit, &asking_model] {
            assert_eq!(title_weight(&detail(m, 0)), FontWeight::SEMIBOLD);
        }
        let with = |f: &dyn Fn(&mut ChatModel)| {
            let mut m = ChatModel::default();
            f(&mut m);
            m
        };
        let errored = with(&|m| m.state = TurnState::Error("exit 1".into()));
        let working = with(&|m| m.state = TurnState::Working);
        let finished = with(&|m| m.done = true);
        let snoozed_model = with(&|m| m.lifecycle = Lifecycle::Snoozed { until: 1, at: 0 });
        let done = with(&|m| m.lifecycle = Lifecycle::Done);
        for m in [
            &errored,
            &working,
            &finished,
            &snoozed_model,
            &done,
            &ChatModel::default(),
        ] {
            assert_eq!(title_weight(&detail(m, 0)), FontWeight::NORMAL);
        }
    }

    fn open_menu(target: impl Into<ElementId>, cx: &mut VisualTestContext) {
        let at = center_of(target, cx);
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
    }

    /// The open menu's items, top to bottom, with whether each is disabled.
    fn menu_entries(cx: &mut VisualTestContext) -> Vec<(String, bool)> {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let mut items: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
            items.sort_by(|a, b| {
                (a.bounds().origin.y)
                    .partial_cmp(&b.bounds().origin.y)
                    .unwrap()
            });
            (items.iter())
                .map(|i| {
                    (
                        i.label().unwrap_or_default().to_string(),
                        i.disabled() == Some(true),
                    )
                })
                .collect()
        })
    }

    fn menu_names(cx: &mut VisualTestContext) -> Vec<String> {
        menu_entries(cx).into_iter().map(|(n, _)| n).collect()
    }

    /// Clicks the open menu's `name` item, as a person would.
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

    fn lifecycle_at(
        workspace: &Entity<Workspace>,
        ix: usize,
        cx: &mut VisualTestContext,
    ) -> Lifecycle {
        workspace.read_with(cx, |w, cx| w.sessions[ix].read(cx).model.lifecycle)
    }

    fn focus_session(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) {
        let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(session, false, window, cx)));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn inbox_row_menu_lists_lifecycle_items_first(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_idle(1, cx);
        open_menu(open_row(0), cx);
        let names = menu_names(cx);
        assert_eq!(
            names[..6],
            [
                "Snooze",
                "Mark as Done",
                "Archive",
                "",
                "Open to the Side",
                "Rename…"
            ],
            "{names:?}"
        );
        assert!(
            names[6..]
                .iter()
                .any(|n| n == "New group with this session"),
            "{names:?}"
        );
        let shortcut = cx.update(|window, _| window.bindings_for_action(&crate::app::ToggleDone));
        assert!(!shortcut.is_empty(), "the menu's action has its shortcut");
        assert!(
            !names.iter().any(|n| n.starts_with("Wake Now")),
            "{names:?}"
        );
    }

    #[gpui_kit::test]
    fn inbox_mark_as_done_from_the_menu(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        menu_item(open_row(0), "Mark as Done", cx);
        assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Done);
        assert_eq!(section_of(0, cx), "sec-done");
        assert_eq!(row_words(0, cx), "Marked as done");
    }

    #[gpui_kit::test]
    fn inbox_done_is_disabled_while_working_or_waiting(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        focus_session(&workspace, 0, cx);
        for state in [TurnState::Working, TurnState::NeedsYou] {
            park(&workspace, 0, Lifecycle::Active, state.clone(), cx);
            open_menu(open_row(0), cx);
            click_entry("Mark as Done", cx);
            assert_eq!(
                lifecycle_at(&workspace, 0, cx),
                Lifecycle::Active,
                "menu {state:?}"
            );
            cx.simulate_keystrokes("escape");
            cx.simulate_keystrokes("secondary-e");
            assert_eq!(
                lifecycle_at(&workspace, 0, cx),
                Lifecycle::Active,
                "{state:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn inbox_done_row_offers_mark_as_active(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
        open_menu(open_row(0), cx);
        let names = menu_names(cx);
        assert!(
            names.iter().any(|n| n.starts_with("Mark as Active")),
            "{names:?}"
        );
        assert!(
            !names.iter().any(|n| n.starts_with("Mark as Done")),
            "{names:?}"
        );
        cx.simulate_keystrokes("escape");
        menu_item(open_row(0), "Mark as Active", cx);
        assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
        park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
        focus_session(&workspace, 0, cx);
        cx.simulate_keystrokes("secondary-e");
        assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
    }

    #[gpui_kit::test]
    fn inbox_snooze_is_disabled_while_waiting(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        assert!(
            menu_names(cx).iter().any(|n| n == "Custom…"),
            "the submenu opens"
        );
        cx.simulate_keystrokes("escape");
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        assert!(
            !menu_names(cx).iter().any(|n| n == "Custom…"),
            "it opens nothing"
        );
    }

    #[gpui_kit::test]
    fn inbox_snoozed_row_menu_offers_wake_now(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        park(
            &workspace,
            0,
            snoozed(crate::lifecycle::unix_now() + 3600),
            TurnState::Idle,
            cx,
        );
        open_menu(open_row(0), cx);
        let names = menu_names(cx);
        assert_eq!(names[1], "Wake Now", "{names:?}");
        cx.simulate_keystrokes("escape");
        menu_item(open_row(0), "Wake Now", cx);
        assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
    }

    #[gpui_kit::test]
    fn inbox_archive_ends_the_session(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let id = workspace.read_with(cx, |w, cx| w.sessions[0].read(cx).id.clone());
        let listed = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| w.history_rows().iter().any(|r| r.id == id))
        };
        // A listing from before the session was archived does not hold it yet.
        workspace.update(cx, |w, _| w.history.retain(|(_, r)| r.id != id));
        assert!(!listed(&workspace, cx), "History lacks it before");
        menu_item(open_row(0), "Archive", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 0);
        workspace.update(cx, |w, cx| w.refresh_history(cx));
        wait_until(cx, "the history", |cx| listed(&workspace, cx));
        press("seg-history", cx);
        assert!(
            label(("history", 0usize), cx).is_some(),
            "it lists in History"
        );
    }

    #[gpui_kit::test]
    fn inbox_close_button_is_named_archive(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_idle(1, cx);
        let (name, tip) = cx.update(|window, cx| {
            window.render_frame(cx);
            let close = window.find(("open-close", 0usize));
            (
                close.label().map(|l| l.to_string()),
                close.description().map(|d| d.to_string()),
            )
        });
        assert_eq!(name.as_deref(), Some("Archive"));
        assert_eq!(tip.as_deref(), Some("Archive"), "the tooltip");
    }

    #[gpui_kit::test]
    fn inbox_snooze_submenu_lists_the_presets(cx: &mut TestAppContext) {
        let (_workspace, cx) = with_idle(1, cx);
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        let names: Vec<String> = cx.update(|window, cx| {
            window.render_frame(cx);
            let items: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
            let left = |name: &str| {
                let found = items.iter().find(|i| i.label() == Some(name));
                found.unwrap().bounds().origin.x
            };
            let x = left("For 1 Hour");
            (items.iter())
                .filter(|i| i.bounds().origin.x == x)
                .map(|i| i.label().unwrap_or_default().to_string())
                .collect()
        });
        assert_eq!(
            names,
            [
                "For 1 Hour",
                "Until This Evening 18:00",
                "Until Tomorrow 9:00",
                "Until Monday 9:00",
                "Until Checks Finish",
                "Custom…"
            ]
        );
    }

    #[gpui_kit::test]
    fn inbox_picking_for_one_hour_snoozes_sixty_minutes(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let before = crate::lifecycle::unix_now();
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        click_entry("For 1 Hour", cx);
        let after = crate::lifecycle::unix_now();
        let Lifecycle::Snoozed { until, .. } = lifecycle_at(&workspace, 0, cx) else {
            panic!("not snoozed");
        };
        assert!((before + 3600..=after + 3600).contains(&until), "{until}");
    }

    /// The tooltip of the Snooze submenu's "Until Checks Finish", with the submenu closed again.
    fn until_checks_tip(cx: &mut VisualTestContext) -> Option<String> {
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        let tip = cx.update(|window, cx| {
            window.render_frame(cx);
            let items = window.find_all_by_role(gpui_kit::Role::MenuItem);
            (items.iter())
                .filter(|i| i.label() == Some("Until Checks Finish"))
                .find_map(|i| i.description().map(|d| d.to_string()))
        });
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("escape");
        tip
    }

    fn running_check() -> Vec<wai_settings::Check> {
        vec![wai_settings::Check {
            name: "ci".into(),
            status: wai_settings::CheckStatus::Running,
            started: None,
            finished: None,
            link: String::new(),
        }]
    }

    #[gpui_kit::test]
    fn cpr_snooze_menu_has_until_checks_finish(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        link_pr(&workspace, 0, 42, |p| p.checks = running_check(), cx);
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        let names = menu_names(cx);
        let at = |name: &str| names.iter().position(|n| n.starts_with(name)).unwrap();
        assert!(at("Until Monday") < at("Until Checks Finish"), "{names:?}");
        assert!(at("Until Checks Finish") < at("Custom…"), "{names:?}");
    }

    #[gpui_kit::test]
    fn cpr_until_checks_needs_a_pr(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        assert_eq!(
            until_checks_tip(cx).as_deref(),
            Some("Needs a pull request")
        );
        pick_snooze("Until Checks Finish", cx);
        assert_eq!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Active,
            "disabled"
        );
    }

    #[gpui_kit::test]
    fn cpr_until_checks_needs_a_running_check(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        link_pr(&workspace, 0, 42, |_| {}, cx);
        assert_eq!(until_checks_tip(cx).as_deref(), Some("No checks running"));
        pick_snooze("Until Checks Finish", cx);
        assert_eq!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Active,
            "disabled"
        );
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("escape");
        link_pr(&workspace, 0, 42, |p| p.checks = running_check(), cx);
        assert_eq!(until_checks_tip(cx), None, "a running check enables it");
    }

    #[gpui_kit::test]
    fn cpr_until_checks_snoozes_with_its_subtitle(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        link_pr(&workspace, 0, 42, |p| p.checks = running_check(), cx);
        pick_snooze("Until Checks Finish", cx);
        assert!(matches!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Snoozed { .. }
        ));
        assert_eq!(row_words(0, cx), "Until checks finish on #42");
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        assert!(session.read_with(cx, |s, _| s.pr.as_ref().unwrap().until_checks));
        assert!(label("sec-snoozed", cx).is_some(), "listed in Snoozed");
    }

    /// Opens the row menu's Snooze submenu and picks `name`.
    fn pick_snooze(name: &str, cx: &mut VisualTestContext) {
        open_menu(open_row(0), cx);
        click_entry("Snooze", cx);
        click_entry(name, cx);
    }

    #[gpui_kit::test]
    fn inbox_each_snooze_preset_sets_its_own_moment(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        let now = super::tests::pin_clock(10, 0);
        for (name, preset) in [
            ("For 1 Hour", Preset::Hour),
            ("Until This Evening", Preset::Evening),
            ("Until Tomorrow", Preset::Tomorrow),
            ("Until Monday", Preset::Monday),
        ] {
            park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
            pick_snooze(name, cx);
            let Lifecycle::Snoozed { until, .. } = lifecycle_at(&workspace, 0, cx) else {
                panic!("{name}: not snoozed");
            };
            let want = crate::lifecycle::preset_until(preset, now).unwrap();
            assert_eq!(until, want.timestamp(), "{name}");
        }
    }

    #[gpui_kit::test]
    fn inbox_evening_item_is_disabled_from_six_pm(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(1, cx);
        super::tests::pin_clock(18, 0);
        pick_snooze("Until This Evening", cx);
        assert_eq!(lifecycle_at(&workspace, 0, cx), Lifecycle::Active);
        // The menu is still there and the other presets still work.
        click_entry("Until Tomorrow", cx);
        assert!(matches!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Snoozed { .. }
        ));
        park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
        super::tests::pin_clock(17, 59);
        pick_snooze("Until This Evening", cx);
        assert!(matches!(
            lifecycle_at(&workspace, 0, cx),
            Lifecycle::Snoozed { .. }
        ));
    }

    #[test]
    fn inbox_evening_is_disabled_from_six_pm() {
        use chrono::TimeZone as _;
        let at = |h, m| {
            chrono::Local
                .with_ymd_and_hms(2026, 12, 16, h, m, 0)
                .unwrap()
        };
        let evening = |now| super::snooze_presets(now)[1];
        assert_eq!(
            evening(at(18, 0)),
            (Preset::Evening, "Until This Evening", Some("18:00"), false)
        );
        assert!(evening(at(17, 59)).3);
        assert!(super::snooze_presets(at(18, 0))[2..].iter().all(|p| p.3));
    }

    #[gpui_kit::test]
    fn inbox_badge_counts_needs_you(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(5, cx);
        assert_eq!(label("sessions-badge", cx), None);
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        park(
            &workspace,
            1,
            Lifecycle::Active,
            TurnState::Error("exit 1".into()),
            cx,
        );
        park(&workspace, 2, Lifecycle::Active, TurnState::Idle, cx);
        park(&workspace, 3, Lifecycle::Done, TurnState::NeedsYou, cx);
        park(&workspace, 4, Lifecycle::Active, TurnState::NeedsYou, cx);
        workspace.update(cx, |w, cx| {
            let session = w.sessions[4].clone();
            let ext = wai_ext::ExtId::new("ext").unwrap();
            w.hidden.insert(session.entity_id(), ext);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(label("sessions-badge", cx).as_deref(), Some("2"));
    }

    /// A starting draft that waits for the setup script's yes reads "Waiting to run setup" in
    /// Needs You, not in Drafts.
    #[gpui_kit::test]
    fn wt_waiting_setup_row_is_in_needs_you(cx: &mut TestAppContext) {
        use crate::chat::model::{ScriptAsk, ScriptKind};
        cx.executor().allow_parking(); // the fake agent is a real process
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = crate::workspace::tests::gated("", tmp.path());
        let (workspace, cx) = open(cx, settings);
        cx.simulate_keystrokes("secondary-n");
        cx.simulate_input("build it");
        cx.simulate_keystrokes("enter");
        assert_eq!(label("sec-drafts", cx).as_deref(), Some("Drafts 1"));
        let chat = workspace.read_with(cx, |w, cx| w.drafts[0].read(cx).starting.clone().unwrap());
        let (tx, _rx) = smol::channel::bounded(1);
        let ask = ScriptAsk {
            kind: ScriptKind::Setup,
            agent: "Claude".into(),
            command: "pnpm install".into(),
            block: String::new(),
            answered: None,
        };
        chat.update(cx, |c, cx| c.ask_script(ask, tx, cx));
        assert_eq!(label("sec-needs", cx).as_deref(), Some("Needs You 1"));
        assert!(label("sec-drafts", cx).is_none());
        assert_eq!(
            label(("draft-detail", 0usize), cx).as_deref(),
            Some("Waiting to run setup")
        );
        assert_eq!(
            words(&detail(&chat.read_with(cx, |c, _| c.model.clone()), 0)),
            "Waiting to run setup"
        );
        std::fs::write(&gate, "").unwrap();
    }

    mod nesting {
        use super::super::{Bucket, Bucket::*, NestedRow, Nesting, Rail::*, nest};

        /// The capture's sessions in open order: 0 Fix flaky ext_host tests, 1 Release notes (4
        /// children), 2 fixes section, 3 Check the fix links, 4 Familiar section, 5 extensions
        /// section, 6 Palette fuzzy ranking, 7 Theme import, 8 Updater retries, 9 Routines.
        const OPENERS: [Option<usize>; 10] = [
            None,
            None,
            Some(1),
            Some(2),
            Some(1),
            Some(1),
            None,
            None,
            None,
            None,
        ];
        const BUCKETS: [Bucket; 10] = [
            Needs, Working, Working, Active, Needs, Active, Needs, Working, Active, Active,
        ];

        fn capture() -> Nesting {
            let list: Vec<_> = (0..10).map(|ix| (ix, BUCKETS[ix])).collect();
            nest(&list, |ix| OPENERS[ix], |ix| BUCKETS[ix] == Needs)
        }

        fn shape(rows: &[NestedRow]) -> Vec<(usize, usize)> {
            rows.iter().map(|r| (r.ix, r.depth)).collect()
        }

        #[test]
        fn r06_children_nest_under_their_opener() {
            let nesting = capture();
            let working = &nesting[Working as usize];
            assert_eq!(
                shape(working),
                [(1, 0), (2, 1), (3, 2), (4, 1), (5, 1), (7, 0)]
            );
            assert_eq!(
                working.iter().map(|r| r.rails.clone()).collect::<Vec<_>>(),
                [
                    vec![],
                    vec![Line],
                    vec![Line, End],
                    vec![Line],
                    vec![End],
                    vec![]
                ]
            );
            assert_eq!(
                working.iter().map(|r| r.stem).collect::<Vec<_>>(),
                [true, true, false, false, false, false]
            );
            assert_eq!(working[2].opener, Some(2));
            assert_eq!(working[0].opener, None);

            let chain: Vec<_> = (0..4).map(|ix| (ix, Working)).collect();
            let deep = nest(&chain, |ix| ix.checked_sub(1), |_| false);
            assert_eq!(
                shape(&deep[Working as usize]),
                [(0, 0), (1, 1), (2, 2), (3, 3)]
            );
            assert_eq!(deep[Working as usize][3].rails, [Gap, Gap, End]);
            assert_eq!(deep[Working as usize][1].rails, [End]);
        }

        #[test]
        fn r06_siblings_in_open_order() {
            let list = [(3, Active), (0, Active), (2, Active), (1, Active)];
            let nesting = nest(&list, |ix| (ix > 0).then_some(0), |_| false);
            assert_eq!(
                shape(&nesting[Active as usize]),
                [(0, 0), (1, 1), (2, 1), (3, 1)]
            );
        }

        #[test]
        fn r06_needing_child_also_shows_in_needs_you() {
            let nesting = capture();
            let needs = &nesting[Needs as usize];
            assert_eq!(shape(needs), [(0, 0), (4, 0), (6, 0)]);
            assert_eq!(
                needs.iter().map(|r| r.again).collect::<Vec<_>>(),
                [false, true, false]
            );
            assert_eq!(needs[1].opener, Some(1));
            assert!(
                nesting[Working as usize]
                    .iter()
                    .any(|r| r.ix == 4 && r.depth == 1),
                "and it stays under its opener"
            );
        }

        #[test]
        fn r06_needing_family_shows_once() {
            let list = [(0, Needs), (1, Needs)];
            let nesting = nest(&list, |ix| (ix == 1).then_some(0), |_| true);
            let needs = &nesting[Needs as usize];
            assert_eq!(shape(needs), [(0, 0), (1, 1)]);
            assert!(needs.iter().all(|r| !r.again));
        }

        #[test]
        fn r06_counts_include_nested_rows() {
            let nesting = capture();
            let counts: Vec<_> = nesting.iter().map(Vec::len).collect();
            assert_eq!(counts, [3, 6, 2, 0, 0]);
        }

        #[test]
        fn r06_orphan_moves_up_keeping_its_children() {
            // Session 1 closed: 2 was opened by it and 3 by 2.
            let list = [(0, Working), (2, Active), (3, Active)];
            let opener = |ix: usize| match ix {
                2 => Some(1),
                3 => Some(2),
                _ => None,
            };
            let nesting = nest(&list, opener, |_| false);
            assert_eq!(shape(&nesting[Working as usize]), [(0, 0)]);
            assert_eq!(shape(&nesting[Active as usize]), [(2, 0), (3, 1)]);
            assert_eq!(nesting[Active as usize][1].rails, [End]);
        }

        #[test]
        fn r06_child_of_unlisted_opener_is_a_root() {
            let list = [(4, Done)];
            let nesting = nest(&list, |_| Some(99), |_| false);
            assert_eq!(shape(&nesting[Done as usize]), [(4, 0)]);
            assert_eq!(nesting[Done as usize][0].opener, None);
        }
    }

    /// Session `child` was opened by session `opener`.
    fn opened_by(
        workspace: &Entity<Workspace>,
        child: usize,
        opener: usize,
        cx: &mut VisualTestContext,
    ) {
        workspace.update(cx, |w, cx| {
            let id = w.sessions[opener].read(cx).id.clone();
            w.sessions[child].update(cx, |s, _| s.opened_by = Some(id));
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn bounds_of(
        id: impl Into<ElementId>,
        cx: &mut VisualTestContext,
    ) -> Option<gpui_kit::Bounds<Pixels>> {
        let id = id.into();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).map(|found| found.bounds())
        })
    }

    /// Three working sessions: 0 opened 1, and 1 opened 2.
    fn chain(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = with_idle(3, cx);
        for ix in 0..3 {
            park(&workspace, ix, Lifecycle::Active, TurnState::Working, cx);
        }
        opened_by(&workspace, 1, 0, cx);
        opened_by(&workspace, 2, 1, cx);
        (workspace, cx)
    }

    #[gpui_kit::test]
    fn r06_nested_rows_step_in_with_lines(cx: &mut TestAppContext) {
        let (_workspace, cx) = chain(cx);
        let x = |ix: usize, cx: &mut VisualTestContext| {
            bounds_of(("open-glyph", ix), cx).unwrap().origin.x
        };
        let root = x(0, cx);
        assert_eq!(x(1, cx) - root, px(22.), "a child, one level in");
        assert_eq!(x(2, cx) - root, px(44.), "a grandchild, two levels in");

        let row = |ix: usize, cx: &mut VisualTestContext| bounds_of(("open-row", ix), cx).unwrap();
        let (r0, r1, r2) = (row(0, cx), row(1, cx), row(2, cx));
        let stem = bounds_of(("row-stem", 0usize), cx).unwrap();
        assert_eq!(
            stem.origin.x - r0.origin.x,
            px(16.),
            "the stem under the glyph"
        );
        assert_eq!(stem.origin.y - r0.origin.y, px(32.));
        assert_eq!(stem.size.width, px(1.));
        assert_eq!(stem.bottom(), r0.bottom(), "down to the next row");
        assert!(
            bounds_of(("row-stem", 2usize), cx).is_none(),
            "no children, no stem"
        );

        let tick = bounds_of(("row-tick", 1usize), cx).unwrap();
        assert_eq!(tick.origin.x - r1.origin.x, px(16.));
        assert_eq!(tick.origin.y - r1.origin.y, px(22.));
        assert_eq!((tick.size.width, tick.size.height), (px(12.), px(1.)));

        // Row 1 is the last child of 0, row 2 the last of 1.
        let rail = bounds_of(("row-rail", 8usize + 1), cx).unwrap();
        assert_eq!(rail.origin.x - r1.origin.x, px(16.), "the level 1 rail");
        assert_eq!(rail.size.height, px(22.), "the last child's rail is short");
        assert!(
            bounds_of(("row-rail", 2usize * 8 + 1), cx).is_none(),
            "no line past a last child"
        );
        let rail = bounds_of(("row-rail", 2usize * 8 + 2), cx).unwrap();
        assert_eq!(rail.origin.x - r2.origin.x, px(38.), "the level 2 rail");
        assert_eq!(rail.size.height, px(22.));
        let tick = bounds_of(("row-tick", 2usize), cx).unwrap();
        assert_eq!(tick.origin.x - r2.origin.x, px(38.));
        assert!(
            bounds_of(("row-tick", 0usize), cx).is_none(),
            "a root has no tick"
        );
    }

    #[gpui_kit::test]
    fn r06_child_row_keeps_its_parts(cx: &mut TestAppContext) {
        let (workspace, cx) = chain(cx);
        workspace.update(cx, |w, cx| {
            w.sessions[1].update(cx, |s, _| s.since = Some(std::time::Instant::now()));
            cx.notify();
        });
        let agent = workspace.read_with(cx, |w, cx| {
            wai_settings::agent_label(&w.sessions[1].read(cx).agent)
        });
        assert_eq!(label(("open", 1usize), cx).as_deref(), Some("Session 1"));
        assert!(label(("open-glyph", 1usize), cx).is_some(), "its glyph");
        assert!(label(("open-detail", 1usize), cx).is_some(), "its subtitle");
        assert!(label(("open-age", 1usize), cx).is_some(), "its time");
        assert_eq!(label(("open-agent", 1usize), cx), Some(agent), "its agent");
    }

    #[gpui_kit::test]
    fn r06_child_row_hover_names_its_opener(cx: &mut TestAppContext) {
        let (_workspace, cx) = chain(cx);
        let tip = |ix: usize, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let row = window.find(("open", ix));
                row.description().map(|d| d.to_string())
            })
        };
        assert_eq!(tip(1, cx).as_deref(), Some("Started by Session 0"));
        assert_eq!(tip(2, cx).as_deref(), Some("Started by Session 1"));
        assert_eq!(tip(0, cx), None, "a session nobody opened has none");
    }

    #[gpui_kit::test]
    fn r06_needs_you_shows_the_child_again(cx: &mut TestAppContext) {
        let (workspace, cx) = chain(cx);
        park(&workspace, 1, Lifecycle::Active, TurnState::NeedsYou, cx);
        let again = super::AGAIN + 1;
        assert_eq!(label(("open", again), cx).as_deref(), Some("Session 1"));
        assert_eq!(section_of(again, cx), "sec-needs");
        assert_eq!(
            section_of(1, cx),
            "sec-working",
            "and still under its opener"
        );
        assert!(
            bounds_of(("row-tick", again), cx).is_none(),
            "the second row has no lines"
        );
        assert_eq!(
            bounds_of(("open-glyph", again), cx).unwrap().origin.x,
            bounds_of(("open-glyph", 0usize), cx).unwrap().origin.x,
            "at the top level"
        );
    }

    #[gpui_kit::test]
    fn r06_section_count_counts_nested_rows(cx: &mut TestAppContext) {
        let (workspace, cx) = chain(cx);
        assert_eq!(label("sec-working", cx).as_deref(), Some("Working 3"));
        park(&workspace, 1, Lifecycle::Active, TurnState::NeedsYou, cx);
        park(&workspace, 2, Lifecycle::Active, TurnState::Idle, cx);
        assert_eq!(label("sec-working", cx).as_deref(), Some("Working 3"));
        assert_eq!(label("sec-needs", cx).as_deref(), Some("Needs You 1"));
        assert!(
            label("sec-active", cx).is_none(),
            "the idle grandchild nests, too"
        );
    }

    #[gpui_kit::test]
    fn r06_snoozed_opener_keeps_its_working_child(cx: &mut TestAppContext) {
        let (workspace, cx) = with_idle(2, cx);
        opened_by(&workspace, 1, 0, cx);
        park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
        park(&workspace, 1, Lifecycle::Active, TurnState::Working, cx);
        assert_eq!(label("sec-snoozed", cx).as_deref(), Some("Snoozed 2"));
        assert!(label("sec-working", cx).is_none());
        assert_eq!(section_of(1, cx), "sec-snoozed");
        assert_eq!(
            label(("open-glyph", 1usize), cx).as_deref(),
            Some("Working")
        );
    }
    mod r15_rows {
        use std::time::{Duration, Instant};

        use wai_agent::SubagentState::{self, Done, Failed, NeedsYou, Running, Stopped};

        use super::super::{
            Bucket, Child, Entry, IDLE_AFTER, child_count, child_rows, chip_dot, lay_out, nest,
            section_count,
        };
        use crate::chat::ChatModel;
        use crate::chat::model::Subagent;
        use crate::lifecycle::Lifecycle;

        /// A subagent whose last event came `quiet` seconds before `now`.
        fn sub(id: &str, state: SubagentState, quiet: u64, now: Instant) -> Subagent {
            Subagent {
                id: id.into(),
                title: id.to_uppercase(),
                kind: None,
                state,
                used: None,
                started: now - Duration::from_secs(600),
                ended: None,
                turn: 1,
                said: Vec::new(),
                plan: Vec::new(),
                can_stop: false,
                last_event: now - Duration::from_secs(quiet),
            }
        }

        fn model(subs: Vec<Subagent>) -> ChatModel {
            ChatModel {
                subagents: subs,
                ..ChatModel::default()
            }
        }

        fn ids(rows: &[Child]) -> Vec<String> {
            rows.iter()
                .map(|c| match c {
                    Child::Sub(id) => id.clone(),
                    Child::Fold(n) => format!("fold {n}"),
                })
                .collect()
        }

        #[test]
        fn r15_rows_follow_announcement_order_active_first() {
            let now = Instant::now();
            let m = model(vec![
                sub("a", Running, 90, now),
                sub("b", Running, 5, now),
                sub("c", NeedsYou, 5, now),
                sub("d", Running, 0, now),
            ]);
            // a is idle (alone), so it follows the active b, c and d, each in announcement order.
            assert_eq!(ids(&child_rows(&m, now, false)), ["b", "c", "d", "a"]);
        }

        #[test]
        fn r15_no_rows_for_done_snoozed_or_exited() {
            let now = Instant::now();
            let settled = model(vec![
                sub("a", Done, 0, now),
                sub("b", Stopped, 0, now),
                sub("c", Failed, 0, now),
                sub("d", Running, 0, now),
            ]);
            assert_eq!(ids(&child_rows(&settled, now, false)), ["d"]);
            for lifecycle in [Lifecycle::Done, Lifecycle::Snoozed { until: 9, at: 0 }] {
                let mut m = settled.clone();
                m.lifecycle = lifecycle;
                assert!(child_rows(&m, now, true).is_empty());
                assert_eq!(child_count(&m), 0);
                assert_eq!(chip_dot(&m, now), None);
            }
        }

        #[test]
        fn r15_agent_exit_removes_the_rows() {
            let now = Instant::now();
            let mut m = model(vec![sub("a", Running, 0, now), sub("b", NeedsYou, 0, now)]);
            assert_eq!(ids(&child_rows(&m, now, false)), ["a", "b"]);
            m.on_exited(None);
            assert!(child_rows(&m, now, false).is_empty());
            assert_eq!(child_count(&m), 0);
        }

        #[test]
        fn r15_section_count_ignores_subagent_rows() {
            let now = Instant::now();
            let m = model(vec![sub("a", Running, 0, now), sub("b", Running, 0, now)]);
            let list = [(0, Bucket::Working), (1, Bucket::Working)];
            let [_, working, ..] = nest(&list, |_| None, |_| false);
            let lines = lay_out(&working, |_| child_rows(&m, now, true));
            assert_eq!(lines.len(), 6, "two sessions, each with two subagent rows");
            assert_eq!(section_count(&working, 0), 2);
            assert_eq!(section_count(&working, 1), 3, "a waiting draft counts");
        }

        #[test]
        fn r15_two_idle_fold_into_one_row() {
            let now = Instant::now();
            let m = model(vec![
                sub("a", Running, 61, now),
                sub("b", Running, 1, now),
                sub("c", Running, 60, now),
                sub("d", Running, 300, now),
            ]);
            assert_eq!(ids(&child_rows(&m, now, false)), ["b", "fold 3"]);
            assert_eq!(
                ids(&child_rows(&m, now, true)),
                ["b", "fold 3", "a", "c", "d"]
            );
            assert_eq!(IDLE_AFTER, Duration::from_secs(60));
        }

        #[test]
        fn r15_lone_idle_stays_a_row() {
            let now = Instant::now();
            let m = model(vec![sub("a", Running, 120, now), sub("b", Running, 0, now)]);
            assert_eq!(ids(&child_rows(&m, now, false)), ["b", "a"]);
            let only = model(vec![sub("a", Running, 120, now)]);
            assert_eq!(ids(&child_rows(&only, now, false)), ["a"]);
        }

        #[test]
        fn r15_chip_dot_shows_the_most_urgent_child() {
            let now = Instant::now();
            let both = model(vec![sub("a", Running, 0, now), sub("b", NeedsYou, 0, now)]);
            assert_eq!(chip_dot(&both, now), Some(NeedsYou));
            let running = model(vec![sub("a", Running, 0, now), sub("b", Running, 200, now)]);
            assert_eq!(chip_dot(&running, now), Some(Running));
            let idle = model(vec![
                sub("a", Running, 70, now),
                sub("b", Running, 200, now),
            ]);
            assert_eq!(chip_dot(&idle, now), None);
            assert_eq!(child_count(&idle), 2, "the chip still counts idle ones");
            assert_eq!(chip_dot(&model(Vec::new()), now), None);
        }

        #[test]
        fn r15_nested_sessions_draw_before_subagent_rows() {
            let now = Instant::now();
            // 0 opened 1 and 2; 1 opened 3.
            let list = [
                (0, Bucket::Active),
                (1, Bucket::Active),
                (2, Bucket::Active),
                (3, Bucket::Active),
            ];
            let opener = |ix| match ix {
                1 | 2 => Some(0),
                3 => Some(1),
                _ => None,
            };
            let [_, _, rows, ..] = nest(&list, opener, |_| false);
            let m = model(vec![sub("x", Running, 0, now)]);
            let lines = lay_out(&rows, |ix| match ix {
                0 => child_rows(&m, now, false),
                _ => Vec::new(),
            });
            let order: Vec<String> = lines
                .iter()
                .map(|e| match e {
                    Entry::Session(r) => format!("session {}", r.ix),
                    Entry::Child(parent, c, _) => {
                        format!("child {} {}", parent.ix, ids(std::slice::from_ref(c))[0])
                    }
                })
                .collect();
            assert_eq!(
                order,
                [
                    "session 0",
                    "session 1",
                    "session 3",
                    "session 2",
                    "child 0 x"
                ]
            );
        }

        #[test]
        fn r15_nested_stay_visible_and_count_counts_subagents_only() {
            let now = Instant::now();
            let list = [(0, Bucket::Active), (1, Bucket::Active)];
            let [_, _, rows, ..] = nest(&list, |ix| (ix == 1).then_some(0), |_| false);
            let m = model(vec![sub("x", Running, 0, now), sub("y", Running, 0, now)]);
            // Rows hidden: no subagent entry, and the nested session still draws.
            let hidden = lay_out(&rows, |_| Vec::new());
            assert_eq!(hidden.len(), 2);
            assert!(hidden.iter().all(|e| matches!(e, Entry::Session(_))));
            // The chip counts the two subagents, not the nested session.
            assert_eq!(child_count(&m), 2);
            let shown = lay_out(&rows, |ix| match ix {
                0 => child_rows(&m, now, false),
                _ => Vec::new(),
            });
            assert_eq!(shown.len(), 4);
        }
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_subtitle_has_no_subagent_extra(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        let before = label(("open-detail", 0usize), cx);
        for id in ["a", "b"] {
            session.update(cx, |s, cx| {
                s.handle_event(
                    &SessionEvent::Subagent(wai_agent::SubagentPatch {
                        id: id.into(),
                        title: Some(id.into()),
                        state: Some(wai_agent::SubagentState::Running),
                        ..Default::default()
                    }),
                    cx,
                )
            });
        }
        cx.run_until_parked();
        let after = label(("open-detail", 0usize), cx);
        assert!(before.is_some());
        assert_eq!(after, before, "no \"2 subagents\" in the line's name");
        assert!(!after.unwrap().contains("subagent"));
    }
    /// A started session whose subagent rows are shown, with `subs` announced.
    #[cfg(unix)]
    fn with_subagents<'a>(
        subs: &[(&str, wai_agent::SubagentState)],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ChatSession>,
        &'a mut VisualTestContext,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, _| s.subagents_open = true);
        for (id, state) in subs {
            patch(&session, id, *state, cx);
        }
        (workspace, session, cx)
    }

    #[cfg(unix)]
    fn patch(
        session: &Entity<ChatSession>,
        id: &str,
        state: wai_agent::SubagentState,
        cx: &mut VisualTestContext,
    ) {
        let event = SessionEvent::Subagent(wai_agent::SubagentPatch {
            id: id.into(),
            title: Some(id.to_uppercase()),
            state: Some(state),
            ..Default::default()
        });
        session.update(cx, |s, cx| s.handle_event(&event, cx));
        cx.run_until_parked();
    }

    #[cfg(unix)]
    fn sub_row(n: usize) -> (&'static str, usize) {
        ("sub-row", n)
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_running_subagents_get_child_rows(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::{Done, NeedsYou, Running};
        let (_workspace, session, cx) =
            with_subagents(&[("a", Running), ("b", NeedsYou), ("c", Done)], cx);
        assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
        assert_eq!(label(sub_row(1), cx).as_deref(), Some("B"));
        assert_eq!(label(sub_row(2), cx), None, "a Done subagent has no row");
        patch(&session, "a", Done, cx);
        assert_eq!(label(sub_row(0), cx).as_deref(), Some("B"), "its row left");
        assert_eq!(label(sub_row(1), cx), None);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_child_rows_step_in_with_a_line(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (_workspace, _session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
        let x = |id: (&'static str, usize), cx: &mut VisualTestContext| {
            bounds_of(id, cx).expect("drawn").origin.x
        };
        assert_eq!(
            x(("sub-glyph", 0usize), cx) - x(("open-glyph", 0), cx),
            px(22.),
            "one step in"
        );
        assert!(
            bounds_of(("row-stem", 0usize), cx).is_some(),
            "hangs from the session"
        );
        assert!(bounds_of(("sub-tick", 0usize), cx).is_some());
        assert!(bounds_of(("sub-tick", 1usize), cx).is_some());
        // The first row's line goes on to the next row; the last ends at its tick.
        let h = |ix: usize, cx: &mut VisualTestContext| {
            bounds_of(("sub-rail", ix * 8 + 1), cx).map(|b| b.size.height)
        };
        assert_eq!(h(0, cx), Some(px(24.)), "goes on");
        assert_eq!(h(1, cx), Some(px(12.)), "ends at its tick");
        let stem = bounds_of(("row-stem", 0usize), cx).unwrap();
        let first = bounds_of(sub_row(0), cx).unwrap();
        assert_eq!(stem.bottom(), first.top(), "the stem meets the first row");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_child_row_is_one_24pt_line(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (_workspace, _session, cx) = with_subagents(&[("a", Running)], cx);
        assert_eq!(bounds_of(sub_row(0), cx).unwrap().size.height, px(24.));
        assert!(label(("open-agent", 1usize), cx).is_none(), "no agent tag");
        assert!(
            label(("open-detail", 1usize), cx).is_none(),
            "no second line"
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_running_glyph_spins_and_needs_you_shows_the_hand(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::{NeedsYou, Running};
        let (_workspace, _session, cx) = with_subagents(&[("a", Running), ("b", NeedsYou)], cx);
        assert_eq!(label(("sub-glyph", 0usize), cx).as_deref(), Some("Running"));
        assert_eq!(
            label(("sub-glyph", 1usize), cx).as_deref(),
            Some("Needs you")
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_glyph_mapping_is_one_table(cx: &mut TestAppContext) {
        use super::SubGlyph::{self, *};
        use wai_agent::SubagentState::{NeedsYou, Running};
        let (_workspace, cx) = open(cx, fake_settings(""));
        cx.update(|_, cx| {
            let look = |g: SubGlyph| (g.name(), g.opacity(), g.tone(cx));
            assert_eq!(SubGlyph::of(Running, false), Spinner);
            assert_eq!(SubGlyph::of(NeedsYou, false), Hand);
            assert_eq!(SubGlyph::of(NeedsYou, true), Hand, "needing you beats idle");
            assert_eq!(SubGlyph::of(Running, true), Idle);
            assert_eq!(look(Spinner), ("Running", 1., crate::aurora::ceu(cx)));
            assert_eq!(look(Hand), ("Needs you", 1., crate::aurora::brasa(cx)));
            assert_eq!(look(Idle), ("Idle", 1., crate::aurora::borda_forte(cx)));
            assert_eq!(look(Fold), ("Idle", 0.6, crate::aurora::borda_forte(cx)));
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_each_state_draws_its_own_glyph(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::{NeedsYou, Running};
        let (workspace, session, cx) = with_subagents(
            &[
                ("a", Running),
                ("b", NeedsYou),
                ("c", Running),
                ("d", Running),
            ],
            cx,
        );
        go_quiet(&workspace, &session, &["c", "d"], cx);
        let drawn = |id: (&'static str, usize), cx: &mut VisualTestContext| bounds_of(id, cx);
        assert!(
            drawn(("sub-glyph-spinner", 0), cx).is_some(),
            "running spins"
        );
        assert!(drawn(("sub-glyph-dot", 0), cx).is_none());
        assert!(
            drawn(("sub-glyph-spinner", 1), cx).is_none(),
            "the hand is no spinner"
        );
        assert!(drawn(("sub-glyph-dot", 1), cx).is_none());
        assert_eq!(
            label(("sub-glyph", 1usize), cx).as_deref(),
            Some("Needs you")
        );
        let fold = drawn(("sub-fold-glyph", 2), cx).unwrap();
        let dot = drawn(("sub-glyph-dot", 2), cx).expect("the fold's glyph has a centre dot");
        assert_eq!(dot.size, size(px(7.), px(7.)));
        assert_eq!(dot.center(), fold.center(), "the dot sits at the centre");
        assert!(drawn(("sub-glyph-spinner", 2), cx).is_none());
    }

    #[test]
    fn r15_age_counts_from_start() {
        let t = Instant::now();
        let at = |s: u64| super::sub_age(t, t + Duration::from_secs(s));
        assert_eq!(
            [0, 42, 65, 130, 3599, 3600].map(at),
            ["0:00", "0:42", "1:05", "2:10", "59:59", "1h"]
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_age_counts_from_start_and_refreshes_every_30s(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (_workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        let now = cx.executor().now();
        session.update(cx, |s, _| {
            s.model.subagents[0].started = now - Duration::from_secs(125);
        });
        let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
        let seen = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = seen.clone();
        cx.update(|_, cx| {
            cx.observe(&line, move |_, _| count.set(count.get() + 1))
                .detach()
        });
        let age = line.read_with(cx, |l, _| l.element("age"));
        cx.executor().advance_clock(Duration::from_secs(29));
        cx.run_until_parked();
        assert_eq!(seen.get(), 0, "not yet");
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(seen.get(), 1, "at 30 s");
        cx.executor().advance_clock(Duration::from_secs(30));
        cx.run_until_parked();
        assert_eq!(seen.get(), 2, "and every 30 s after");
        assert_eq!(label(age.clone(), cx).as_deref(), Some("3:05"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_child_row_tooltips(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (_workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        session.update(cx, |s, cx| {
            let said = SessionEvent::SubagentSaid {
                id: "a".into(),
                thought: false,
                text: "first\nlooking at the sidebar".into(),
            };
            s.handle_event(&said, cx);
        });
        cx.run_until_parked();
        let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
        let id = line.read_with(cx, |l, _| l.element("line"));
        let tip = |id: ElementId, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).description().map(|d| d.to_string())
            })
        };
        assert_eq!(
            tip(id.into(), cx).as_deref(),
            Some("A - looking at the sidebar"),
            "the whole line"
        );
        assert_eq!(
            tip(("sub-glyph", 0usize).into(), cx).as_deref(),
            Some("Running")
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_started_by_tooltip_stays(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, cx) = with_idle(2, cx);
        opened_by(&workspace, 1, 0, cx);
        let parent = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        parent.update(cx, |s, _| s.subagents_open = true);
        patch(&parent, "a", Running, cx);
        assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
        let tip = cx.update(|window, cx| {
            window.render_frame(cx);
            window
                .find(("open", 1usize))
                .description()
                .map(|d| d.to_string())
        });
        assert_eq!(tip.as_deref(), Some("Started by Session 0"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_detail_and_age_are_a_view_of_their_own(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
        let (sidebar, own) = (
            std::rc::Rc::new(std::cell::Cell::new(0)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
        );
        let (a, b) = (sidebar.clone(), own.clone());
        cx.update(|_, cx| {
            cx.observe(&workspace, move |_, _| a.set(a.get() + 1))
                .detach();
            cx.observe(&line, move |_, _| b.set(b.get() + 1)).detach();
        });
        session.update(cx, |s, cx| {
            let said = SessionEvent::SubagentSaid {
                id: "a".into(),
                thought: false,
                text: "reading".into(),
            };
            s.handle_event(&said, cx);
        });
        cx.run_until_parked();
        assert_eq!(sidebar.get(), 0, "the sidebar is not rebuilt");
        assert!(own.get() >= 1, "the row's own view repaints");
        let id = line.read_with(cx, |l, _| l.element("line"));
        assert_eq!(label(id, cx).as_deref(), Some("A - reading"));
    }
    /// Makes subagent `ids` of `session` silent for two minutes, and has the sidebar rebuilt.
    #[cfg(unix)]
    fn go_quiet(
        workspace: &Entity<Workspace>,
        session: &Entity<ChatSession>,
        ids: &[&str],
        cx: &mut VisualTestContext,
    ) {
        let now = cx.executor().now();
        session.update(cx, |s, _| {
            for sub in s
                .model
                .subagents
                .iter_mut()
                .filter(|a| ids.contains(&&*a.id))
            {
                sub.last_event = now - Duration::from_secs(120);
            }
        });
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_needs_you_subagent_adds_no_needs_you_row(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::NeedsYou;
        let (_w, session, cx) = with_subagents(&[("a", NeedsYou)], cx);
        session.update(cx, |s, cx| {
            s.model.on_permission(request("Edit", true, Some("a")));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(section_of(0, cx), "sec-needs");
        assert_eq!(label("sec-needs", cx).as_deref(), Some("Needs You 1"));
        assert!(label(("open-detail", super::AGAIN), cx).is_none());
        assert!(bounds_of(open_row(super::AGAIN), cx).is_none());
        let row = row_words(0, cx);
        assert!(row.starts_with("A wants to edit "), "{row:?}");
        assert_eq!(
            label(("sub-glyph", 0usize), cx).as_deref(),
            Some("Needs you")
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_fold_click_toggles_and_is_remembered(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) =
            with_subagents(&[("a", Running), ("b", Running), ("c", Running)], cx);
        go_quiet(&workspace, &session, &["b", "c"], cx);
        // a, then the fold (key 1); b and c stay folded.
        assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
        assert_eq!(
            label(("sub-fold", 1usize), cx).as_deref(),
            Some("Show 2 idle subagents")
        );
        assert_eq!(label(sub_row(2), cx), None, "folded");
        press(("sub-fold", 1usize), cx);
        assert_eq!(
            label(("sub-fold", 1usize), cx).as_deref(),
            Some("Hide 2 idle subagents")
        );
        assert_eq!(label(sub_row(2), cx).as_deref(), Some("B"));
        assert_eq!(label(sub_row(3), cx).as_deref(), Some("C"));
        assert_eq!(label(("sub-glyph", 2usize), cx).as_deref(), Some("Idle"));
        // Hiding the session's rows and showing them again keeps the fold open.
        press(("open-chip", 0usize), cx);
        assert_eq!(label(sub_row(0), cx), None);
        press(("open-chip", 0usize), cx);
        assert_eq!(label(sub_row(2), cx).as_deref(), Some("B"), "remembered");
        // Another session has its own.
        let other = start_now(&workspace, cx);
        assert!(!other.read_with(cx, |s, _| s.idle_open));
        assert!(session.read_with(cx, |s, _| s.idle_open));
        press(("sub-fold", 1usize), cx);
        assert_eq!(label(sub_row(2), cx), None, "folded again");
    }

    /// SR-12, SR-32, SR-33: the executor's clock alone folds a silent subagent: its row leaves,
    /// the fold row comes, and nothing back-dates an event or notifies by hand.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_the_timer_alone_folds_a_silent_subagent(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (_workspace, _session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
        assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
        assert_eq!(label(sub_row(1), cx).as_deref(), Some("B"));
        assert_eq!(label(("sub-fold", 0usize), cx), None, "nothing is idle yet");
        cx.executor().advance_clock(Duration::from_secs(59));
        cx.run_until_parked();
        assert_eq!(label(("sub-fold", 0usize), cx), None, "59 s is not 60");
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(
            label(("sub-fold", 0usize), cx).as_deref(),
            Some("Show 2 idle subagents")
        );
        assert_eq!(label(sub_row(1), cx), None, "the rows left for the fold");
    }

    /// SR-23, SR-33: a folded or hidden subagent has no line and no age timer.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_only_shown_rows_have_a_line(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (_workspace, session, cx) =
            with_subagents(&[("a", Running), ("b", Running), ("c", Running)], cx);
        let lines = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| {
                let mut ids: Vec<_> = s.sub_lines.keys().cloned().collect();
                ids.sort();
                ids
            })
        };
        assert_eq!(lines(cx), ["a", "b", "c"]);
        cx.executor().advance_clock(Duration::from_secs(59));
        patch(&session, "a", Running, cx);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(lines(cx), ["a"], "b and c are folded");
        press(("sub-fold", 1usize), cx);
        assert_eq!(lines(cx), ["a", "b", "c"], "unfolding shows them");
        press(("sub-fold", 1usize), cx);
        assert_eq!(lines(cx), ["a"], "folding drops it");
        press(("open-chip", 0usize), cx);
        assert_eq!(lines(cx), Vec::<String>::new(), "hidden: none");
        press(("open-chip", 0usize), cx);
        assert_eq!(lines(cx), ["a"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_fold_row_look(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
        go_quiet(&workspace, &session, &["a", "b"], cx);
        assert_eq!(
            bounds_of(("sub-fold", 0usize), cx).unwrap().size.height,
            px(24.)
        );
        let row = bounds_of(("sub-fold", 0usize), cx).unwrap();
        let glyph = bounds_of(("sub-fold-glyph", 0usize), cx).unwrap();
        let chevron = bounds_of(("sub-fold-chevron", 0usize), cx).unwrap();
        assert_eq!(
            glyph.origin.x - row.origin.x,
            px(8. + 22. + 1.),
            "one step in"
        );
        assert!(
            chevron.right() > row.right() - px(24.),
            "the chevron is at the right"
        );
        assert_eq!(super::IDLE_GLYPH_OPACITY, 0.6, "a muted glyph at 60%");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_parent_chip_shows_chevron_and_count(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::{NeedsYou, Running};
        let (workspace, session, cx) = with_subagents(&[("a", Running), ("b", NeedsYou)], cx);
        session.update(cx, |s, _| s.subagents_open = false);
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let chip = ("open-chip", 0usize);
        assert_eq!(label(chip, cx).as_deref(), Some("Show 2 subagents"));
        assert_eq!(label(("open-more", 0usize), cx).as_deref(), Some("+2"));
        assert_eq!(
            label(("open-dot", 0usize), cx).as_deref(),
            Some("Needs you")
        );
        let x = |id: (&'static str, usize), cx: &mut VisualTestContext| {
            bounds_of(id, cx).unwrap().origin.x
        };
        assert!(
            x(("open-chevron", 0), cx) < x(("open-dot", 0), cx)
                && x(("open-dot", 0), cx) < x(("open-more", 0), cx),
            "chevron, dot, +N"
        );
        press(chip, cx);
        assert_eq!(label(chip, cx).as_deref(), Some("Hide 2 subagents"));
        assert_eq!(
            label(("open-more", 0usize), cx),
            None,
            "no count while shown"
        );
        assert_eq!(label(("open-dot", 0usize), cx), None, "no dot while shown");
        // Only a subagent's chip: a session with none has no chip.
        let plain = start_now(&workspace, cx);
        assert!(plain.read_with(cx, |s, _| s.model.subagents.is_empty()));
        assert_eq!(label(("open-chip", 1usize), cx), None);
        // The dot shows nothing when every child is idle.
        patch(&session, "b", Running, cx);
        go_quiet(&workspace, &session, &["a", "b"], cx);
        press(chip, cx);
        assert_eq!(label(("open-more", 0usize), cx).as_deref(), Some("+2"));
        assert_eq!(label(("open-dot", 0usize), cx), None, "every child is idle");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_rows_start_hidden_and_chevron_toggles(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        patch(&session, "a", Running, cx);
        assert!(!session.read_with(cx, |s, _| s.subagents_open));
        assert_eq!(label(sub_row(0), cx), None, "hidden at first");
        assert_eq!(label(("open-more", 0usize), cx).as_deref(), Some("+1"));
        press(("open-chip", 0usize), cx);
        assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
        press(("open-chip", 0usize), cx);
        assert_eq!(label(sub_row(0), cx), None);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_hidden_rows_are_not_built(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
        let id = line.read_with(cx, |l, _| l.element("line"));
        assert!(label(id.clone(), cx).is_some(), "built while shown");
        session.update(cx, |s, _| s.subagents_open = false);
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(label(sub_row(0), cx), None);
        assert_eq!(label(id, cx), None, "its view is not drawn either");
        assert_eq!(label(("sub-glyph", 0usize), cx), None);
    }

    /// The session the focused pane shows, and each pane's session, for the open-the-subagent tests.
    #[cfg(unix)]
    fn shown(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Vec<Option<gpui_kit::EntityId>> {
        workspace.read_with(cx, |w, _| {
            (w.panes.iter())
                .map(|p| p.session().map(|s| s.entity_id()))
                .collect()
        })
    }

    #[cfg(unix)]
    fn drawer_of(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
        session.read_with(cx, |s, _| s.drawer.clone())
    }

    /// Moves the focus to the subagent row of `id` in `session`, as Tab would.
    #[cfg(unix)]
    /// Puts the caret in the sessions filter (⌘K) and Tabs to subagent row `n`, as a person
    /// without a mouse.
    #[cfg(unix)]
    fn tab_to_row(workspace: &Entity<Workspace>, n: usize, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.filter_sessions(&crate::app::FilterSessions, window, cx)
            })
        });
        cx.run_until_parked();
        for _ in 0..100 {
            let on_it = cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(sub_row(n)).focused() == Some(true)
            });
            if on_it {
                return;
            }
            cx.simulate_keystrokes("tab");
        }
        panic!("Tab never reached the subagent row {n}");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_click_enter_space_open_the_subagent(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
        let other = start_now(&workspace, cx);
        let on_screen =
            |cx: &mut VisualTestContext| shown(&workspace, cx).contains(&Some(session.entity_id()));
        assert!(!on_screen(cx), "another session is open");
        let reset = |cx: &mut VisualTestContext| {
            session.update(cx, |s, cx| s.open_drawer(None, cx));
            workspace.update(cx, |w, cx| {
                let pane = w.focused_pane;
                w.panes[pane] = crate::workspace::Pane::Session(other.clone());
                cx.notify();
            });
            cx.run_until_parked();
            assert!(!on_screen(cx));
        };
        for (key, id) in [("space", "b"), ("enter", "a")] {
            tab_to_row(&workspace, if id == "a" { 0 } else { 1 }, cx);
            cx.update(|window, cx| window.press(key, cx));
            cx.run_until_parked();
            assert!(on_screen(cx), "{key} opens the session");
            assert_eq!(drawer_of(&session, cx).as_deref(), Some(id), "{key}");
            reset(cx);
        }
        press(sub_row(1), cx);
        assert!(on_screen(cx), "click opens the session");
        assert_eq!(drawer_of(&session, cx).as_deref(), Some("b"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_session_on_screen_only_opens_the_drawer(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        let other = start_now(&workspace, cx);
        workspace.update(cx, |w, cx| {
            w.panes
                .push(crate::workspace::Pane::Session(session.clone()));
            cx.notify();
        });
        cx.run_until_parked();
        let before = (
            shown(&workspace, cx),
            workspace.read_with(cx, |w, _| w.focused_pane),
        );
        assert!(before.0.contains(&Some(other.entity_id())));
        assert!(before.0.contains(&Some(session.entity_id())));
        press(sub_row(0), cx);
        let after = (
            shown(&workspace, cx),
            workspace.read_with(cx, |w, _| w.focused_pane),
        );
        assert_eq!(after, before, "the panes stay as they were");
        assert_eq!(drawer_of(&session, cx).as_deref(), Some("a"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_context_menu_has_open_and_session(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        let _other = start_now(&workspace, cx);
        open_menu(sub_row(0), cx);
        assert_eq!(
            menu_names(cx),
            ["Open", "Session"],
            "no Mark Unread, Copy ID or Fork"
        );
        click_entry("Session", cx);
        let names = menu_names(cx);
        for name in ["Snooze", "Archive", "Rename…"] {
            assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
        }
        click_entry("Open", cx);
        assert_eq!(drawer_of(&session, cx).as_deref(), Some("a"));
    }

    /// SR-26: Shift+F10 on a focused row opens the menu a right-click does.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn r15_shift_f10_opens_the_row_menu(cx: &mut TestAppContext) {
        use wai_agent::SubagentState::Running;
        let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
        let _other = start_now(&workspace, cx);
        tab_to_row(&workspace, 0, cx);
        assert!(menu_names(cx).is_empty(), "closed until asked");
        cx.update(|window, cx| window.press("shift-f10", cx));
        cx.run_until_parked();
        assert_eq!(menu_names(cx), ["Open", "Session"]);
        click_entry("Open", cx);
        assert_eq!(drawer_of(&session, cx).as_deref(), Some("a"));
        assert!(menu_names(cx).is_empty(), "the menu closed");
    }
}
