//! What the pills of the message box open: the choices an agent offers (its model, its effort, the
//! context size, its permission mode), each a named list, in one panel over the pill.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Enter, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::ConfigOption;

use super::composer;
use crate::appearance::fonts;
use crate::{aurora, campo};

/// A list with more values than this has a filter and scrolls.
const SHORT: usize = 8;
const ROW: f32 = 33.;
/// At most this many values, of at most this many letters, stand side by side.
const SIDES: (usize, usize) = (6, 12);

/// One thing the agent lets the user choose.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    /// Tells one from another; the ids of its rows start with it.
    pub id: String,
    pub name: SharedString,
    /// Each value's id and name, in the agent's order.
    pub values: Vec<(String, SharedString)>,
    pub current: Option<String>,
    /// Why it cannot change now.
    pub locked: Option<&'static str>,
    /// What to know about its values, under them.
    pub note: Option<SharedString>,
    /// The pill does not name its value: only the panel shows it.
    pub quiet: bool,
}

impl From<&ConfigOption> for Choice {
    fn from(option: &ConfigOption) -> Self {
        Self {
            id: option.id.clone(),
            name: option.name.clone().into(),
            values: (option.values.iter())
                .map(|v| (v.id.clone(), v.name.clone().into()))
                .collect(),
            current: Some(option.current.clone()),
            locked: None,
            note: None,
            quiet: false,
        }
    }
}

impl Choice {
    /// The permission mode among an agent's `modes`, by id and name; `None` without any.
    pub(super) fn mode<'a>(
        modes: impl Iterator<Item = (&'a String, &'a String)>,
        current: Option<String>,
    ) -> Option<Self> {
        let values: Vec<_> = modes
            .map(|(id, name)| (id.clone(), name.clone().into()))
            .collect();
        (!values.is_empty()).then(|| Self {
            id: "mode".into(),
            name: "Permission mode".into(),
            values,
            current,
            locked: None,
            note: None,
            quiet: false,
        })
    }

    fn value(&self) -> Option<SharedString> {
        let current = self.current.as_ref()?;
        let found = self.values.iter().find(|(id, _)| id == current);
        found.map(|(_, name)| name.clone())
    }

    /// The values the filter lets through; a short list has none.
    fn shown(&self, query: &str) -> impl Iterator<Item = &(String, SharedString)> {
        let query = match self.values.len() > SHORT {
            true => query.trim().to_lowercase(),
            false => String::new(),
        };
        (self.values.iter()).filter(move |(id, name)| {
            name.to_lowercase().contains(&query) || id.to_lowercase().contains(&query)
        })
    }

    fn sides(&self) -> bool {
        let (most, letters) = SIDES;
        let short = |(_, name): &(String, SharedString)| name.chars().count() <= letters;
        self.values.len() <= most && self.values.iter().all(short)
    }
}

/// Which pill opens a panel.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// The shield at the left, for the permission mode.
    Mode,
    /// At the right, for the rest.
    Model,
}

type Read = Rc<dyn Fn(&App) -> Vec<Choice>>;
type Pick = Rc<dyn Fn(&str, String, &mut Window, &mut App)>;
type Back = Rc<dyn Fn(&mut Window, &mut App)>;

/// A pill's panel. The arrows walk over every value, Return picks, Esc closes. With one list, a
/// pick closes it too; with more it stays, for the next.
pub(super) struct Choices {
    /// The pill's id.
    id: &'static str,
    kind: Kind,
    open: bool,
    read: Read,
    pick: Pick,
    /// Puts the caret back in the box's text.
    back: Back,
    focus: FocusHandle,
    filter: Entity<InputState>,
    /// The value the keys are on: its choice's id, then its own.
    cursor: Option<(String, String)>,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 2],
}

