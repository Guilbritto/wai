//! The rows of the Sessions list (a session's, a subagent's, a draft's) and the parts they share.

use std::rc::Rc;
use std::time::Instant;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Escape;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::SubagentState;

use super::glyphs::{SubGlyph, state_name};
use super::history::{clock_age, short_age};
use super::list::{NestedRow, Rail, child_count, chip_dot};
use super::menus::{OpenMenu, menu_outline, track_menu};
use super::{
    Detail, SUB_ROW_HEIGHT, detail, draft_title, needs_words, pr_line, session_title, words,
};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::chat::model::IDLE_AFTER;
use crate::chat::{ChatSession, DraftView, TurnState};
use crate::faces::{Mood, face};
use crate::pr::{RowPr, Tone};
use crate::workspace::{Dragged, DraggedSession, Pane, Renamed, Workspace};

const ROW_HEIGHT: f32 = 28.;

/// Ids of the second row of a child in Needs You start here, so they differ from its own row's.
pub(super) const AGAIN: usize = 1 << 20;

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
pub(super) fn sub_age(started: Instant, now: Instant) -> String {
    clock_age(now.saturating_duration_since(started))
}

/// A subagent row's detail and age as a view of its own: it observes its session, so a chunk, or
/// a tick of the clock that runs while a subagent lives, repaints this row alone, never the
/// sidebar around it.
pub(crate) struct SubagentLine {
    session: Entity<ChatSession>,
    id: String,
    /// The row's focus, so Tab reaches it and Enter or Space opens the subagent.
    focus: FocusHandle,
    /// The row's menu while Shift+F10 has it open (a right-click is the context menu's own).
    menu: Option<KeyedMenu>,
    _observe: Subscription,
}

/// How a menu builds itself: the context menu's and Shift+F10's share it.
pub(super) type MenuBuild =
    Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// A row's menu open from the keyboard, or from its card.
pub(crate) type KeyedMenu = (Entity<PopupMenu>, Subscription);

/// Opens a row's menu with the focus in it. `closed` runs when it goes, told whether the focus is
/// still the menu's to give back: "Rename…" and "Open to the side" have taken it elsewhere.
pub(super) fn keyed_menu<V: 'static>(
    build: MenuBuild,
    closed: impl Fn(&mut V, bool, &mut Window, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) -> KeyedMenu {
    let menu = PopupMenu::build(window, cx, move |menu, window, cx| build(menu, window, cx));
    menu.focus_handle(cx).focus(window, cx);
    let done = cx.subscribe_in(
        &menu,
        window,
        move |this, menu, _: &DismissEvent, window, cx| {
            let menu = menu.focus_handle(cx);
            let held = window.focused(cx).is_none() || menu.contains_focused(window, cx);
            closed(this, held, window, cx)
        },
    );
    (menu, done)
}

/// Shift+F10, the keyboard's right click.
pub(super) fn menu_key(event: &KeyDownEvent) -> bool {
    event.keystroke.key == "f10" && event.keystroke.modifiers.shift
}

/// What hangs over the rows from one of them: its menu, its card.
pub(super) fn over_rows(content: impl IntoElement) -> impl IntoElement {
    deferred(anchored().snap_to_window_with_margin(px(8.)).child(content))
        .with_priority(POPUP_PRIORITY)
}

/// The priority of a popup's layer: over every row.
const POPUP_PRIORITY: usize = 100;

impl SubagentLine {
    pub(crate) fn new(session: &Entity<ChatSession>, id: String, cx: &mut Context<Self>) -> Self {
        Self {
            session: session.clone(),
            id,
            focus: cx.focus_handle().tab_stop(true),
            menu: None,
            _observe: cx.observe(session, |_, _, cx| cx.notify()),
        }
    }

