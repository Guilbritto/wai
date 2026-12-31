//! The tools of the right bar: a project's Summary, Files, Review, Terminal and Browser, and the
//! panels of extensions. An open tool stands over the sheet, for the session it was opened for, or
//! beside the chat: in a column of its own, in the strip under the panes, as a pane.

use std::collections::{HashMap, HashSet};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::ResizableState;
use gpui_kit::{App, AppContext as _, Context, Entity, EntityId, FocusHandle, Window, px};

use crate::app::{
    SearchProject, ToggleAgents, ToggleBrowser, ToggleFiles, ToggleReview, ToggleTerminal,
};
use crate::campo::keys;
use crate::ext_host::Panel;
use crate::hover::{Hover, Part, Waits};
use crate::review::ReviewPane;
use crate::workspace::{MAX_PANES, Pane, WIDE, Workspace};

mod bar;
mod panel;

pub(crate) use bar::{TOOL_BAR, initials};
pub(crate) use panel::{CLEAR, COLUMN, GAP, HEADER};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Tool {
    /// How the session in focus is going.
    Summary,
    /// The project's files, and the search in them.
    Files,
    /// The session's changes: source control, its pull request, the diff.
    Review,
    Terminal,
    Browser,
    /// An extension's panel, by its view.
    Ext(EntityId),
}

/// Where an open tool stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// In a panel over the sheet: the chat keeps its width.
    Over,
    /// Beside the chat, which gives it room.
    Beside,
}

/// One of wai's own tools as the bar and the panel show it.
pub(crate) struct Own {
    pub(crate) tool: Tool,
    /// Its key in what the user hid, ordered and moved (`pins`, `AppState`).
    pub(crate) key: &'static str,
    /// The element id of its icon in the bar.
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) icon: Lucide,
    pub(crate) keys: &'static str,
}

const REVIEW: &str = "wai.review-toggle";
pub(crate) const TERMINAL: &str = "wai.terminal";
const BROWSER: &str = "wai.browser-toggle";

const OWN: [Own; 5] = [
    Own {
        tool: Tool::Summary,
        key: "wai.agents-toggle",
        id: "topbar-agents",
        name: "Summary",
        icon: Lucide::ListChecks,
        keys: keys("⌘⌥B", "Ctrl+Alt+B"),
    },
    Own {
        tool: Tool::Files,
        key: "wai.files",
        id: "tab-files",
        name: "Files",
        icon: Lucide::FolderOpen,
        keys: keys("⌘⇧E", "Ctrl+Shift+E"),
    },
    Own {
        tool: Tool::Review,
        key: REVIEW,
        id: "topbar-review",
        name: "Review",
        icon: Lucide::Diff,
        keys: keys("⌘⌥R", "Ctrl+Alt+R"),
    },
    Own {
        tool: Tool::Terminal,
        key: TERMINAL,
        id: "topbar-terminal",
        name: "Terminal",
        icon: Lucide::SquareTerminal,
        keys: keys("⌃`", "Ctrl+`"),
    },
    Own {
        tool: Tool::Browser,
        key: BROWSER,
        id: "topbar-browser",
        name: "Browser",
        icon: Lucide::Globe,
        keys: keys("⌘⇧B", "Ctrl+Shift+B"),
    },
];

/// wai's tools in the bar's order. The Browser only where this build has one.
pub(crate) fn own() -> impl Iterator<Item = &'static Own> {
    (OWN.iter()).filter(|own| own.tool != Tool::Browser || crate::browser::BUILT)
}

/// Which tools are open, and where. By key: an extension's panel shows again when its process
/// comes back.
pub(crate) struct Tools {
    /// Over the sheet, for each session; `None` is a pane without one.
    over: HashMap<Option<EntityId>, String>,
    /// In the column right of the sheet, for all.
    pub(crate) column: Option<String>,
    /// The window has no room for the column: its tool shows over the sheet. Each draw sets it.
    pub(crate) narrow: bool,
    /// The window has no room for the browser over the sheet (`BROWSER_MIN + CLEAR`).
    pub(crate) browser_narrow: bool,
    /// The sessions whose agent opened a page while Browser is set to open over the chat: it
    /// waits there for the user.
    pub(crate) waiting_pages: HashSet<EntityId>,
    /// Files shows its Search.
    pub(crate) searching: bool,
    /// Review while the panel has it. Beside the chat it is a pane.
    pub(crate) review: Option<Entity<ReviewPane>>,
    /// The panel's and the column's.
    focus: [FocusHandle; 2],
    /// Hover peek over the sheet when the pointer rests on a bar icon.
    pub(crate) peek: Entity<Hover<Tool>>,
    /// How the user split the row between the sheet and the column: as it opens, and widened.
    pub(crate) stage: [Entity<ResizableState>; 2],
}