impl Choices {
    /// The panel of `host`'s pill `id`: `read` gives its choices, `pick` sets one of them (by its
    /// id) to a value, `back` focuses the box.
    pub(super) fn new<T: 'static>(
        (id, kind): (&'static str, Kind),
        read: fn(&T) -> Vec<Choice>,
        pick: fn(&mut T, &str, String, &mut Window, &mut Context<T>),
        back: fn(&mut T, &mut Window, &mut Context<T>),
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Entity<Self> {
        let host = cx.weak_entity();
        let (reads, picks) = (host.clone(), host.clone());
        cx.new(|cx| {
            let focus = cx.focus_handle();
            let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
            let subscriptions = [
                cx.subscribe(&filter, |this: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) && this.open {
                        this.cursor = this.reach(cx).into_iter().next();
                        this.reveal(cx);
                        cx.notify();
                    }
                }),
                // Another pane, a dialog or another window took the keys.
                cx.on_focus_out(&focus, window, |this, _, _, cx| {
                    this.open = false;
                    cx.notify();
                }),
            ];
            Self {
                id,
                kind,
                open: false,
                read: Rc::new(move |cx| match reads.upgrade() {
                    Some(host) => read(host.read(cx)),
                    None => Vec::new(),
                }),
                pick: Rc::new(move |id, value, window, cx| {
                    let picked =
                        |host: &mut T, cx: &mut Context<T>| pick(host, id, value, window, cx);
                    picks.update(cx, picked).ok();
                }),
                back: Rc::new(move |window, cx| {
                    host.update(cx, |host, cx| back(host, window, cx)).ok();
                }),
                focus,
                filter,
                cursor: None,
                scroll: ScrollHandle::new(),
                _subscriptions: subscriptions,
            }
        })
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    fn query(&self, cx: &App) -> SharedString {
        self.filter.read(cx).value()
    }

    /// The values the keys walk over, as drawn: not those that cannot change now.
    fn reach(&self, cx: &App) -> Vec<(String, String)> {
        let query = self.query(cx);
        let choices = (self.read)(cx);
        let free = choices.iter().filter(|c| c.locked.is_none());
        free.flat_map(|c| c.shown(&query).map(|(id, _)| (c.id.clone(), id.clone())))
            .collect()
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            self.filter
                .update(cx, |filter, cx| filter.set_value("", window, cx));
            let first = (self.read)(cx).into_iter().next();
            self.cursor = first.and_then(|c| Some((c.id, c.current?)));
            self.reveal(cx);
        } else if window.focused(cx).is_none() {
            (self.back)(window, cx);
        }
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        (self.back)(window, cx);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let reach = self.reach(cx);
        let Some(last) = reach.len().checked_sub(1) else {
            return;
        };
        let at = (self.cursor.as_ref()).and_then(|at| reach.iter().position(|v| v == at));
        let next = match at {
            Some(ix) => (ix as isize + by).rem_euclid(reach.len() as isize) as usize,
            None if by > 0 => 0,
            None => last,
        };
        self.cursor = Some(reach[next].clone());
        self.reveal(cx);
        cx.notify();
    }

    /// Scrolls the long list to the cursor.
    fn reveal(&self, cx: &App) {
        let (Some((id, value)), query) = (&self.cursor, self.query(cx)) else {
            return;
        };
        let choices = (self.read)(cx);
        let ix = (choices
            .iter()
            .find(|c| c.id == *id && c.values.len() > SHORT))
        .and_then(|c| c.shown(&query).position(|(id, _)| id == value));
        if let Some(ix) = ix {
            self.scroll.scroll_to_item(ix);
        }
    }

    fn pick_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, value)) = self.cursor.clone().filter(|at| self.reach(cx).contains(at)) {
            self.choose(&id, value, window, cx);
        }
    }

    fn choose(&mut self, id: &str, value: String, window: &mut Window, cx: &mut Context<Self>) {
        let choices = (self.read)(cx);
        let Some(choice) = choices.iter().find(|c| c.id == id && c.locked.is_none()) else {
            return;
        };
        if choice.current.as_ref() != Some(&value) {
            (self.pick)(id, value.clone(), window, cx);
        }
        self.cursor = Some((id.to_string(), value));
        if choices.len() == 1 {
            self.close(window, cx);
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The filter's own: it has the arrows and Return as actions.
        if !self.focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "up" | "left" => self.step(-1, cx),
            "down" | "right" => self.step(1, cx),
            "enter" | "space" => self.pick_cursor(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// A value: what it is, whether the keys are on it, and what a click and the pointer do.
    fn value(
        &self,
        el: Stateful<Div>,
        choice: &Choice,
        (value, name): &(String, SharedString),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let at = (choice.id.clone(), value.clone());
        let to = at.clone();
        let on = choice.current.as_ref() == Some(value);
        el.role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(on)
            .when(choice.locked.is_none(), |el| {
                el.cursor_pointer()
                    // Not a hover: rows that scroll under a resting pointer keep the keys' place.
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.cursor.as_ref() != Some(&at) {
                            this.cursor = Some(at.clone());
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose(&to.0, to.1.clone(), window, cx)
                    }))
            })
            // Registers the id so tests can find and click it.
            .test_support()
    }

    fn points_at(&self, choice: &Choice, value: &str) -> bool {
        let at = self.cursor.as_ref();
        choice.locked.is_none() && at.is_some_and(|(id, v)| *id == choice.id && v == value)
    }

    /// One value a row, the current one checked. A long list scrolls, in what the panel has left.
    fn list(&self, choice: &Choice, cx: &Context<Self>) -> AnyElement {
        let query = self.query(cx);
        let rows: Vec<_> = (choice.shown(&query))
            .map(|value| {
                let (id, name) = value;
                let on = choice.current.as_ref() == Some(id);
                let check = Icon::new(Lucide::Check).with_size(px(15.));
                let row = h_flex()
                    .id(row_id(choice, id))
                    .flex_none()
                    .h(px(ROW))
                    .px(px(10.))
                    .gap(px(10.))
                    .rounded(px(campo::RADIUS))
                    .when(self.points_at(choice, id), |el| {
                        el.bg(aurora::hover_over(cx))
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(15.))
                            .children(on.then_some(check)),
                    )
                    .child(div().min_w_0().truncate().child(name.clone()))
                    // Longer than the row.
                    .when(name.chars().count() > 34, |el| el.tooltip(campo::tip(name)));
                self.value(row, choice, value, cx)
            })
            .collect();
        let none = rows.is_empty().then(|| {
            h_flex()
                .h(px(ROW))
                .px(px(10.))
                .text_color(aurora::nevoa(cx))
                .child("Nothing matches")
        });
        let list = v_flex().children(rows).children(none);
        match choice.values.len() > SHORT {
            true => list
                .id("choices-list")
                .min_h(px(ROW * 3.))
                .max_h(px(ROW * SHORT as f32))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                // Registers the id so tests can find it.
                .test_support()
                .into_any_element(),
            false => list.flex_none().into_any_element(),
        }
    }

    /// A few short values, side by side on a track; those that do not fit go under.
    fn track(&self, choice: &Choice, cx: &Context<Self>) -> AnyElement {
        let sides = choice.values.iter().map(|value| {
            let on = choice.current.as_ref() == Some(&value.0);
            let at = self.points_at(choice, &value.0);
            let ink = aurora::tinta(cx);
            let side = campo::side(div().id(row_id(choice, &value.0)), on, cx)
                .flex_grow(1.)
                .px(px(6.))
                .child(value.1.clone())
                .when(at && !on, |el| {
                    el.bg(aurora::hover_over(cx)).text_color(ink)
                })
                .when(at && on, |el| el.border_color(cx.theme().ring));
            self.value(side, choice, value, cx)
        });
        h_flex()
            .flex_none()
            .flex_wrap()
            .mx(px(8.))
            .mb(px(6.))
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(campo::RADIUS + 1.))
            .bg(aurora::vidro(cx))
            .when(choice.locked.is_some(), |el| el.opacity(0.5))
            .children(sides)
            .into_any_element()
    }
}

