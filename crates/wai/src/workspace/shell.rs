//! What the window draws, and what decides which part of it shows.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{
    ActiveTheme as _, Icon, h_flex, h_resizable, resizable_panel, v_flex, v_resizable,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::{PROMPT_WIDTH, PanelLocation};

use super::{Pane, Workspace};
use crate::app::OpenSettings;
use crate::chat::{PromptSlot, PromptSlots, PromptTyping};
use crate::settings_view::Section;
use crate::terminal_view;
use crate::tools::{COLUMN, Form, GAP, HEADER, TOOL_BAR, Tool};
use crate::{aurora, campo};

/// What the sheet shows. Settings and Extensions are pages over it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Place {
    Home,
    /// The panes and what the project has open.
    #[default]
    Project,
    /// The cards of all sessions.
    Room,
    History,
}

/// The top bar's height, and the footer's.
pub(crate) const TOP_BAR: f32 = 50.;
pub(crate) const FOOTER: f32 = 38.;
/// The frame at a side of the sheet where neither the list nor the right bar stands.
pub(crate) const EDGE: f32 = 10.;
/// From this window width up a column fits beside the sheet; under it the list is narrower.
pub(crate) const WIDE: f32 = 1080.;
/// The list's width in a wide window.
pub(crate) const LIST_WIDTH: f32 = 290.;
/// The list's width when it is folded.
pub(crate) const FOLDED_WIDTH: f32 = 58.;
/// A toast's width where a tool's column does not hold it.
pub(crate) const TOAST_WIDTH: f32 = 340.;
pub(super) const TERMINAL_HEIGHT: f32 = 288.;

impl Workspace {
    /// The list's width in `window`.
    pub(crate) fn list_width(window: &Window) -> Pixels {
        match window.viewport_size().width < px(WIDE) {
            true => px(244.),
            false => px(LIST_WIDTH),
        }
    }

    /// The inspector is on screen.
    #[cfg(test)]
    pub(crate) fn inspector_shown(&self, cx: &App) -> bool {
        self.tool_shown(Tool::Summary, cx)
    }

    /// Toasts never cover what the user writes in. Beside the chat they keep to a tool's column;
    /// over it, to a tool's panel, under its header. With neither they take the bottom right, or,
    /// where a prompt box and its Send button are, the top right: under the top bar and a split's
    /// pane header.
    fn place_toasts(&self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::Anchor;
        let composer = self.stage_shown(cx)
            && matches!(
                self.panes.last(),
                Some(Pane::Session(_) | Pane::Draft(_) | Pane::Preparing { .. })
            );
        let project = self.in_project(cx);
        let bar = if project { TOOL_BAR } else { 0. };
        let split = if self.panes.len() > 1 { 40. } else { 0. };
        let (corner, header) = match project {
            true if self.tool_column(cx).is_some() => (Anchor::BottomRight, 0.),
            true if self.tool_over(cx).is_some() => (Anchor::TopRight, GAP + HEADER),
            _ if composer => (Anchor::TopRight, split),
            _ => (Anchor::BottomRight, 0.),
        };
        let width = match self.column_width(cx) {
            column if project && column > px(0.) => px(TOAST_WIDTH).min(column - px(GAP + 32.)),
            _ => px(TOAST_WIDTH),
        };
        let at = (px(TOP_BAR + 8. + header), px(bar + 16.));
        campo::toast::lay_out(corner, width, at, window, cx);
    }

