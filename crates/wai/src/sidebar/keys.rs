//! The list from the keyboard: the arrows go from row to row, the row that takes the focus comes
//! into view, and a group's or a work area's heading opens its menu.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::base::ObservedElement;
use gpui_kit::*;

use super::rows::{KeyedMenu, MenuBuild, keyed_menu, menu_key, over_rows};
use crate::chat::ChatSession;
use crate::workspace::{Renamed, Workspace};

/// The menu a group's or a work area's heading has open from the keyboard.
pub(crate) type HeldMenu = (Renamed, KeyedMenu);

#[derive(Default)]
pub(crate) struct Keys {
    /// What the arrows stop at: the rows and headings of the last frame.
    stops: RefCell<Vec<FocusHandle>>,
    /// The focus of what has no view of its own to keep it, by name.
    named: RefCell<HashMap<String, FocusHandle>>,
    /// Around the rows and headings.
    body: OnceCell<FocusHandle>,
    pub(super) scroll: ScrollHandle,
    /// The row the keyboard last brought into view.
    seen: RefCell<Option<FocusHandle>>,
}

impl Keys {
    pub(super) fn body(&self, cx: &App) -> &FocusHandle {
        self.body.get_or_init(|| cx.focus_handle())
    }

    /// Before the list draws: its rows and headings say where they are again.
    pub(super) fn start(&self, window: &Window, cx: &App) {
        self.stops.borrow_mut().clear();
        if !self.body(cx).contains_focused(window, cx) {
            self.seen.take();
        }
    }

    pub(super) fn stop(&self, handle: &FocusHandle) {
        self.stops.borrow_mut().push(handle.clone());
    }

    /// The focus of `name`, a heading or a row without a view of its own.
    fn named(&self, name: String, cx: &App) -> FocusHandle {
        let mut named = self.named.borrow_mut();
        let handle = named.entry(name);
        let handle = handle.or_insert_with(|| cx.focus_handle().tab_stop(true));
        handle.clone()
    }

    /// Scrolls the list to `handle`, at `bounds`, when the keyboard has just brought the focus to
    /// it.
    pub(super) fn reveal(
        &self,
        handle: &FocusHandle,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !handle.is_focused(window)
            || !window.last_input_was_keyboard()
            || self.seen.borrow().as_ref() == Some(handle)
        {
            return;
        }
        self.seen.replace(Some(handle.clone()));
        // Clear of the edges, its ring whole.
        const CLEAR: Pixels = px(8.);
        let view = self.scroll.bounds();
        let up = (view.top() + CLEAR - bounds.top()).max(px(0.));
        let down = (bounds.bottom() + CLEAR - view.bottom()).max(px(0.));
        let offset = self.scroll.offset();
        let y = (offset.y + up - down).min(px(0.));
        if y == offset.y {
            return;
        }
        self.scroll.set_offset(point(offset.x, y));
        // A frame that is being drawn cannot ask for the next one.
        let list = window.current_view();
        cx.defer(move |cx| cx.notify(list));
    }