/// `model-opus`: a value's row or side.
fn row_id(choice: &Choice, value: &str) -> SharedString {
    format!("{}-{value}", choice.id).into()
}

impl Render for Choices {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choices = (self.read)(cx);
        let muted = aurora::nevoa(cx);
        let filter = long(&choices).then(|| {
            div().flex_none().pb(px(4.)).child(campo::search_field(
                Lucide::Search,
                &self.filter,
                window,
                cx,
            ))
        });
        let small = fonts::ui(cx, 12.);
        let sections = choices.iter().enumerate().map(|(ix, choice)| {
            let head = h_flex()
                .flex_none()
                .justify_between()
                .gap_2()
                .px(px(10.))
                .pt(px(8.))
                .pb(px(6.))
                .text_size(small)
                .text_color(muted)
                .child(choice.name.clone())
                .children(choice.locked);
            let values = match ix > 0 && choice.sides() {
                true => self.track(choice, cx),
                false => self.list(choice, cx),
            };
            let rule = div()
                .flex_none()
                .h(px(1.))
                .mx(px(10.))
                .my(px(6.))
                .bg(campo::line(cx));
            let note = choice.note.clone().map(|note| {
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(6.))
                    .text_size(small)
                    .text_color(muted)
                    .child(note)
            });
            v_flex()
                .id(SharedString::from(format!("{}-choice", choice.id)))
                // Only the first gives up height, and only when it scrolls.
                .when(ix == 0 && choice.values.len() > SHORT, |el| el.min_h_0())
                .when(ix > 0 || choice.values.len() <= SHORT, |el| el.flex_none())
                .role(Role::ListBox)
                .aria_label(choice.name.clone())
                .children((ix > 0).then_some(rule))
                .child(head)
                .child(values)
                .children(note)
                // Registers the id so tests can find it.
                .test_support()
        });
        let high = (window.viewport_size().height * 0.55).min(px(480.));
        aurora::float(cx)
            .id("choices")
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(1, cx)))
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                this.pick_cursor(window, cx);
                cx.stop_propagation();
            }))
            // A press on a row leaves the caret in the filter.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .w(px(300.))
            .max_h(high)
            .overflow_y_scroll()
            .p(px(6.))
            .rounded(px(13.))
            .font_family(cx.theme().font_family.clone())
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .children(filter)
            .children(sections)
            // Registers the id so tests can find it.
            .test_support()
    }
}

