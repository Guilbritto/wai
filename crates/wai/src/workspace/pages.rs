//! What else than a session fills a pane or shares it: the browser, Review, an extension's panel.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use wai_ext::ExtId;

use super::{MAX_PANES, Pane, Workspace};
use crate::app::{ToggleBrowser, ToggleDevTools};
use crate::appearance::fonts;
use crate::browser::{AgentMouse, AgentState, BrowserPane};
use crate::chat::ChatSession;
use crate::ext_host::PanelIcon;
use crate::ext_panel::ExtPanel;
use crate::review::{ReviewEvent, ReviewPane};
use crate::tools::{Form, Tool};
use crate::{aurora, campo};

/// The narrowest page the browser opens beside its session at: below it many sites switch to
/// their phone layout, so the page takes the session's pane as a second tab instead.
pub(crate) const BROWSER_MIN: f32 = 768.;

impl Workspace {
    /// The session Review shows: the newest one focused that is still open and in this project
    /// or on screen, else the focused pane's.
    fn reviewed_session(&self, cx: &App) -> Option<Entity<ChatSession>> {
        let focused = self.panes.get(self.focused_pane).and_then(Pane::session);
        let shown = |s: &_| self.panes.iter().any(|p| p.session() == Some(s));
        (self.focus_history.iter().rev())
            .filter_map(WeakEntity::upgrade)
            .find(|s| self.sessions.contains(s) && (self.in_tab(s, cx) || shown(s)))
            .or_else(|| focused.filter(|s| self.sessions.contains(s)).cloned())
    }

    /// Tells an open Review which session it shows now.
    pub(crate) fn sync_review(&self, cx: &mut Context<Self>) {
        if let Some(review) = self.review().cloned() {
            let session = self.reviewed_session(cx);
            review.update(cx, |r, cx| r.set_session(session, cx));
        }
    }

    /// R57: the pane an extension's session takes: its last session's (or its start's), else an
    /// empty one, else a new one while there are fewer than `MAX_PANES`. `None` when no pane is
    /// free (each shows a user's session, the editor or another start): it opens in the open
    /// list only. R61: never the focused pane, its own session's or an empty one (the user is
    /// in it, maybe reading why their start failed).
    pub(super) fn ext_pane(&mut self, ext: &ExtId) -> Option<usize> {
        let (last, focused) = (self.ext_sessions.get(ext), self.focused_pane);
        let theirs = self
            .panes
            .iter()
            .enumerate()
            .position(|(ix, pane)| match pane {
                Pane::Session(session) => ix != focused && Some(&session.entity_id()) == last,
                Pane::Preparing { by_extension, .. } => by_extension.as_ref() == Some(ext),
                _ => false,
            });
        let empty = || {
            (self.panes.iter().enumerate())
                .position(|(ix, p)| ix != focused && matches!(p, Pane::Empty(_)))
        };
        if let Some(ix) = theirs.or_else(empty) {
            return Some(ix);
        }
        (self.panes.len() < MAX_PANES).then(|| {
            self.panes.push(Pane::Empty(None));
            self.panes.len() - 1
        })
    }

    /// Shows `view`, a main panel. `focus`: the user clicked it, and it shows alone
    /// (`show_alone`). An extension's `panel/open` never takes the keyboard: the panel goes in the
    /// pane that shows it, else in the session pane (`session_pane`), and a session there stays
    /// open in the sidebar.
    pub(crate) fn open_panel(
        &mut self,
        view: Entity<ExtPanel>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enter_project(cx);
        if focus {
            return self.show_alone(Pane::Extension(view), window, cx);
        }
        if !(self.panes.iter()).any(|p| matches!(p, Pane::Extension(v) if *v == view)) {
            let ix = self.session_pane();
            self.panes[ix] = Pane::Extension(view);
        }
        self.save_state(cx);
        cx.notify();
    }