    /// The prompt panels (API 1.6) go to the focused pane's session or draft, the first of each
    /// location in the extensions' order; extensions hear which session that is. The global
    /// changes only when they do: the sessions' prompt boxes read it.
    fn sync_prompt_slots(&mut self, cx: &mut Context<Self>) {
        let pane = (self.stage_shown(cx))
            .then(|| self.panes.get(self.focused_pane))
            .flatten();
        let owner = pane.and_then(|pane| match pane {
            Pane::Session(session) => Some(session.entity_id()),
            Pane::Draft(draft) => Some(draft.entity_id()),
            _ => None,
        });
        let focused = pane.and_then(Pane::session).map(|session| {
            let session = session.read(cx);
            (session.agent.clone(), session.id.clone())
        });
        let host = self.ext_host.read(cx);
        let slot = |location, width: u16| {
            host.panel_at(location).map(|p| PromptSlot {
                view: p.view.clone(),
                frame: p.frame,
                width: px(f32::from(
                    p.width
                        .unwrap_or(width)
                        .clamp(*PROMPT_WIDTH.start(), *PROMPT_WIDTH.end()),
                )),
            })
        };
        let slots = PromptSlots {
            owner,
            inside: slot(PanelLocation::Prompt, 160),
            side: slot(PanelLocation::PromptSide, 200),
        };
        let (agent, session) = focused.unzip();
        host.focus(agent, session);
        if self.prompt_slots != slots {
            let owner_changed = self.prompt_slots.owner != slots.owner;
            self.prompt_slots = slots.clone();
            cx.set_global(slots);
            if owner_changed {
                let typed = match pane {
                    Some(Pane::Session(session)) => session.read(cx).prompt_typed(cx),
                    Some(Pane::Draft(draft)) => draft.read(cx).prompt_typed(cx),
                    _ => false,
                };
                if cx.try_global::<PromptTyping>().copied().unwrap_or_default()
                    != PromptTyping(typed)
                {
                    cx.set_global(PromptTyping(typed));
                }
            }
        }
    }

    /// What the sheet shows. While something is dragged it is the project, whose panes take the
    /// drop: a session of Room or History has no other way to them.
    fn place_drawn(&self, cx: &App) -> Place {
        match cx.has_active_drag() {
            true => Place::Project,
            false => self.shown_place(),
        }
    }

    /// The place the user is in: with no project open, the project's is Home.
    pub(crate) fn shown_place(&self) -> Place {
        let none = self.tabs.active.is_none() && matches!(self.panes[..], [Pane::Empty(None)]);
        match self.place {
            Place::Project if none => Place::Home,
            place => place,
        }
    }

    /// The project is on screen: no other place, and no page over it. The right bar is there.
    pub(crate) fn in_project(&self, cx: &App) -> bool {
        self.place_drawn(cx) == Place::Project
            && !self.extensions_open
            && self.settings_view.is_none()
    }

    /// The panes and the terminal are on screen: the project is, and no wide panel covers it.
    pub(crate) fn stage_shown(&self, cx: &App) -> bool {
        self.in_project(cx) && !self.wide_shown(cx)
    }

    /// Something shows in the project (a session, a file, a terminal, a pane): the place, and
    /// Extensions over it, give way. Settings stays: what opens behind it does not take the user
    /// out of it.
    pub(crate) fn enter_project(&mut self, cx: &App) {
        self.place = Place::Project;
        self.extensions_open = false;
        self.close_wide(cx);
    }