/// Whether the panel of `choices` has a filter: its first list is long.
fn long(choices: &[Choice]) -> bool {
    choices.first().is_some_and(|c| c.values.len() > SHORT)
}

/// The pill of `choices`, which opens `panel` over it; `None` with nothing to choose. A `narrow`
/// one names the first choice alone.
pub(super) fn pill(
    panel: &Entity<Choices>,
    choices: &[Choice],
    narrow: bool,
    cx: &App,
) -> Option<AnyElement> {
    let first = choices.first()?;
    let state = panel.read(cx);
    let named = choices.iter().skip(1).filter(|c| !c.quiet && !narrow);
    let words = match (state.kind, narrow) {
        (Kind::Mode, true) => Vec::new(),
        _ => std::iter::once(first)
            .chain(named)
            .map(|c| c.value().unwrap_or_else(|| c.name.clone()))
            .collect(),
    };
    let all: Vec<_> = (choices.iter())
        .map(|c| match c.value() {
            Some(value) => format!("{}: {value}", c.name),
            None => format!("{}: not chosen", c.name),
        })
        .collect();
    let (icon, anchor) = match state.kind {
        Kind::Mode => (Some(Lucide::Shield), Anchor::BottomLeft),
        Kind::Model => (None, Anchor::BottomRight),
    };
    let focus = match long(choices) {
        true => state.filter.focus_handle(cx),
        false => state.focus.clone(),
    };
    let (content, changed) = (panel.clone(), panel.clone());
    let icon_only = words.is_empty();
    let trigger = composer::pill(state.id, icon, words, all.join(", "), cx)
        .when(state.open, |el| {
            el.bg(aurora::vidro(cx)).text_color(aurora::tinta(cx))
        });
    let trigger_style = match icon_only {
        true => StyleRefinement::default().flex_none(),
        false => StyleRefinement::default().min_w_0(),
    };
    let popover = Popover::new(SharedString::from(format!("{}-panel", state.id)))
        .appearance(false)
        .anchor(anchor)
        .track_focus(&focus)
        .open(state.open)
        .on_open_change(move |open, window, cx| {
            changed.update(cx, |panel, cx| panel.set_open(*open, window, cx))
        })
        .trigger(trigger)
        .trigger_style(trigger_style)
        .content(move |_, _, _| content.clone());
    Some(popover.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::Choice;

    fn choice(values: &[&str]) -> Choice {
        Choice {
            id: "model".into(),
            name: "Model".into(),
            values: (values.iter())
                .map(|v| (v.to_lowercase(), v.to_string().into()))
                .collect(),
            current: None,
            locked: None,
            note: None,
            quiet: false,
        }
    }

    /// A long list filters by name or id, ignoring case; a short one has no filter.
    #[test]
    fn only_a_long_list_filters() {
        let shown = |c: &Choice, query: &str| c.shown(query).count();
        let long = choice(&["A1", "A2", "A3", "B1", "B2", "B3", "C1", "C2", "C3"]);
        assert_eq!(shown(&long, " b"), 3);
        assert_eq!(shown(&long, "zz"), 0);
        assert_eq!(shown(&choice(&["A1", "B1"]), "b"), 2);
    }

    #[test]
    fn few_short_values_stand_side_by_side() {
        assert!(choice(&["Low", "Medium", "High"]).sides());
        assert!(!choice(&["Low", "Medium with a long name"]).sides());
        assert!(!choice(&["1", "2", "3", "4", "5", "6", "7"]).sides());
    }
}