    /// Closes the panes of main panels that are gone (`live`: the views still shown), as when
    /// their extension stops, crashes or is disabled. The focus stays where it was unless it
    /// was on such a pane; then it lands on its neighbour.
    pub(super) fn close_gone_panels(
        &mut self,
        live: &[EntityId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gone = |p: &Pane| matches!(p, Pane::Extension(v) if !live.contains(&v.entity_id()));
        self.drop_hidden(gone);
        let mut closed = false;
        while let Some(ix) = self.panes.iter().position(gone) {
            closed = true;
            if ix == self.focused_pane || self.panes.len() == 1 {
                self.drop_pane(ix, window, cx);
            } else {
                self.panes.remove(ix);
                if self.focused_pane > ix {
                    self.focused_pane -= 1;
                }
            }
        }
        if closed {
            self.save_state(cx);
        }
    }

    /// ⌘⇧B: shows or hides the focused session's browser in its chosen form (beside by default,
    /// or over the sheet when the user moved it there and the window allows `BROWSER_MIN`).
    pub(crate) fn toggle_browser(
        &mut self,
        _: &ToggleBrowser,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.tool_shown(Tool::Browser, cx);
        if !self.uncover(window, cx) && shown {
            return self.close_tool(Tool::Browser, window, cx);
        }
        self.open_tool(Tool::Browser, window, cx);
    }

    /// Takes pane `ix` out for the tool panel. `session`, when no pane has it, takes its place:
    /// the panel is over that session's chat. A lone pane is left empty.
    fn lift_pane(&mut self, ix: usize, session: Option<&Entity<ChatSession>>) -> Pane {
        let chat = session.and_then(|s| self.session_at(s));
        if chat.is_none() && (session.is_some() || self.panes.len() == 1) {
            let left = session.map_or(Pane::Empty(None), |s| Pane::Session(s.clone()));
            return std::mem::replace(&mut self.panes[ix], left);
        }
        let pane = self.panes.remove(ix);
        let on = match self.focused_pane == ix {
            true => chat.unwrap_or(ix + 1),
            false => self.focused_pane,
        };
        self.focused_pane = if on > ix { on - 1 } else { on }.min(self.panes.len() - 1);
        pane
    }

    /// The pane with `session`'s chat.
    fn session_at(&self, session: &Entity<ChatSession>) -> Option<usize> {
        (self.panes.iter()).position(|p| p.session() == Some(session))
    }

    /// Takes `session`'s browser (made on first use) out of its pane or shared tab: the panel has
    /// it.
    pub(crate) fn lift_browser(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserPane> {
        let browser = self.browser_of(session, window, cx);
        self.stacked.remove(&session.entity_id());
        if let Some(ix) = self.browser_pane_of(session) {
            self.lift_pane(ix, Some(session));
        }
        self.tools.waiting_pages.remove(&session.entity_id());
        browser
    }

    /// Shows the browser of the session in focus beside its chat, or in its pane's second tab
    /// where that is too narrow. Returns its pane.
    pub(crate) fn browser_beside(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let session = self.inspector_session(cx)?;
        let id = session.entity_id();
        self.tools.waiting_pages.remove(&id);
        if let Some(ix) = self.browser_pane_of(&session) {
            return Some(ix);
        }
        let Some(ix) = self.session_at(&session) else {
            // Review of a session whose chat was closed.
            let review = matches!(self.panes[self.focused_pane], Pane::Review(_));
            return review.then(|| self.show_browser(&session, self.focused_pane, window, cx));
        };
        if self.stacked.contains_key(&id) || !self.browser_fits(ix) {
            self.browser_of(&session, window, cx);
            self.stacked.insert(id, true);
            return Some(ix);
        }
        Some(self.show_browser(&session, ix, window, cx))
    }

    /// Hides the browser shown beside the chat of the session in focus.
    pub(crate) fn close_browser_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.inspector_session(cx) else {
            return;
        };
        if let Some(ix) = self.browser_pane_of(&session) {
            return self.close_pane(ix, window, cx);
        }
        if let Some(ix) = self.session_at(&session) {
            self.show_stacked(ix, false, window, cx);
        }
    }

    /// The Review pane, in a pane of its own or in the tool panel.
    pub(crate) fn review(&self) -> Option<&Entity<crate::review::ReviewPane>> {
        self.panes
            .iter()
            .find_map(|pane| match pane {
                Pane::Review(review) => Some(review),
                _ => None,
            })
            .or(self.tools.review.as_ref())
    }

    pub(crate) fn review_pane(&self) -> Option<usize> {
        (self.panes.iter()).position(|pane| matches!(pane, Pane::Review(_)))
    }

    fn make_review(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::review::ReviewPane> {
        let session = self.reviewed_session(cx);
        let review = cx.new(|cx| ReviewPane::new(session, window, cx));
        cx.subscribe_in(
            &review,
            window,
            |this, review, event: &ReviewEvent, window, cx| match event {
                ReviewEvent::Close => this.close_tool(Tool::Review, window, cx),
                ReviewEvent::OpenFile { path, line } => {
                    this.open_file(path.clone(), Some(*line), window, cx)
                }
                ReviewEvent::Discard => {
                    let Some(session) = review.read(cx).session().cloned() else {
                        return;
                    };
                    let n = session.read(cx).review_comments.len();
                    this.confirm(
                        crate::review::diff::discard_question(n),
                        "They are deleted and not sent.",
                        "Discard",
                        move |_, _, cx| session.update(cx, |s, cx| s.set_comments(Vec::new(), cx)),
                        window,
                        cx,
                    )
                }
            },
        )
        .detach();
        review
    }

    /// Moves Review from its pane into the tool panel (making one on first use).
    pub(crate) fn lift_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.review_pane() {
            // Alone in the sheet, it gives its place to the chat it is of.
            let session = self.reviewed_session(cx).filter(|_| self.panes.len() == 1);
            if let Pane::Review(review) = self.lift_pane(ix, session.as_ref()) {
                self.tools.review = Some(review);
            }
        } else if self.tools.review.is_none() {
            self.tools.review = Some(self.make_review(window, cx));
        }
        self.sync_review(cx);
    }

    /// Puts Review in a pane beside the chat, reusing the panel's view when there is one.
    pub(crate) fn review_beside(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::review::ReviewPane> {
        if let Some(ix) = self.review_pane()
            && let Pane::Review(review) = &self.panes[ix]
        {
            return review.clone();
        }
        let review = (self.tools.review.take()).unwrap_or_else(|| self.make_review(window, cx));
        let (len, focused) = (self.panes.len(), self.focused_pane);
        let empty = (self.panes.iter()).position(|p| matches!(p, Pane::Empty(_)));
        let ix = empty.unwrap_or_else(|| {
            if len < MAX_PANES {
                self.panes.push(Pane::Empty(None));
                len
            } else {
                (0..len)
                    .rev()
                    .find(|&ix| ix != focused && !matches!(self.panes[ix], Pane::Editor(_)))
                    .unwrap_or(len - 1)
            }
        });
        self.panes[ix] = Pane::Review(review.clone());
        self.sync_review(cx);
        cx.notify();
        review
    }

    /// The Review pane, made on first use in the first empty pane, else a new one to the right
    /// while there are fewer than `MAX_PANES`, else the last pane that is not focused (and is not
    /// the editor's, whose tabs would go). The focus stays where it was.
    #[cfg(any(test, feature = "demo"))]
    pub(crate) fn open_review(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::review::ReviewPane> {
        self.review_beside(window, cx)
    }

    /// Review on its Uncommitted tab with `file` at the top (SC-21).
    pub(crate) fn open_review_at(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_tool(Tool::Review, window, cx);
        if let Some(review) = self.review().cloned() {
            review.update(cx, |r, cx| {
                r.show(crate::review::diff::Tab::Uncommitted, file, cx)
            });
        }
    }

    /// ⌥⌘I: the DevTools of the focused browser, or of the focused session's shown browser.
    pub(super) fn toggle_devtools(
        &mut self,
        _: &ToggleDevTools,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let over = (self.tool_over(cx) == Some(Tool::Browser))
            .then(|| self.tools_session(cx))
            .flatten()
            .and_then(|id| self.browsers.get(&id).cloned());
        let browser = over.or_else(|| match &self.panes[self.focused_pane] {
            Pane::Browser(browser) => Some(browser.clone()),
            pane => (pane.session())
                .and_then(|s| self.browser_pane_of(s))
                .and_then(|ix| match &self.panes[ix] {
                    Pane::Browser(browser) => Some(browser.clone()),
                    _ => None,
                })
                .or_else(|| self.stacked_browser(self.focused_pane).cloned()),
        });
        if let Some(browser) = browser {
            browser.update(cx, |b, cx| b.toggle_devtools(window, cx));
        }
    }

    /// Puts `session`'s browser (made on first use) in a pane beside pane `beside`: an empty one,
    /// a new one to the right, or at `MAX_PANES` the next that is neither the focused pane nor
    /// the editor's. Returns its pane.
    fn show_browser(
        &mut self,
        session: &Entity<ChatSession>,
        beside: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let browser = self.browser_of(session, window, cx);
        let (len, focused) = (self.panes.len(), self.focused_pane);
        let empty = (self.panes.iter().enumerate())
            .position(|(ix, p)| ix != beside && matches!(p, Pane::Empty(_)));
        let ix = empty.unwrap_or_else(|| {
            if len < MAX_PANES {
                self.panes.push(Pane::Empty(None));
                len
            } else {
                (1..len)
                    .map(|step| (beside + step) % len)
                    .find(|&ix| ix != focused && !matches!(self.panes[ix], Pane::Editor(_)))
                    .unwrap_or((beside + 1) % len)
            }
        });
        self.panes[ix] = Pane::Browser(browser);
        cx.notify();
        ix
    }

    /// `session`'s browser, made on first use (the page lives while it is hidden).
    fn browser_of(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserPane> {
        self.browser_hidden.remove(&session.entity_id());
        (self.browsers.entry(session.entity_id()))
            .or_insert_with(|| cx.new(|cx| BrowserPane::new(session.downgrade(), window, cx)))
            .clone()
    }

    /// The proxy asks for `token`'s page: its session's browser, made if needed and shown beside
    /// the session when the session is in a pane (a session in no pane takes none), gives CEF's debug port and the page's target id once CEF knows them.
    #[cfg_attr(not(browser), allow(dead_code))]
    pub(crate) fn resolve_browser(
        &mut self,
        token: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<(u16, String)>, String> {
        let session = (self.sessions.iter())
            .find(|s| s.read(cx).browser_token == token)
            .cloned()
            .ok_or_else(|| "No session has this token".to_string())?;
        self.reveal_browser(&session, false, window, cx);
        let browser = self.browsers[&session.entity_id()].clone();
        if let Some(why) = browser.read(cx).unavailable() {
            return Err(why.to_string());
        }
        let upstream = browser.read(cx).upstream(cx);
        if upstream.is_some() {
            browser.update(cx, |b, cx| {
                if b.agent == AgentState::Away {
                    b.agent = AgentState::Driving;
                    cx.notify();
                }
            });
        }
        Ok(upstream)
    }

    /// `session`'s browser, made if needed and shown beside the session when the session is in
    /// a pane (a session in no pane takes none). Too narrow beside it, the page takes a tab in
    /// the session's pane, in front when `front`.
    pub(crate) fn reveal_browser(
        &mut self,
        session: &Entity<ChatSession>,
        front: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = session.entity_id();
        if self.browser_pane_of(session).is_some() {
            return;
        }
        if self.form_of(Tool::Browser, cx) == Form::Over {
            self.browser_of(session, window, cx);
            let here = self.tools_session(cx) == Some(id);
            if front {
                self.open_tool(Tool::Browser, window, cx);
            } else if !here || self.tool_form(Tool::Browser, cx).is_none() {
                self.tools.waiting_pages.insert(id);
                cx.notify();
            }
            return;
        }
        let pane = self.session_at(session);
        if self.stacked.contains_key(&id) {
            if let Some(ix) = pane.filter(|_| front) {
                self.show_stacked(ix, true, window, cx);
            }
            return;
        }
        match pane {
            Some(beside) if self.browser_fits(beside) => {
                _ = self.show_browser(session, beside, window, cx)
            }
            // Too narrow beside it: the page waits in a tab, the chat it works in stays.
            Some(ix) => {
                self.browser_of(session, window, cx);
                self.stacked.insert(id, false);
                match front {
                    true => self.show_stacked(ix, true, window, cx),
                    false => cx.notify(),
                }
            }
            None => _ = self.browser_of(session, window, cx),
        }
    }

    /// Starts the server `BROWSER` calls from agents and terminals reach (links.rs), before
    /// they start. Without the browser in the build, links keep to the system browser.
    pub fn serve_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::browser::BUILT {
            return;
        }
        let (addr, links) = match crate::links::serve(crate::browser::token()) {
            Ok(served) => served,
            Err(e) => return eprintln!("wai: links cannot reach wai's browser: {e}"),
        };
        cx.set_global(crate::links::Links {
            addr,
            on: self.settings.browser.open_links,
            workspace: cx.entity().downgrade(),
            window: window.window_handle(),
        });
        cx.spawn(async move |this, cx| {
            while let Ok(url) = links.recv().await {
                if (this.update(cx, |_, cx| crate::links::open(url, cx))).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// A link opened in wai: in the focused session's page, shown beside it. False when no page
    /// can take it.
    pub(crate) fn open_link(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let session = match &self.panes[self.focused_pane] {
            Pane::Browser(browser) => browser.read(cx).session.upgrade(),
            pane => pane.session().cloned(),
        };
        let Some(session) = session else {
            return false;
        };
        let browser = self.browser_of(&session, window, cx);
        if browser.read(cx).unavailable().is_some() {
            return false;
        }
        browser.update(cx, |b, cx| b.open(url, cx));
        // Settings and the extensions page cover the panes.
        self.uncover(window, cx);
        self.reveal_browser(&session, true, window, cx);
        true
    }

    /// `token`'s agent disconnected from its page.
    #[cfg_attr(not(browser), allow(dead_code))]
    pub(crate) fn agent_left(&mut self, token: &str, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser_of_token(token, cx) {
            browser.update(cx, |b, cx| b.agent_left(cx));
        }
    }

    /// `token`'s agent moved its mouse on its page.
    #[cfg_attr(not(browser), allow(dead_code))]
    pub(crate) fn agent_mouse(&mut self, token: &str, event: AgentMouse, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser_of_token(token, cx) {
            browser.update(cx, |b, cx| b.agent_mouse(event, cx));
        }
    }

    fn browser_of_token(&self, token: &str, cx: &App) -> Option<Entity<BrowserPane>> {
        let session = (self.sessions.iter()).find(|s| s.read(cx).browser_token == token)?;
        self.browsers.get(&session.entity_id()).cloned()
    }

    /// Starts the agents' browser proxy (`browser` builds) and answers its connections.
    pub fn serve_browser(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        #[cfg(browser)]
        {
            let (window, cx) = (_window, _cx);
            let (proxy, events) = match wai_browser::Proxy::start() {
                Ok(started) => started,
                Err(e) => return eprintln!("wai: the browser proxy cannot start: {e}"),
            };
            cx.set_global(crate::browser::BrowserProxy(proxy));
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(event) = events.recv().await {
                    let routed =
                        this.update_in(cx, |this, window, cx| this.on_proxy(event, window, cx));
                    if routed.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    #[cfg(browser)]
    fn on_proxy(
        &mut self,
        event: wai_browser::ProxyEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use wai_browser::{Pointer, ProxyEvent, Upstream};
        let (token, reply) = match event {
            ProxyEvent::Connect { token, reply } => (token, reply),
            ProxyEvent::Closed { token } => return self.agent_left(&token, cx),
            ProxyEvent::Pointer { token, pointer } => {
                let event = match pointer {
                    Pointer::Move { x, y } => AgentMouse::Move(point(px(x), px(y))),
                    Pointer::Ring {
                        x,
                        y,
                        width,
                        height,
                    } => AgentMouse::Ring(Bounds::new(
                        point(px(x), px(y)),
                        size(px(width), px(height)),
                    )),
                };
                return self.agent_mouse(&token, event, cx);
            }
        };
        // CEF may still be starting, and the page tells its target id a moment later.
        cx.spawn_in(window, async move |this, cx| {
            for _ in 0..200 {
                let found = this.update_in(cx, |this, window, cx| {
                    this.resolve_browser(&token, window, cx)
                });
                let answer = match found {
                    Ok(Ok(None)) => None,
                    Ok(Ok(Some((debug_port, target)))) => Some(Ok(Upstream { debug_port, target })),
                    Ok(Err(why)) => Some(Err(why)),
                    Err(_) => return,
                };
                if let Some(answer) = answer {
                    let _ = reply.send(answer);
                    return;
                }
                (cx.background_executor())
                    .timer(std::time::Duration::from_millis(50))
                    .await;
            }
            let _ = reply.send(Err("The page did not start".into()));
        })
        .detach();
    }

    /// The pane showing `session`'s browser.
    fn browser_pane_of(&self, session: &Entity<ChatSession>) -> Option<usize> {
        let browser = self.browsers.get(&session.entity_id())?;
        (self.panes.iter()).position(|p| matches!(p, Pane::Browser(b) if b == browser))
    }

    /// Whether ⌘⇧B would hide a browser: the page of the session in focus is in a pane, or in its
    /// chat's place.
    pub(crate) fn browser_shown(&self, cx: &App) -> bool {
        self.inspector_session(cx).is_some_and(|session| {
            self.browser_pane_of(&session).is_some()
                || (self.session_at(&session)).is_some_and(|ix| self.stacked_browser(ix).is_some())
        })
    }

    /// Whether a browser beside pane `beside` would get `BROWSER_MIN` (a split's panes start
    /// equal). Before the first draw the width is unknown, and it fits.
    pub(crate) fn browser_fits(&self, beside: usize) -> bool {
        if self.tools.browser_narrow {
            return false;
        }
        let width = f32::from(self.panes_width.get());
        let empty = (self.panes.iter().enumerate())
            .any(|(ix, p)| ix != beside && matches!(p, Pane::Empty(_)));
        let count = self.panes.len() + usize::from(!empty && self.panes.len() < MAX_PANES);
        width == 0. || width / count as f32 >= BROWSER_MIN
    }

    /// The browser pane `ix` shows in its session's place.
    pub(super) fn stacked_browser(&self, ix: usize) -> Option<&Entity<BrowserPane>> {
        let id = self.panes.get(ix)?.session()?.entity_id();
        self.stacked.get(&id).copied().filter(|shown| *shown)?;
        self.browsers.get(&id)
    }

    /// Shows the page's tab (`browser`) or the session's in pane `ix`, when they share it.
    fn show_stacked(
        &mut self,
        ix: usize,
        browser: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = (self.panes.get(ix).and_then(Pane::session)).map(|s| s.entity_id()) else {
            return;
        };
        if let Some(shown) = self.stacked.get_mut(&id) {
            *shown = browser;
            self.focus_pane(ix, window, cx);
        }
    }

    /// Drops the page's tab from pane `ix`: the session has it alone again (the page stays open).
    pub(super) fn unstack(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = (self.panes.get(ix).and_then(Pane::session)).map(|s| s.entity_id())
            && self.stacked.remove(&id).is_some()
        {
            self.browser_hidden.insert(id);
            match ix == self.focused_pane {
                true => self.focus_pane(ix, window, cx),
                false => cx.notify(),
            }
        }
    }
}

impl Workspace {
    /// The name in the header of a pane that is no session: `tinta` in the pane with the focus,
    /// `nevoa` in the others, as a session's title.
    fn pane_name(&self, ix: usize, cx: &App) -> Div {
        div()
            .text_size(fonts::ui(cx, 13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(match ix == self.focused_pane {
                true => aurora::tinta(cx),
                false => aurora::nevoa(cx),
            })
    }

    /// A main panel's pane: a slim header (its icon or initials, title, extension, ×) above the
    /// panel.
    pub(super) fn extension_pane(
        &self,
        ix: usize,
        view: &Entity<ExtPanel>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let panel = (self.ext_host.read(cx).panels().iter()).find(|p| p.view == *view);
        let title: SharedString = panel.map_or("".into(), |p| p.title.clone().into());
        let ext_name = panel.map_or("".into(), |p| p.ext_name.clone());
        let mark = match panel.and_then(|p| p.icon.as_ref()) {
            Some(PanelIcon::Lucide(icon)) => Icon::new(*icon).size(px(15.)).into_any_element(),
            Some(PanelIcon::Svg(path)) => svg()
                .external_path(path.clone())
                .size(px(15.))
                .text_color(theme.foreground)
                .into_any_element(),
            None => div()
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(crate::tools::initials(&title))
                .into_any_element(),
        };
        let close = Button::new(("extension-pane-close", ix))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Close pane (the extension keeps running)")
            .accessibility_label("Close pane")
            .on_click(cx.listener(move |this, _, window, cx| {
                // The panes may have changed since this frame drew.
                if matches!(this.panes.get(ix), Some(Pane::Extension(_))) {
                    this.close_pane(ix, window, cx);
                }
            }));
        let header = aurora::pane_bar()
            .child(mark)
            .child(
                self.pane_name(ix, cx)
                    .flex_shrink(1.)
                    .min_w_0()
                    .truncate()
                    .child(title),
            )
            .child(
                div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(theme.muted_foreground)
                    .child(ext_name),
            )
            .child(div().flex_1())
            .child(close);
        v_flex()
            .debug_selector(move || format!("extension-pane-{ix}"))
            .size_full()
            .child(header)
            .child(v_flex().flex_1().min_h_0().child(view.clone()))
    }

    /// A browser's pane: a slim header (globe, "Browser", its session's title, ×) above the page.
    pub(super) fn browser_pane(
        &self,
        ix: usize,
        browser: &Entity<BrowserPane>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let session = browser.read(cx).session.upgrade();
        let title = session.map(|s| crate::sidebar::session_title(s.read(cx)).to_string());
        let close = Button::new(("browser-pane-close", ix))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Hide browser (the page stays open)")
            .accessibility_label("Hide browser")
            .on_click(cx.listener(move |this, _, window, cx| {
                // The panes may have changed since this frame drew.
                if matches!(this.panes.get(ix), Some(Pane::Browser(_))) {
                    this.close_pane(ix, window, cx);
                }
            }));
        let over = (!self.tools.browser_narrow).then(|| {
            campo::bar_button(
                "tool-place",
                Lucide::PanelRight,
                "Show over the chat",
                26.,
                false,
                cx,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.move_tool(Tool::Browser, Form::Over, window, cx)
            }))
            .test_support()
        });
        let header = aurora::pane_bar()
            .child(Icon::new(Lucide::Globe).size(px(15.)))
            .child(self.pane_name(ix, cx).child("Browser"))
            .children(title.map(|t| {
                div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .overflow_hidden()
                    .child(campo::tag(None, t, wai_ext::panel::Tone::Neutral, cx))
            }))
            .child(div().flex_1())
            .children(over)
            .child(close);
        v_flex()
            .debug_selector(move || format!("browser-pane-{ix}"))
            .size_full()
            .child(header)
            .child(v_flex().flex_1().min_h_0().child(browser.clone()))
    }

    /// Review in a pane beside the chat, with the Over button beside its close button.
    pub(super) fn review_column(
        &self,
        review: &Entity<ReviewPane>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let over = campo::bar_button(
            "tool-place",
            Lucide::PanelRight,
            "Show over the chat",
            30.,
            false,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.move_tool(Tool::Review, Form::Over, window, cx)
        }))
        .test_support();
        crate::review::column(review, over.into_any_element(), cx)
    }

    /// A session and its page sharing pane `ix`: a tab for each, then the one shown.
    pub(super) fn stacked_pane(
        &self,
        ix: usize,
        session: &Entity<ChatSession>,
        browser: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let page = self.browsers.get(&session.entity_id()).cloned();
        let title = crate::sidebar::session_title(session.read(cx)).to_string();
        let tab = |id: &'static str, page: bool, icon: Lucide, label: SharedString| {
            aurora::capsule_tab(page == browser, cx)
                .id((id, ix))
                .role(Role::Tab)
                .aria_selected(page == browser)
                .aria_label(label.clone())
                .min_w_0()
                .px_3()
                .gap_1p5()
                .child(Icon::new(icon).size(px(13.)).flex_none())
                .child(
                    div()
                        .min_w_0()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_stacked(ix, page, window, cx)),
                )
        };
        let close = Button::new(("stacked-close", ix))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Hide browser (the page stays open)")
            .accessibility_label("Hide browser")
            .on_click(cx.listener(move |this, _, window, cx| this.unstack(ix, window, cx)));
        let over = (!self.tools.browser_narrow).then(|| {
            campo::bar_button(
                "tool-place",
                Lucide::PanelRight,
                "Show over the chat",
                26.,
                false,
                cx,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.move_tool(Tool::Browser, Form::Over, window, cx)
            }))
            .test_support()
        });
        let tabs = h_flex()
            .w_full()
            .flex_none()
            .px_3()
            .py_2()
            .gap_1()
            .child(tab("stacked-session", false, Lucide::Bot, title.into()))
            .child(tab(
                "stacked-browser",
                true,
                Lucide::Globe,
                "Browser".into(),
            ))
            .child(div().flex_1())
            .children(over)
            .child(close);
        let shown = match (browser, page) {
            (true, Some(page)) => page.into_any_element(),
            _ => session.clone().into_any_element(),
        };
        v_flex()
            .debug_selector(move || format!("stacked-pane-{ix}"))
            .size_full()
            .child(tabs)
            .child(v_flex().flex_1().min_h_0().child(shown))
    }
}