    /// Opens the row's menu from the keyboard, under the row, with the focus in it.
    fn open_menu(&mut self, build: MenuBuild, window: &mut Window, cx: &mut Context<Self>) {
        let closed = |this: &mut Self, held, window: &mut Window, cx: &mut Context<Self>| {
            this.menu = None;
            if held {
                this.focus.focus(window, cx);
            }
            cx.notify();
        };
        self.menu = Some(keyed_menu(build, closed, window, cx));
        cx.notify();
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The ids of the pieces a test looks for.
    pub(super) fn element(&self, part: &str) -> SharedString {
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
        let menu = (self.menu.as_ref()).map(|(menu, _)| over_rows(menu.clone()));
        h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .children(menu)
            .id(self.element("line"))
            .tooltip(campo::tip(&whole))
            .aria_label(whole.clone())
            .aria_description(whole)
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
pub(super) const NEST_STEP: f32 = 22.;

/// How far in a group's and a work area's rows sit.
pub(super) const GROUP_STEP: f32 = 16.;

/// A row's border and its padding: where its face starts.
const EDGE: f32 = 9.;

/// How tall the rows of sessions and drafts are, and the size of their faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tall {
    pub height: f32,
    pub face: f32,
}

impl Tall {
    const FULL: Self = Self {
        height: 50.,
        face: 32.,
    };
    /// One line (`Workspace::compact_rows`).
    const COMPACT: Self = Self {
        height: 36.,
        face: 24.,
    };

    pub(super) fn compact(self) -> bool {
        self == Self::COMPACT
    }

    /// Where a top-level row's title starts.
    pub(super) fn title(self) -> f32 {
        EDGE + self.face + 11.
    }

    /// The line that hangs from the middle of a top-level row's face.
    fn rail(self) -> f32 {
        EDGE + self.face / 2.
    }
}

/// The ids of a nested row's lines.
struct LineKind {
    rail: &'static str,
    tick: &'static str,
    stem: &'static str,
}

const SESSION_LINES: LineKind = LineKind {
    rail: "row-rail",
    tick: "row-tick",
    stem: "row-stem",
};

const SUBAGENT_LINES: LineKind = LineKind {
    rail: "sub-rail",
    tick: "sub-tick",
    stem: "sub-stem",
};

const ASK_LINES: LineKind = LineKind {
    rail: "ask-rail",
    tick: "ask-tick",
    stem: "ask-stem",
};

/// The lines that join a nested row to its opener: a rail per level under the middle of that
/// level's face, the last one ending at the tick, which runs at the row's mid-height (it is
/// `height` px high) up to its own face, and the stem from under that face.
fn lines_of(
    kind: &LineKind,
    ix: usize,
    row: &NestedRow,
    height: f32,
    tall: Tall,
    cx: &App,
) -> Vec<AnyElement> {
    let color = aurora::nevoa(cx).alpha(0.45);
    // Offsets are from the row's outer edge; the row's 1 px border is inside it.
    let at = |v: f32| px(v - 1.);
    let x = |level: usize| at(level as f32 * NEST_STEP + tall.rail());
    let line = |id: (&'static str, usize), level: usize| {
        div()
            .id(id)
            .absolute()
            .left(x(level))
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
            Rail::End => lines.push(rail_line.h(px(height / 2.)).into_any_element()),
        }
    }
    if row.depth > 0 {
        let tick = div()
            .id((kind.tick, ix))
            .absolute()
            .left(x(row.depth - 1))
            .top(at(height / 2.))
            .w(px(NEST_STEP - tall.face / 2. - 1.))
            .h(px(1.))
            .bg(color)
            .test_support();
        lines.push(tick.into_any_element());
    }
    if row.stem {
        let top = (height + tall.face) / 2. + 1.;
        let stem = line((kind.stem, ix), row.depth).top(at(top)).bottom(at(0.));
        lines.push(stem.into_any_element());
    }
    lines
}

/// The lines beside `row` that go on under it, past what its question adds.
pub(super) fn through_lines(
    ix: usize,
    row: &NestedRow,
    grouped: bool,
    tall: Tall,
    cx: &App,
) -> impl IntoElement + use<> {
    let on = |goes: bool| if goes { Rail::Line } else { Rail::Gap };
    let mut rails: Vec<_> = row.rails.iter().map(|r| on(*r == Rail::Line)).collect();
    rails.push(on(row.stem));
    let row = NestedRow {
        rails,
        depth: 0,
        stem: false,
        ..row.clone()
    };
    // In a box with the row's border, which `lines_of` measures from.
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(if grouped { GROUP_STEP } else { 0. }))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .children(lines_of(&ASK_LINES, ix, &row, 0., tall, cx))
}