    /// Makes `el` a stop of Tab and of the arrows, its focus kept under `name`.
    pub(super) fn at(
        self: &Rc<Self>,
        el: Stateful<Div>,
        name: String,
        cx: &App,
    ) -> ObservedElement<Stateful<Div>> {
        let handle = self.named(name, cx);
        self.stop(&handle);
        let (keys, of) = (self.clone(), handle.clone());
        el.relative().test_support().track_focus(&handle).child(
            canvas(
                move |bounds, window, cx| keys.reveal(&of, bounds, window, cx),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    /// The focus on the next stop after the one that has it, or on the one before; past the ends
    /// it stays. From the search, the first one.
    pub(super) fn step(&self, down: bool, window: &mut Window, cx: &mut App) {
        let Some(from) = window.focused(cx) else {
            return;
        };
        let body = self.body(cx).clone();
        let inside = |handle: &FocusHandle, window: &Window| body.contains(handle, window);
        let mut entered = inside(&from, window);
        // Around the whole window at most: a focus Tab does not reach would never come back.
        for _ in 0..10_000 {
            match down {
                true => window.focus_next(cx),
                false => window.focus_prev(cx),
            }
            let now = window.focused(cx).filter(|now| *now != from);
            let Some(now) = now else { break };
            let within = inside(&now, window);
            if within && self.stops.borrow().contains(&now) {
                return;
            }
            if entered && !within {
                break;
            }
            entered |= within;
        }
        window.focus(&from, cx);
    }
}

impl Workspace {
    /// The arrows in the list: up and down go from row to row (up from the first, to the search).
    pub(super) fn list_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = self.lines.keys.clone();
        let plain = !event.keystroke.modifiers.modified();
        if !plain || self.renaming.is_some() || !keys.body(cx).contains_focused(window, cx) {
            return;
        }
        let down = match event.keystroke.key.as_str() {
            "down" => true,
            "up" => false,
            _ => return,
        };
        cx.stop_propagation();
        let from = window.focused(cx);
        keys.step(down, window, cx);
        if !down && !self.list_folded && window.focused(cx) == from {
            self.sessions_filter
                .update(cx, |input, cx| input.focus(window, cx));
        }
    }

    /// The rows under `session` that its chevron shows and hides, from the keyboard: right shows
    /// them, left hides them.
    pub(super) fn unfold_key(
        session: &Entity<ChatSession>,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let open = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => return false,
            "right" => true,
            "left" => false,
            _ => return false,
        };
        let s = session.read(cx);
        if s.subagents_open == open || super::list::child_count(&s.model) == 0 {
            return false;
        }
        session.update(cx, |s, cx| s.set_rows_open(open, s.idle_open, cx));
        cx.notify();
        true
    }

    /// A key on the heading of `what`: Shift+F10 opens its menu under it, right unfolds it and
    /// left folds it.
    pub(super) fn heading_key(
        &mut self,
        what: Renamed,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming.is_some() || self.heading_menu.is_some() {
            return;
        }
        if menu_key(event) {
            cx.stop_propagation();
            let build = Self::heading_menu_of(cx.weak_entity(), what.clone());
            let back = window.focused(cx);
            let closed = move |this: &mut Self, held, window: &mut Window, cx: &mut Context<_>| {
                this.heading_menu = None;
                if let Some(back) = back.as_ref().filter(|_| held) {
                    window.focus(back, cx);
                }
                cx.notify();
            };
            self.heading_menu = Some((what, keyed_menu(build, closed, window, cx)));
            return cx.notify();
        }
        let fold = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => return,
            "left" => true,
            "right" => false,
            _ => return,
        };
        let folded = match what {
            Renamed::Group(ix) => self.groups.get(ix).map(|g| g.collapsed),
            Renamed::Area(ix) => self.work_areas.get(ix).map(|a| a.collapsed),
            Renamed::Session(_) => None,
        };
        if folded == Some(!fold) {
            cx.stop_propagation();
            self.fold_heading(&what, cx);
        }
    }

    /// Folds the group or the work area `what`, or unfolds it; not while the search has text.
    pub(super) fn fold_heading(&mut self, what: &Renamed, cx: &mut Context<Self>) {
        if self.filtering(cx) {
            return;
        }
        let collapsed = match what {
            Renamed::Group(ix) => self.groups.get_mut(*ix).map(|g| &mut g.collapsed),
            Renamed::Area(ix) => self.work_areas.get_mut(*ix).map(|a| &mut a.collapsed),
            Renamed::Session(_) => None,
        };
        if let Some(collapsed) = collapsed {
            *collapsed = !*collapsed;
        }
        self.save_state(cx);
        cx.notify();
    }

    /// Under the heading of `what`, its menu while the keyboard has it open.
    pub(super) fn held_menu(&self, what: &Renamed) -> Option<impl IntoElement + use<>> {
        let (of, (menu, _)) = self.heading_menu.as_ref()?;
        let menu = (of == what).then(|| menu.clone())?;
        let under = div()
            .absolute()
            .top(relative(1.))
            .left(px(super::list::SIDE));
        Some(under.child(over_rows(menu)))
    }

    /// The menu of a group's or a work area's heading, for a right click and for Shift+F10.
    pub(super) fn heading_menu_of(workspace: WeakEntity<Self>, what: Renamed) -> MenuBuild {
        Rc::new(move |menu, _, cx| super::groups::heading_menu(menu, &workspace, &what, cx))
    }
}