impl Tools {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self {
            over: HashMap::new(),
            column: None,
            narrow: false,
            browser_narrow: false,
            waiting_pages: HashSet::new(),
            searching: false,
            review: None,
            focus: [cx.focus_handle(), cx.focus_handle()],
            peek: cx.new(|_| {
                Hover::new(Waits {
                    open: 200,
                    next: 70,
                    close: 260,
                })
            }),
            stage: [
                cx.new(|_| ResizableState::default()),
                cx.new(|_| ResizableState::default()),
            ],
        }
    }

    /// `session` ended: what was open over it goes.
    pub(crate) fn forget(&mut self, session: EntityId) {
        self.over.remove(&Some(session));
        self.waiting_pages.remove(&session);
        self.drop_review();
    }

    /// The icon of the tool `key` was hidden: it closes where its icon would be lit for it. A
    /// strip and a pane stay, they have controls of their own.
    pub(crate) fn hide(&mut self, key: &str) {
        self.over.retain(|_, open| open != key);
        if self.column.as_deref() == Some(key) {
            self.column = None;
        }
        self.drop_review();
    }

    /// Removes `key` from every session's floating panel.
    pub(crate) fn drop_over(&mut self, key: &str) {
        self.over.retain(|_, open| open != key);
    }

    /// Review goes with the last session it is open over: its comments are the sessions'.
    fn drop_review(&mut self) {
        if !self.over.values().any(|open| open == REVIEW) {
            self.review = None;
        }
    }
}