impl Workspace {
    /// The row that folds a session's idle subagents: a dim ring, "<N> idle" and a chevron; a click
    /// shows or hides the idle rows, and the session remembers it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fold_row(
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
        let lines = lines_of(&SUBAGENT_LINES, key, &row, SUB_ROW_HEIGHT, self.tall(), cx);
        let name = format!("{} {n} idle subagents", if open { "Hide" } else { "Show" });
        let chevron = match open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        };
        let ring = cx.theme().ring;
        let stop = format!("fold-{}", session.entity_id());
        let session = session.clone();
        let el = aurora::tab(false, cx).id(("sub-fold", key));
        (self.lines.keys)
            .at(el, stop, cx)
            .role(Role::Button)
            .aria_expanded(open)
            .focus_visible(move |el| el.border_color(ring))
            .relative()
            .h(px(SUB_ROW_HEIGHT))
            .px(px(8.))
            .pl(px(8. + NEST_STEP * row.depth as f32))
            .ml(px(if grouped { GROUP_STEP } else { 0. }))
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

    /// The chip at the right of a session row that has subagent rows: the chevron that shows or
    /// hides them, then, while they are hidden, a mark for the most urgent one (a hand when it
    /// needs the user, the spinner while it runs) and "+N".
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
            let mark = div().id(("open-dot", ix)).flex_none();
            match state {
                SubagentState::NeedsYou => mark.aria_label("Needs you").child(
                    Icon::new(Lucide::Hand)
                        .size(px(12.))
                        .text_color(aurora::brasa(cx)),
                ),
                _ => mark.aria_label("Running").child(self.spinning.clone()),
            }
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
                // Its fill reaches into the gaps beside it, so the title gets their room.
                .mx(px(-4.))
                .px(px(4.))
                .rounded_full()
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
    pub(super) fn subagent_row(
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
        let lines = lines_of(&SUBAGENT_LINES, key, &row, SUB_ROW_HEIGHT, self.tall(), cx);
        let focus = line.read(cx).focus.clone();
        let (open, menu_session, id) = (session.clone(), session.clone(), id.to_string());
        let (menu_id, workspace) = (id.clone(), cx.entity().downgrade());
        let build: MenuBuild = Rc::new(move |menu, window, cx| {
            let Some(w) = workspace.upgrade() else {
                return menu;
            };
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
                .ml(px(if grouped { GROUP_STEP } else { 0. }))
                .gap(px(8.))
                .rounded(px(8.))
                .text_size(fonts::ui(cx, 12.))
                .children(lines)
                .child(
                    glyph
                        .id(("sub-glyph", key))
                        .aria_label(name)
                        .aria_description(name)
                        .tooltip(campo::tip(name))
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
                    if menu_key(event) {
                        cx.stop_propagation();
                        let build = keyed.clone();
                        shown.update(cx, |line, cx| line.open_menu(build, window, cx));
                    }
                })
                .context_menu(move |menu, window, cx| build(menu, window, cx))
                .into_any_element(),
        )
    }

    /// How tall the list's rows are now.
    pub(super) fn tall(&self) -> Tall {
        match self.compact_rows {
            true => Tall::COMPACT,
            false => Tall::FULL,
        }
    }

    /// The menu of `session`'s row, for a right click, Shift+F10 and its card's "…".
    pub(super) fn row_menu(workspace: WeakEntity<Self>, session: Entity<ChatSession>) -> MenuBuild {
        Rc::new(move |menu, window, cx| {
            let Some(w) = workspace.upgrade() else {
                return menu;
            };
            track_menu(session.entity_id(), cx);
            Workspace::session_menu(menu, &w, &session, window, cx)
        })
    }

    /// The focused pane shows `session`; Review keeps the row of the one it reviews marked.
    fn is_active(&self, session: &Entity<ChatSession>, cx: &App) -> bool {
        match &self.panes[self.focused_pane] {
            Pane::Review(review) => review.read(cx).session() == Some(session),
            pane => pane.session() == Some(session),
        }
    }

    /// A session's row: its face, its title over what it does now, and at the right the time it
    /// has been so, or its pull request. A child's row sits further in, with the lines that join
    /// it to its opener. `asked`: its question is under it, so the row only says that it has one.
    pub(super) fn open_row(
        &self,
        session: &Entity<ChatSession>,
        grouped: bool,
        row: &NestedRow,
        asked: bool,
        focus: &FocusHandle,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let ix = row.ix + if row.again { AGAIN } else { 0 };
        let started_by = (row.opener)
            .map(|o| format!("Started by {}", session_title(self.sessions[o].read(cx))));
        let tall = self.tall();
        let lines = lines_of(&SESSION_LINES, ix, row, tall.height, tall, cx);
        let s = session.read(cx);
        let status = detail(&s.model, s.changed_files().len());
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
        let line = pr_line(&status, s.pr.as_ref());
        let failed = matches!(line, Detail::Exited)
            || matches!(&line, Detail::Pr(_))
                && row_pr.as_ref().is_some_and(|pr| pr.tone == Tone::Red);
        let line = if asked { short(line) } else { line };
        // One line high, the row says its state only aloud, and its face shows it.
        let said = [
            started_by.clone(),
            tall.compact().then(|| words(&line).replace('\n', " ")),
        ];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(". ");
        let line = (!tall.compact()).then(|| line_two(("open-detail", ix), line, failed, cx));
        let face = div()
            .id(("open-glyph", ix))
            .flex_none()
            .aria_label(state_name(&status, s.status()))
            .child(face(&s.id, Mood::of(s), tall.face, cx))
            .test_support();
        let active = self.is_active(session, cx);
        let outlined = cx
            .try_global::<OpenMenu>()
            .is_some_and(|m| m.row == session.entity_id());
        let input = self.renaming(&Renamed::Session(session.clone()));
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::Open(session.clone()),
        };
        let (open, over, target) = (session.clone(), session.clone(), session.clone());
        let renamed = input.is_some();
        let mark = |id: &'static str, icon: Lucide, said: &'static str| {
            div()
                .id((id, ix))
                .flex_none()
                .aria_label(said)
                .child(Icon::new(icon).size(px(12.)).text_color(aurora::nevoa(cx)))
                .test_support()
        };
        let browser = (self.browsers.contains_key(&session.entity_id()))
            .then(|| mark("open-browser", Lucide::Globe, "Has a browser"));
        let terminal = (s.in_terminal())
            .then(|| mark("open-terminal", Lucide::SquareTerminal, "In the terminal"));
        let end = match row_pr {
            Some(pr) => Some(pr_tag(&pr, ix, cx).into_any_element()),
            None => age.map(|age| {
                div()
                    .id(("open-age", ix))
                    .aria_label(age.clone())
                    .child(age)
                    .test_support()
                    .into_any_element()
            }),
        };
        let chip = (!row.again)
            .then(|| self.child_chip(session, ix, cx))
            .flatten();
        let name = match input {
            Some(input) => input.into_any_element(),
            None => (div().truncate())
                .text_size(fonts::ui(cx, 13.5))
                .line_height(px(18.))
                .text_color(aurora::tinta(cx))
                .font_weight(match waits(&status) {
                    true => FontWeight::SEMIBOLD,
                    false => FontWeight::MEDIUM,
                })
                .child(title.clone())
                .into_any_element(),
        };
        let menu = Self::row_menu(cx.weak_entity(), session.clone());
        let ring = cx.theme().ring;
        list_row(active, grouped, tall, cx)
            .pl(px(EDGE - 1. + NEST_STEP * row.depth as f32))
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
                ringed(h_flex())
                    .id(("open", ix))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(11.))
                    .rounded(px(8.))
                    .child(face)
                    .child(v_flex().flex_1().min_w_0().child(name).children(line))
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(6.))
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(aurora::nevoa(cx))
                            .children(browser)
                            .children(terminal)
                            .children(chip)
                            .children(end),
                    )
                    .role(Role::Button)
                    .aria_label(title)
                    .aria_selected(active)
                    .when(!said.is_empty(), |el| el.aria_description(said))
                    .when_some(started_by, |el, text| el.tooltip(campo::tip(&text)))
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_rename(false, window, cx)
                    }))
                    // A second click renames.
                    .when(!renamed, |el| {
                        // Enter or Space clicks it.
                        el.focus_visible(move |el| el.border_color(ring))
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                match event.click_count() {
                                    1 => this.show(open.clone(), false, window, cx),
                                    _ if this.just_answered(cx) => {}
                                    _ => this.rename(Renamed::Session(open.clone()), window, cx),
                                }
                            }))
                            .on_drag(dragged, DraggedSession::preview)
                    })
                    // Registers the id so tests can find and drag it.
                    .test_support()
                    .track_focus(focus),
            )
            .when(outlined, |row| row.child(menu_outline(ix, cx)))
            .test_support()
            .context_menu(move |menu_now, window, cx| menu(menu_now, window, cx))
    }

    /// The session in the folded list: its face alone, with an accent dot while it waits for the
    /// user. A click, a right click and the card are its row's.
    pub(super) fn face_row(
        &self,
        ix: usize,
        session: &Entity<ChatSession>,
        focus: &FocusHandle,
        cx: &Context<Self>,
    ) -> AnyElement {
        let s = session.read(cx);
        let status = detail(&s.model, s.changed_files().len());
        let said = words(&pr_line(&status, s.pr.as_ref())).replace('\n', " ");
        let label = format!("{}, {said}", session_title(s));
        let dot = waits(&status).then(|| {
            div()
                .id(("face-dot", ix))
                .absolute()
                .top(px(3.))
                .right(px(3.))
                .size(px(8.))
                .rounded_full()
                .bg(aurora::brasa(cx))
                .test_support()
        });
        let open = session.clone();
        let menu = Self::row_menu(cx.weak_entity(), session.clone());
        let dragged = DraggedSession {
            title: session_title(s).to_string().into(),
            source: Dragged::Open(session.clone()),
        };
        let face = campo::bar_plain(
            ("face", ix),
            label,
            FACE_CELL,
            self.is_active(session, cx),
            cx,
        )
        .child(face(&s.id, Mood::of(s), 28., cx))
        .children(dot)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.show(open.clone(), false, window, cx)
        }))
        .on_drag(dragged, DraggedSession::preview)
        .test_support()
        .track_focus(focus)
        .context_menu(move |menu_now, window, cx| menu(menu_now, window, cx));
        h_flex().justify_center().child(face).into_any_element()
    }

    /// A draft's mark: a pencil in a ring, or its session's face once it is sent.
    fn draft_mark(&self, draft: &Entity<DraftView>, size: f32, cx: &App) -> AnyElement {
        match draft.read(cx).starting.as_ref().map(|chat| chat.read(cx)) {
            Some(s) => face(&s.id, Mood::of(s), size, cx),
            None => h_flex()
                .flex_none()
                .size(px(size))
                .justify_center()
                .rounded(px(size * 0.3))
                .border_1()
                .border_color(aurora::borda_forte(cx))
                .child(
                    Icon::new(Lucide::Pencil)
                        .size(px(size * 0.44))
                        .text_color(aurora::nevoa(cx)),
                )
                .into_any_element(),
        }
    }

    /// A draft in the folded list.
    pub(super) fn draft_face(
        &self,
        ix: usize,
        draft: &Entity<DraftView>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let active = self.panes[self.focused_pane].draft() == Some(draft);
        let open = draft.clone();
        let label = format!("{}, draft", draft_title(draft, cx));
        let face = campo::bar_item(("draft-face", ix), label, FACE_CELL, active, cx)
            .child(self.draft_mark(draft, 28., cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.show_draft(open.clone(), window, cx)
            }))
            .test_support();
        h_flex().justify_center().child(face).into_any_element()
    }

    /// A draft's row: a pencil in a ring, "New session" and `Not started` (once it sends, its
    /// session's face and line); × discards it.
    pub(super) fn draft_row(
        &self,
        ix: usize,
        draft: &Entity<DraftView>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.panes[self.focused_pane].draft() == Some(draft);
        let (open, end) = (draft.clone(), draft.clone());
        let starting = draft.read(cx).starting.as_ref().map(|chat| chat.read(cx));
        let title = draft_title(draft, cx);
        let tall = self.tall();
        let status = match starting {
            Some(s) => detail(&s.model, s.changed_files().len()),
            None => Detail::Draft,
        };
        let said = words(&status).replace('\n', " ");
        let failed = matches!(status, Detail::Exited);
        let line = (!tall.compact()).then(|| line_two(("draft-detail", ix), status, failed, cx));
        let title_color = match starting {
            Some(_) => aurora::tinta(cx),
            None => aurora::nevoa(cx),
        };
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::Draft(draft.clone()),
        };
        let ring = cx.theme().ring;
        list_row(active, false, tall, cx)
            .id(("draft-row", ix))
            .child(
                ringed(h_flex())
                    .id(("draft", ix))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(11.))
                    .rounded(px(8.))
                    .child(self.draft_mark(draft, tall.face, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(fonts::ui(cx, 13.5))
                                    .line_height(px(18.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(title_color)
                                    .child(title.clone()),
                            )
                            .children(line),
                    )
                    .role(Role::Button)
                    .aria_label(title)
                    .aria_description(said)
                    // Tab and the arrows reach it, and Enter or Space clicks it.
                    .map(|el| (self.lines.keys).at(el, format!("draft-{}", draft.entity_id()), cx))
                    .focus_visible(move |el| el.border_color(ring))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_draft(open.clone(), window, cx)
                    }))
                    .on_drag(dragged, DraggedSession::preview)
                    // Registers the id so tests can find and drag it.
                    .test_support(),
            )
            .child(hover_chip().child(
                chip_button(("draft-close", ix), IconName::Close, "Discard draft", None).on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_draft(&end, window, cx)
                    }),
                ),
            ))
    }
}