    /// For a command on what lives in the project: what covers it gives way, Settings too, and
    /// with none open the last one opens again. True when something did: what is open already is
    /// then shown, not hidden or closed.
    pub(crate) fn uncover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let covered = self.clear_stage(window, cx);
        self.need_tab(window, cx);
        covered
    }

    /// `uncover` for a command on the tabs or the panes there are: it opens no project. The focus
    /// goes back to what shows: left on what is gone, no key would work.
    pub(super) fn clear_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let covered = !self.stage_shown(cx);
        self.settings_view = None;
        self.enter_project(cx);
        if covered {
            self.regain_focus(window, cx);
        }
        covered
    }

    /// The sheet shows `place`, with no page over it.
    pub(crate) fn show_place(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.close_peek(cx);
        self.settings_view = None;
        self.enter_project(cx);
        self.place = place;
        self.regain_focus(window, cx);
        cx.notify();
    }

    /// Home, Room and History, at the start of the top bar: the current one is filled, and a
    /// click on it goes back to the project.
    pub(crate) fn render_places(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = self.extensions_open || self.settings_view.is_some();
        let places = [
            (
                "place-home",
                Lucide::House,
                ["Home", "Your projects and where you left off"],
                Place::Home,
            ),
            (
                "place-room",
                Lucide::LayoutGrid,
                ["Room", "Every session side by side"],
                Place::Room,
            ),
            (
                "place-history",
                Lucide::RotateCcwClock,
                ["History", "Past sessions, to read or resume"],
                Place::History,
            ),
        ];
        h_flex()
            .flex_none()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(10.))
            .bg(aurora::vidro(cx))
            // A press on a button does not move the window (`TitleBar`).
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(places.map(|(id, icon, [label, purpose], place)| {
                let on = !page && self.shown_place() == place;
                campo::bar_plain(id, label, 28., on, cx)
                    .w(px(34.))
                    .child(Icon::new(icon).size(px(17.)))
                    .tooltip(campo::tip(&format!("{label}: {purpose}")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let to = if on { Place::Project } else { place };
                        this.show_place(to, window, cx)
                    }))
                    .test_support()
            }))
    }

    /// The sessions' list stands left of the sheet: not in Room, which shows them all.
    pub(crate) fn has_list(&self) -> bool {
        self.extensions_open || self.shown_place() != Place::Room
    }

    /// The width of what stands left of the sheet: the list, folded or not, or only the frame.
    pub(crate) fn left_width(&self, window: &Window) -> Pixels {
        match (self.has_list(), self.list_folded) {
            (false, _) => px(EDGE),
            (true, true) => px(FOLDED_WIDTH),
            (true, false) => Self::list_width(window),
        }
    }

    /// What stands left of the sheet is folded to its icons.
    pub(crate) fn left_folded(&self) -> bool {
        self.list_folded
    }

    /// Left of the sheet, on the frame: in a project its list, in Home and History Home's
    /// rows, in Extensions theirs. What does not fit is cut there, never painted over the footer.
    fn render_left(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.shown_place() {
            _ if self.extensions_open => return self.render_ext_nav(window, cx),
            Place::Room => return div().flex_none().w(px(EDGE)).into_any_element(),
            Place::Home | Place::History => return self.render_home_nav(window, cx),
            Place::Project => {}
        }
        div()
            .flex_none()
            .h_full()
            .w(self.left_width(window))
            .overflow_hidden()
            .debug_selector(|| "sidebar".into())
            .child(self.session_list.clone())
            .into_any_element()
    }

    /// The extensions' list, the page of the current one being in the sheet. Folded, Home's icons
    /// stand there and the sheet has both.
    fn render_ext_nav(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let folded = self.left_folded();
        let list = self.extensions.as_ref().and_then(|view| {
            view.update(cx, |view, cx| {
                view.list_left = !folded;
                (!folded).then(|| view.side(window, cx).size_full())
            })
        });
        match list {
            None => self.render_home_nav(window, cx),
            Some(list) => div()
                .flex_none()
                .h_full()
                .w(Self::list_width(window))
                .debug_selector(|| "sidebar".into())
                .child(list)
                .into_any_element(),
        }
    }

    /// The panes side by side, each split starting with equal widths.
    fn render_panes(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let dragging = cx.has_active_drag();
        let panes = self.panes.iter().enumerate().map(|(ix, pane)| {
            let content = v_flex()
                .debug_selector(move || format!("pane-{ix}"))
                .size_full()
                // Clicking into a pane focuses it, caret included, whatever the click lands
                // on; in the focused pane, a click on nothing focusable (the workspace root
                // took the focus) gives the caret back too. Deferred past the click, which
                // may also close a pane.
                .capture_any_mouse_down(cx.listener(move |_, _, window, cx| {
                    cx.defer_in(window, move |this, window, cx| {
                        let away = this.focused_pane != ix || this.focus.is_focused(window);
                        if ix < this.panes.len() && away {
                            this.focus_pane(ix, window, cx);
                            this.follow_session(window, cx);
                        }
                    });
                }))
                .child(match pane {
                    Pane::Session(session) => match self.stacked.get(&session.entity_id()) {
                        Some(&browser) => self
                            .stacked_pane(ix, session, browser, cx)
                            .into_any_element(),
                        None => session.clone().into_any_element(),
                    },
                    Pane::Editor(pane) => pane.clone().into_any_element(),
                    Pane::Draft(draft) => draft.clone().into_any_element(),
                    Pane::Preparing { agent, .. } => v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .text_color(theme.muted_foreground)
                        .child(format!("Preparing {agent}…"))
                        .into_any_element(),
                    Pane::Empty(error) => {
                        self.empty_pane(ix, error.as_ref(), cx).into_any_element()
                    }
                    Pane::Extension(view) => self.extension_pane(ix, view, cx).into_any_element(),
                    Pane::Browser(browser) => self.browser_pane(ix, browser, cx).into_any_element(),
                    Pane::Review(review) => self.review_column(review, cx).into_any_element(),
                })
                .when(dragging, |el| el.relative().child(self.drop_zones(ix, cx)));
            // Flat paper; a split's panes are told apart by a rule (the mockup's `.pane`).
            let flat = div()
                .size_full()
                .overflow_hidden()
                .bg(theme.background)
                .when(ix > 0, |el| el.border_l_1().border_color(aurora::borda(cx)))
                .child(content);
            resizable_panel().child(flat)
        });
        // Keyed by count: each split starts with equal widths.
        let panes = h_resizable(("panes", self.panes.len()))
            .with_handle_appearance(aurora::handle())
            .children(panes);
        // The row's width: whether a browser fits beside its session.
        let width = self.panes_width.clone();
        let probe = canvas(|b, _, _| b.size.width, move |_, w, _, _| width.set(w))
            .absolute()
            .size_full();
        div().relative().size_full().child(panes).child(probe)
    }

    /// The panes with the terminal's strip under them.
    fn render_project(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let strip = self.terminal_visible && self.tool_over(cx) != Some(Tool::Terminal);
        // A flat strip on the recessed fill under a top rule (the mockup's `.terminal`).
        let terminal = div()
            .size_full()
            .bg(terminal_view::ground(cx))
            .border_t_1()
            .border_color(aurora::borda(cx))
            .child(self.render_terminal_panel(Form::Beside, cx))
            .debug_selector(|| "terminal".into());
        let terminal = resizable_panel()
            .size(px(TERMINAL_HEIGHT))
            .fixed()
            .visible(strip)
            .child(terminal);
        v_resizable("center")
            .with_handle_appearance(aurora::handle())
            .child(resizable_panel().child(self.render_panes(cx)))
            .child(terminal)
            .into_any_element()
    }

    /// What the sheet shows, but Settings: Extensions, else the place.
    fn render_place(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(view) = self.extensions.clone().filter(|_| self.extensions_open) {
            return view.into_any_element();
        }
        match self.place_drawn(cx) {
            Place::Home => self.render_home(window, cx).into_any_element(),
            // Nothing of the panes shows around a wide panel.
            Place::Project if self.wide_shown(cx) => div().into_any_element(),
            Place::Project => self.render_project(window, cx),
            Place::Room => self.agents.clone().into_any_element(),
            Place::History => {
                let column = div()
                    .size_full()
                    .max_w(px(760.))
                    .debug_selector(|| "place".into())
                    .child(self.render_history(window, cx));
                (h_flex().size_full().justify_center().child(column)).into_any_element()
            }
        }
    }

    /// The sheet with a tool's panel over it, a tool's column beside it, and what stands left and
    /// right of them.
    fn render_middle(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = self.render_left(window, cx);
        let project = self.in_project(cx);
        // The panel makes way for a session dragged over the panes: they take it.
        let panel = (project && self.drop_at.is_none())
            .then(|| self.render_tool_panel(window, cx))
            .flatten();
        let peek = (project && self.drop_at.is_none())
            .then(|| self.render_tool_peek(window, cx))
            .flatten();
        let column = project.then(|| self.render_tool_column(cx)).flatten();
        let wide = self.tool_wide as usize;
        let beside = resizable_panel()
            .size(px(COLUMN[wide] + GAP))
            .fixed()
            .visible(column.is_some())
            .child(div().size_full().pl(px(GAP)).children(column));
        let sheet = div()
            .relative()
            .size_full()
            .child(aurora::sheet(self.render_place(window, cx), cx))
            .children(panel)
            .children(peek);
        let stage = h_resizable("stage")
            .with_state(&self.tools.stage[wide])
            .with_handle_appearance(aurora::handle())
            .children([resizable_panel().child(sheet), beside]);
        let right = match project {
            true => self.render_tool_bar(cx).into_any_element(),
            false => div().flex_none().h_full().w(px(EDGE)).into_any_element(),
        };
        h_flex()
            .size_full()
            .child(left)
            .child(div().flex_1().min_w_0().h_full().child(stage))
            .child(right)
    }

    /// A pane learns whether it shares the width, whether it is the one in front, and which of its
    /// session's tools show.
    fn tell_panes(&self, cx: &mut Context<Self>) {
        let summary = (self.tool_shown(Tool::Summary, cx))
            .then(|| self.inspector_session(cx))
            .flatten();
        let review = (self.review().filter(|_| self.tool_shown(Tool::Review, cx)))
            .and_then(|review| review.read(cx).session().cloned());
        for (ix, pane) in self.panes.iter().enumerate() {
            let place = (self.panes.len() > 1, ix == self.focused_pane);
            let session = match pane {
                Pane::Session(session) => Some(session.clone()),
                Pane::Draft(draft) => {
                    if draft.read_with(cx, |d, _| (d.in_split, d.in_front)) != place {
                        draft.update(cx, |d, cx| {
                            (d.in_split, d.in_front) = place;
                            cx.notify();
                        });
                    }
                    draft.read(cx).starting.clone()
                }
                _ => None,
            };
            let Some(session) = session else { continue };
            let tools = (
                summary.as_ref() == Some(&session),
                review.as_ref() == Some(&session),
            );
            session.update(cx, |s, cx| {
                let now = ((s.in_split, s.in_front), (s.summary_open, s.review_open));
                if now != (place, tools) {
                    (s.in_split, s.in_front) = place;
                    (s.summary_open, s.review_open) = tools;
                    cx.notify();
                }
            });
        }
    }

    /// Every change of what shows renders the workspace, so each page learns here whether it is
    /// on screen.
    fn tell_pages(&self, cx: &App) {
        for (&id, browser) in &self.browsers {
            browser.read(cx).set_shown(self.page_drawn(id, cx), cx);
        }
    }

    /// The page of session `id` is on screen: in the panel, in a pane, or in its session's.
    pub(crate) fn page_drawn(&self, id: EntityId, cx: &App) -> bool {
        let Some(browser) = self.browsers.get(&id) else {
            return false;
        };
        let in_panel = self.in_project(cx)
            && self.tool_over(cx) == Some(Tool::Browser)
            && self.tools_session(cx) == Some(id);
        let in_pane = || {
            self.stage_shown(cx)
                && self.panes.iter().any(|pane| match pane {
                    Pane::Browser(b) => b == browser,
                    Pane::Session(s) => s.entity_id() == id && self.stacked.get(&id) == Some(&true),
                    _ => false,
                })
        };
        in_panel || in_pane()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.settle_tools(window, cx);
        self.sync_home(window, cx);
        self.sync_prompt_slots(cx);
        self.place_toasts(window, cx);
        if !cx.has_active_drag() {
            self.drop_at = None;
        }
        self.tell_panes(cx);
        self.tell_pages(cx);
        let top_bar = self.render_top_bar(window, cx);
        let footer = self.render_bottom_bar(window, cx);
        let middle = match self.settings_view.clone() {
            Some(settings) => settings.into_any_element(),
            None => self.render_middle(window, cx).into_any_element(),
        };

        div()
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::new_session))
            .on_action(cx.listener(Self::toggle_terminal))
            .on_action(cx.listener(Self::new_terminal))
            .on_action(cx.listener(Self::close_terminal_action))
            .on_action(cx.listener(Self::next_terminal_action))
            .on_action(cx.listener(Self::prev_terminal_action))
            .on_action(cx.listener(Self::toggle_summary))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::close_focused_pane))
            .on_action(cx.listener(Self::toggle_browser))
            .on_action(cx.listener(Self::toggle_review))
            .on_action(cx.listener(Self::toggle_files))
            .on_action(cx.listener(Self::search_project))
            .on_action(cx.listener(Self::toggle_devtools))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::toggle_done))
            .on_action(cx.listener(Self::focus_next_pane))
            .on_action(cx.listener(Self::focus_prev_pane))
            .on_action(cx.listener(Self::focus_pane_action))
            .on_action(cx.listener(Self::show_project))
            .on_action(cx.listener(Self::next_project))
            .on_action(cx.listener(Self::prev_project))
            .on_action(cx.listener(Self::close_project))
            .on_action(cx.listener(Self::reopen_project))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::open_palette))
            .on_action(cx.listener(Self::filter_sessions))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_settings(Section::Ai, None, window, cx)
            }))
            // Esc leaves Extensions, as it leaves Settings.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let leaves = this.extensions_open && this.settings_view.is_none();
                if leaves && event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.show_place(this.place, window, cx);
                }
            }))
            .relative()
            .size_full()
            .bg(aurora::frame(cx))
            .text_color(cx.theme().foreground)
            .child(
                v_flex()
                    .size_full()
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(|| "title-bar-row".into())
                            .child(top_bar),
                    )
                    .child(div().flex_1().min_h_0().w_full().child(middle))
                    .child(footer),
            )
    }
}