impl Workspace {
    /// The extension's panel that `tool` is, unless it is gone.
    fn ext_panel<'a>(&self, tool: Tool, cx: &'a App) -> Option<&'a Panel> {
        let Tool::Ext(view) = tool else {
            return None;
        };
        (self.ext_host.read(cx).panels().iter()).find(|p| p.view.entity_id() == view)
    }

    /// `tool`'s key in what the user hid, ordered and moved; none for a panel that is gone.
    pub(crate) fn tool_key(&self, tool: Tool, cx: &App) -> Option<String> {
        let own = own().find(|own| own.tool == tool);
        own.map(|own| own.key.to_string())
            .or_else(|| self.ext_panel(tool, cx).map(|p| p.key()))
    }

    /// The tool of `key`, while there is one.
    fn tool_at(&self, key: &str, cx: &App) -> Option<Tool> {
        let own = own().find(|own| own.key == key).map(|own| own.tool);
        own.or_else(|| {
            let panels = self.ext_host.read(cx).rail_panels();
            let panel = panels.into_iter().find(|p| !p.main() && p.key() == key)?;
            Some(Tool::Ext(panel.view.entity_id()))
        })
    }

    /// The session whose tools show.
    pub(crate) fn tools_session(&self, cx: &App) -> Option<EntityId> {
        self.inspector_session(cx).map(|s| s.entity_id())
    }

    /// The tool the session in focus has over the sheet.
    fn own_over(&self, cx: &App) -> Option<Tool> {
        let key = self.tools.over.get(&self.tools_session(cx))?;
        self.tool_at(key, cx)
    }

    /// The tool in the panel over the sheet: the session's own, else the column's where that has
    /// no room.
    pub(crate) fn tool_over(&self, cx: &App) -> Option<Tool> {
        let column = self.tools.column.as_ref().filter(|_| self.tools.narrow);
        self.own_over(cx)
            .or_else(|| column.and_then(|key| self.tool_at(key, cx)))
    }

    /// The tool in the column.
    pub(crate) fn tool_column(&self, cx: &App) -> Option<Tool> {
        let key = self.tools.column.as_ref().filter(|_| !self.tools.narrow)?;
        self.tool_at(key, cx)
    }

    /// How `tool` is open for the session in focus, also behind another place or a page.
    pub(crate) fn tool_form(&self, tool: Tool, cx: &App) -> Option<Form> {
        if self.tool_over(cx) == Some(tool) {
            return Some(Form::Over);
        }
        let beside = match tool {
            Tool::Review => self.review_pane().is_some(),
            Tool::Terminal => self.terminal_visible,
            Tool::Browser => self.browser_shown(cx),
            Tool::Ext(view) if self.main_panel(tool, cx) => (self.panes.iter())
                .any(|pane| matches!(pane, Pane::Extension(v) if v.entity_id() == view)),
            Tool::Summary | Tool::Files | Tool::Ext(_) => self.tool_column(cx) == Some(tool),
        };
        beside.then_some(Form::Beside)
    }

    /// `tool` is on screen. A wide panel covers what is in the sheet, not what is over it or right
    /// of it.
    pub(crate) fn tool_shown(&self, tool: Tool, cx: &App) -> bool {
        let clear = self.tool_over(cx) == Some(tool) || self.tool_column(cx) == Some(tool);
        self.in_project(cx) && self.tool_form(tool, cx).is_some() && (clear || !self.wide_shown(cx))
    }

    /// `tool` is an extension's `main` panel: a pane, never a panel or a column.
    pub(crate) fn main_panel(&self, tool: Tool, cx: &App) -> bool {
        self.ext_panel(tool, cx).is_some_and(|p| p.main())
    }

    /// `tool` is an extension's `wide` panel: it takes all the room over the sheet.
    pub(crate) fn wide_panel(&self, tool: Tool, cx: &App) -> bool {
        self.ext_panel(tool, cx).is_some_and(|p| p.wide)
    }

    /// Whether a wide panel covers the sheet.
    pub(crate) fn wide_shown(&self, cx: &App) -> bool {
        (self.tool_over(cx)).is_some_and(|tool| self.wide_panel(tool, cx))
    }

    /// A wide panel over the sheet closes: something else shows there.
    pub(crate) fn close_wide(&mut self, cx: &App) {
        let wide: Vec<_> = self
            .tools
            .over
            .iter()
            .filter(|(_, key)| {
                self.tool_at(key, cx)
                    .is_some_and(|t| self.wide_panel(t, cx))
            })
            .map(|(session, _)| *session)
            .collect();
        for session in wide {
            self.tools.over.remove(&session);
        }
    }

    /// There is room for `tool` beside the chat.
    fn fits_beside(&self, tool: Tool, cx: &App) -> bool {
        match tool {
            Tool::Terminal | Tool::Browser => true,
            Tool::Review => {
                self.panes.len() < MAX_PANES
                    || (self.panes.iter()).any(|pane| matches!(pane, Pane::Empty(_)))
            }
            Tool::Summary | Tool::Files | Tool::Ext(_) => {
                !self.tools.narrow && !self.wide_panel(tool, cx)
            }
        }
    }

    /// Where `tool` opens: where the user last put it, else beside the chat for the Browser, and
    /// in a split for every tool, as a panel would cover the other pane.
    pub(crate) fn form_of(&self, tool: Tool, cx: &App) -> Form {
        if tool == Tool::Browser && self.tools.browser_narrow {
            return Form::Beside;
        }
        let chosen = (self.tool_key(tool, cx)).and_then(|key| self.beside.get(&key).copied());
        let beside = chosen.unwrap_or(tool == Tool::Browser || self.panes.len() > 1);
        match beside && self.fits_beside(tool, cx) {
            true => Form::Beside,
            false => Form::Over,
        }
    }

    /// Opens `tool`, or shows it where it is open already. What covers the project gives way.
    pub(crate) fn open_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.ext_panel(tool, cx).filter(|p| p.main()) {
            return self.open_panel(panel.view.clone(), true, window, cx);
        }
        self.uncover(window, cx);
        if tool == Tool::Terminal && self.terminal_tabs().is_empty() {
            self.open_terminal(window, cx);
            return;
        }
        self.reveal_tool(tool, true, window, cx);
    }

    /// `open_tool` for what is not the user's doing: Settings stays, and so does the focus.
    pub(crate) fn show_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.enter_project(cx);
        self.reveal_tool(tool, false, window, cx);
    }

    fn reveal_tool(
        &mut self,
        tool: Tool,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.tool_form(tool, cx) {
            Some(_) => cx.notify(),
            None => self.put_tool(tool, self.form_of(tool, cx), focus, window, cx),
        }
    }

    /// Puts `tool` in `form` and out of the other one. `focus`: a shell and a page take the keys.
    fn put_tool(
        &mut self,
        tool: Tool,
        form: Form,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.tool_key(tool, cx) else {
            return;
        };
        match form {
            Form::Over => {
                if tool == Tool::Browser {
                    let Some(session) =
                        (self.inspector_session(cx)).filter(|s| self.sessions.contains(s))
                    else {
                        return;
                    };
                    let page = self.lift_browser(&session, window, cx);
                    if focus {
                        page.update(cx, |page, cx| page.focus(window, cx));
                    }
                }
                if self.tools.column.as_ref() == Some(&key) {
                    self.tools.column = None;
                }
                if tool == Tool::Review {
                    self.lift_review(window, cx);
                }
                if tool == Tool::Terminal {
                    self.terminal_visible = false;
                }
                let session = self.tools_session(cx);
                self.tools.over.insert(session, key);
                self.tools.drop_review();
            }
            Form::Beside => {
                self.tools.over.retain(|_, open| *open != key);
                match tool {
                    Tool::Review => {
                        self.review_beside(window, cx);
                    }
                    Tool::Terminal => self.terminal_visible = true,
                    Tool::Browser => {
                        let pane = self.browser_beside(window, cx);
                        if let Some(ix) = pane.filter(|_| focus) {
                            self.focus_pane(ix, window, cx);
                        }
                    }
                    _ => self.tools.column = Some(key),
                }
            }
        }
        if tool == Tool::Terminal
            && focus
            && let Some(terminal) = self.terminal().cloned()
        {
            terminal.update(cx, |t, cx| t.activate(window, cx));
        }
        self.sync_review(cx);
        self.refresh_source_control(cx);
        self.save_state(cx);
        cx.notify();
    }

    /// Closes `tool`, wherever it is open. The focus it had goes back to the pane.
    pub(crate) fn close_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.tool_form(tool, cx) else {
            return;
        };
        let focused = self.tools.focus[form as usize].contains_focused(window, cx)
            || (tool == Tool::Terminal
                && self
                    .terminal()
                    .is_some_and(|t| t.read(cx).is_focused(window)));
        match (form, tool) {
            (Form::Over, _) if self.own_over(cx) == Some(tool) => {
                let session = self.tools_session(cx);
                self.tools.over.remove(&session);
                if tool == Tool::Browser
                    && let Some(id) = session
                {
                    self.browser_hidden.insert(id);
                }
                self.tools.drop_review();
            }
            (Form::Beside, Tool::Review) => {
                if let Some(ix) = self.review_pane() {
                    return self.close_pane(ix, window, cx);
                }
            }
            (Form::Beside, Tool::Browser) => {
                return self.close_browser_beside(window, cx);
            }
            (Form::Beside, Tool::Terminal) => self.terminal_visible = false,
            _ => self.tools.column = None,
        }
        if focused {
            self.regain_focus(window, cx);
        }
        self.save_state(cx);
        cx.notify();
    }

    /// Closes any open hover peek immediately.
    pub(crate) fn close_peek(&mut self, cx: &mut Context<Self>) {
        self.tools.peek.update(cx, |h, cx| h.close(cx));
    }

    /// Reports hover over `tool`'s icon (`Anchor`) or peek card (`Card`).
    pub(crate) fn hover_tool(
        &mut self,
        tool: Tool,
        part: Part,
        over: bool,
        cx: &mut Context<Self>,
    ) {
        if over && part == Part::Anchor && self.tool_shown(tool, cx) {
            return;
        }
        self.tools
            .peek
            .update(cx, |h, cx| h.hovered(tool, part, over, cx));
    }

    /// Opens `tool`, or closes it when it is on screen. A main panel's pane has its own ×: here
    /// it shows alone.
    pub(crate) fn toggle_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_peek(cx);
        if tool == Tool::Terminal {
            return self.toggle_terminal(&ToggleTerminal, window, cx);
        }
        if tool == Tool::Browser {
            return self.toggle_browser(&ToggleBrowser, window, cx);
        }
        if self.tool_shown(tool, cx) && !self.main_panel(tool, cx) {
            return self.close_tool(tool, window, cx);
        }
        self.tools.searching = false;
        self.open_tool(tool, window, cx);
    }

    /// The header's button: `tool` goes to `form`, and opens there from now on.
    pub(crate) fn move_tool(
        &mut self,
        tool: Tool,
        form: Form,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = self.tool_key(tool, cx) {
            self.beside.insert(key, form == Form::Beside);
            self.put_tool(tool, form, true, window, cx);
        }
    }

    /// The header's button: the panel or the column takes more room, or the usual one again.
    fn widen_tools(&mut self, cx: &mut Context<Self>) {
        self.tool_wide = !self.tool_wide;
        self.save_state(cx);
        cx.notify();
    }

    /// On each draw: a panel whose place is now beside the chat goes there, and the focus stays
    /// where it is. The panes were split under it, or the window got the room for its column. A
    /// peek ends when its tool shows, or the project does not: else it would come back with them.
    pub(crate) fn settle_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let width = window.viewport_size().width;
        self.tools.narrow = width < px(WIDE);
        self.tools.browser_narrow = width < px(crate::workspace::BROWSER_MIN + CLEAR);
        if let Some(tool) = self.own_over(cx)
            && self.form_of(tool, cx) == Form::Beside
        {
            self.put_tool(tool, Form::Beside, false, window, cx);
        }
        let peek = self.tools.peek.read(cx).shown().copied();
        if peek.is_some_and(|tool| !self.in_project(cx) || self.tool_shown(tool, cx)) {
            self.close_peek(cx);
        }
    }

    /// A file opens in the panes: a panel that stays over them closes, or it would cover it.
    pub(crate) fn clear_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tool) = self.tool_over(cx)
            && self.form_of(tool, cx) == Form::Over
        {
            self.close_tool(tool, window, cx);
        }
    }

    /// For the next launch: the tool over the sheet, for the session in focus.
    pub(crate) fn saved_over(&self, cx: &App) -> Option<String> {
        self.tools.over.get(&self.tools_session(cx)).cloned()
    }

    /// The last run's tools. An extension's panel shows once its process is up.
    pub(crate) fn restore_tools(
        &mut self,
        over: Option<String>,
        column: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tools.column = column;
        // Two were open: the terminal in its strip.
        if over.is_some() && self.tool_over(cx) == Some(Tool::Terminal) {
            self.put_tool(Tool::Terminal, Form::Beside, false, window, cx);
        }
        match over.as_deref() {
            Some(REVIEW) => self.lift_review(window, cx),
            Some(TERMINAL) if self.terminal_tabs().is_empty() => {
                self.open_terminal(window, cx);
            }
            Some(BROWSER) => {
                return self.put_tool(Tool::Browser, Form::Over, false, window, cx);
            }
            _ => {}
        }
        let session = self.tools_session(cx);
        self.tools.over.extend(over.map(|key| (session, key)));
        self.sync_review(cx);
    }

    /// The tool whose panel or column has the focus.
    pub(crate) fn focused_tool(&self, window: &Window, cx: &App) -> Option<Tool> {
        let [over, column] = &self.tools.focus;
        let over = self
            .tool_over(cx)
            .filter(|_| over.contains_focused(window, cx));
        over.or_else(|| (self.tool_column(cx)).filter(|_| column.contains_focused(window, cx)))
    }

    pub(crate) fn toggle_summary(
        &mut self,
        _: &ToggleAgents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_tool(Tool::Summary, window, cx)
    }

    pub(crate) fn toggle_files(
        &mut self,
        _: &ToggleFiles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_tool(Tool::Files, window, cx)
    }

    pub(crate) fn toggle_review(
        &mut self,
        _: &ToggleReview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_tool(Tool::Review, window, cx)
    }

    /// ⌘⇧F: Files on its Search side, the caret in the query.
    pub(crate) fn search_project(
        &mut self,
        _: &SearchProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tools.searching = true;
        self.open_tool(Tool::Files, window, cx);
        window.focus(&self.search.read(cx).query_focus(cx), cx);
    }
}

#[cfg(test)]
mod tests;