/// A face's button in the folded list.
pub(super) const FACE_CELL: f32 = 38.;

/// A row's content with room for the keyboard's focus ring, in the margin around it. Not a shadow:
/// it fills what is under an element without a background.
pub(super) fn ringed(el: Div) -> Div {
    el.mx(px(-1.)).border_1().border_color(transparent_black())
}

/// A session's or a draft's row.
fn list_row(active: bool, grouped: bool, tall: Tall, cx: &App) -> Div {
    aurora::tab(active, cx)
        .group(ROW_GROUP)
        .relative()
        .items_center()
        .h(px(tall.height))
        .px(px(EDGE - 1.))
        .ml(px(if grouped { GROUP_STEP } else { 0. }))
        .rounded(px(10.))
}

/// How many sessions under a folded or hidden header need the user: a hand and the number.
pub(super) fn needs_count(
    id: (&'static str, usize),
    needs: usize,
    cx: &App,
) -> impl IntoElement + use<> {
    h_flex()
        .id(id)
        .flex_none()
        .gap(px(2.))
        .text_size(fonts::ui(cx, 11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(aurora::brasa_text(cx))
        .aria_label(needs_words(needs))
        .child(Icon::new(Lucide::Hand).size(px(12.)))
        .child(needs.to_string())
        .test_support()
}

/// Whether the row waits on the user: its title is semibold, its words in the accent's ink.
pub(super) fn waits(detail: &Detail) -> bool {
    matches!(
        detail,
        Detail::Edit { .. } | Detail::Approval { .. } | Detail::Question { .. } | Detail::Setup
    )
}

/// The group the rows' hover chips follow.
const ROW_GROUP: &str = "session-row";

/// A History row: 44 px, 8 px corners, 4 × 8 px padding; a group's rows sit further in.
pub(super) fn two_line_row(active: bool, grouped: bool, cx: &App) -> Div {
    aurora::tab(active, cx)
        .group(ROW_GROUP)
        .relative()
        .items_center()
        .min_h(px(44.))
        .py(px(4.))
        .px(px(8.))
        .ml(px(if grouped { GROUP_STEP } else { 0. }))
        .rounded(px(8.))
        .text_size(fonts::ui(cx, 13.))
}

/// A row's buttons (`chip_button`) over its meta column, at its right end and shown while the row
/// is hovered (the mockup's `.hover-actions` in place of `.s-meta`). Transparent otherwise, they
/// stay in place for the screen reader. They lie over the row's own click: each stops it.
pub(super) fn hover_chip() -> Div {
    h_flex()
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(8.))
        .items_center()
        .gap(px(2.))
}

/// A History row's time over its agent, hidden while the row's buttons show.
pub(super) fn meta(
    time: Option<impl IntoElement>,
    agent: String,
    id: (&'static str, usize),
    cx: &App,
) -> Div {
    let agent = wai_settings::agent_label(&agent);
    let second = div()
        .id(id)
        .aria_label(agent.clone())
        .test_support()
        .max_w_full()
        .truncate()
        .child(agent);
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

/// "#N" in its state's colour, in the time's place. The tone is in the id so a test can tell them
/// apart; the tooltip and the name aloud say it in words.
fn pr_tag(pr: &RowPr, ix: usize, cx: &App) -> impl IntoElement + use<> {
    let (id, color) = match pr.tone {
        Tone::Red => ("open-pr-red", aurora::erro(cx)),
        Tone::Green => ("open-pr-green", aurora::ok(cx)),
        Tone::Grey => ("open-pr-grey", aurora::nevoa(cx)),
    };
    let said = match pr.merged_icon {
        true => format!("{}, merged", pr.tag),
        false => pr.tag.clone(),
    };
    div()
        .id((id, ix))
        .aria_label(said)
        .tooltip(campo::tip(&pr.subtitle))
        .text_color(color)
        .child(pr.tag.clone())
        .test_support()
}

/// A hover chip's button: invisible until its row is hovered, or the keyboard focuses it. `over`
/// then hides the meta column under it, which only the pointer takes away.
fn chip_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tip: &'static str,
    over: Option<Hsla>,
) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(icon)
        .tooltip(tip)
        .accessibility_label(tip)
        .opacity(0.)
        .group_hover(ROW_GROUP, |style| style.opacity(1.))
        .focus_visible(move |style| match over {
            Some(over) => style.opacity(1.).bg(over),
            None => style.opacity(1.),
        })
}

/// What the row says when the question itself is under it.
fn short(detail: Detail) -> Detail {
    let lead = |who: Option<String>, one: &str, own: &str| match who {
        Some(name) => Detail::Asked(format!("{name} {one}")),
        None => Detail::Asked(own.to_string()),
    };
    match detail {
        Detail::Approval { who, .. } => lead(who, "wants approval", "Wants approval"),
        Detail::Question { who, .. } => lead(who, "has a question", "Has a question"),
        Detail::Edit { who, file } if !file.ends_with(" files") => {
            lead(who, "wants to edit a file", "Wants to edit a file")
        }
        other => other,
    }
}

/// A status as the row draws it, and the part of it in the code face: a file by its name alone, a
/// command whole.
pub(super) fn drawn_words(detail: &Detail) -> (String, Option<std::ops::Range<usize>>) {
    let said = words(detail).replace('\n', " ");
    let code = match detail {
        Detail::Doing(_) => {
            let part = |verb: &str| {
                let rest = said.strip_prefix(verb)?.strip_prefix(' ')?;
                Some(rest.trim_end_matches('…').to_string()).filter(|rest| !rest.is_empty())
            };
            let file = ["Reading", "Editing", "Deleting"]
                .into_iter()
                .find_map(|verb| {
                    let path = part(verb)?;
                    let name = path.rsplit(['/', '\\']).next().unwrap_or(&path);
                    Some((verb, name.to_string()))
                });
            // "Running a tool" names none.
            let command = || part("Running").filter(|command| command != "a tool");
            file.or_else(|| Some(("Running", command()?)))
        }
        _ => None,
    };
    if let Some((verb, code)) = code {
        let at = verb.len() + 1;
        return (format!("{verb} {code}"), Some(at..at + code.len()));
    }
    if let Detail::Edit { file, .. } = detail
        && !file.ends_with(" files")
        && let Some(at) = said.rfind(file.as_str())
    {
        return (said, Some(at..at + file.len()));
    }
    (said, None)
}

/// A row's second line: what the session does, in the accent's ink while it waits on the user,
/// red when it `failed`. Its accessible name is the whole line.
fn line_two(id: impl Into<ElementId>, detail: Detail, failed: bool, cx: &App) -> impl IntoElement {
    let said = words(&detail).replace('\n', " ");
    let (text, code) = drawn_words(&detail);
    let mono = fonts::editor_family(cx);
    let code = code.into_iter().collect();
    div()
        .id(id)
        .truncate()
        .text_size(fonts::ui(cx, 12.5))
        .line_height(px(17.))
        .text_color(match () {
            _ if waits(&detail) || matches!(detail, Detail::Asked(_)) => aurora::brasa_text(cx),
            _ if failed => aurora::erro(cx),
            _ => aurora::nevoa(cx),
        })
        .aria_label(said)
        .child(campo::code_text(
            text,
            code,
            mono,
            HighlightStyle::default(),
        ))
        .test_support()
}

/// A one-line row of the Files tree and the Search results. Its fill spans the panel but 8 px a
/// side (the list's padding), and what it holds starts 8 px in.
pub(crate) fn row(active: bool, cx: &App) -> Div {
    aurora::tab(active, cx)
        .w_full()
        .h(px(ROW_HEIGHT))
        .px(px(8.))
        .gap(px(6.))
        .rounded(px(8.))
        .text_size(fonts::ui(cx, 13.))
}

pub(super) fn side_button(id: impl Into<ElementId>, cx: &App) -> Button {
    let over = Some(cx.theme().background);
    chip_button(id, IconName::PanelRightOpen, "Open to the side", over)
}
