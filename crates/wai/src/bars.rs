//! The footer: the MCP servers, the extensions and their items, how much of the account's limits
//! is used, and on the right an update that waits, Interface and Settings. An icon alone means
//! that all is well; what fails or asks for something says so in words. The rest is on a card,
//! over the item the pointer rests on or the keyboard is on.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::Bar;
use wai_ext::panel::{ItemState, LINE_CHARS, Node, Tone, clamp};
use wai_settings::claude::McpStatus;

use crate::appearance::fonts;
use crate::aurora;
use crate::campo::menu::Menu as _;
use crate::campo::{self, tone_color, tone_text};
use crate::claude_config::NO_CLAUDE;
use crate::ext_host::{BarItem, ExtStatus};
use crate::ext_panel::{hover_card, lucide};
use crate::hover::{Hover, Part, Waits};
use crate::menus::interface_menu;
use crate::pins::{KeyMenu, hide_entries, hide_menu};
use crate::settings_view::Section;
use crate::settings_view::claude::McpCheck;
use crate::update::UpdateStatus;
use crate::usage::ring;
use crate::workspace::{FOOTER, Leave, Workspace};

/// The running build: the version, then the commit it was built from (`build.rs`), when known.
pub(crate) fn version() -> String {
    match env!("WAI_BUILD") {
        "" => env!("CARGO_PKG_VERSION").to_string(),
        build => format!("{} ({build})", env!("CARGO_PKG_VERSION")),
    }
}

/// The bar's sides, between two items, and between the usage and what is on its left.
const SIDE: f32 = 12.;
const GAP: f32 = 2.;
const APART: f32 = 12.;
/// A narrower window takes the words of Interface and Settings.
const WIDE: f32 = 1080.;
/// An item's height, its least width, its sides (also between its mark and its words), its mark.
const ITEM: f32 = 26.;
const LEAST: f32 = 30.;
const PAD: f32 = 7.;
const MARK: f32 = 15.;
const TEXT: f32 = 12.5;
/// An extension's item with less than this drops its words.
const WORDS: f32 = 72.;
/// A card stands this far over its item, and from the window's edges.
const OVER: f32 = 9.;
const EDGE: f32 = 8.;
/// The rows of a card before "and 3 more".
const ROWS: usize = 8;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What an item says.
#[derive(Debug, Clone, PartialEq)]
struct Status {
    /// Its name aloud; its words may say less.
    name: String,
    /// Beside its mark, without hovering.
    words: String,
    tone: Tone,
    /// None: a tooltip with its name.
    card: Option<Card>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Card {
    title: String,
    text: String,
    rows: Vec<Row>,
    hint: &'static str,
}

/// A server's or an extension's line on a card, with why it failed under it.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    name: String,
    state: String,
    tone: Tone,
    why: String,
}

/// The MCP item, from the last `claude mcp list`; none until it ran, with no servers, or without
/// the CLI.
fn mcp_status(check: &McpCheck) -> Option<Status> {
    let status = |name: String, words: String, tone, text: String, rows| {
        Some(Status {
            name,
            words,
            tone,
            card: Some(Card {
                title: "MCP servers".into(),
                text,
                rows,
                hint: "Click to check again in Settings",
            }),
        })
    };
    let map = match check {
        McpCheck::NotRun => return None,
        McpCheck::Running => {
            let text = "Checking…".into();
            return status(
                "MCP, checking".into(),
                String::new(),
                Tone::Neutral,
                text,
                Vec::new(),
            );
        }
        McpCheck::Failed(e) if e == NO_CLAUDE => return None,
        McpCheck::Failed(e) => {
            let (name, words) = ("MCP, check failed".into(), "Check failed".into());
            return status(name, words, Tone::Warning, clamp(e, LINE_CHARS), Vec::new());
        }
        McpCheck::Done(map) if map.is_empty() => return None,
        McpCheck::Done(map) => map,
    };
    let count = |want: fn(&McpStatus) -> bool| map.values().filter(|s| want(s)).count();
    let connected = count(|s| matches!(s, McpStatus::Connected));
    let failed = count(|s| matches!(s, McpStatus::Failed(_)));
    let auth = count(|s| matches!(s, McpStatus::NeedsAuth));
    let pending = count(|s| matches!(s, McpStatus::Pending));
    let asks = [(auth, "sign-in"), (pending, "approval")];
    let wrong: Vec<String> = match failed {
        0 => (asks.into_iter())
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| format!("{n} {} {what}", if n == 1 { "needs" } else { "need" }))
            .collect(),
        n => vec![format!("{n} failed")],
    };
    let tone = match (failed, wrong.is_empty()) {
        (_, true) => Tone::Neutral,
        (0, _) => Tone::Warning,
        _ => Tone::Danger,
    };
    let mut todo = Vec::new();
    if auth > 0 {
        todo.push("Run /mcp in Claude to sign in.");
    }
    if pending > 0 {
        todo.push("Start Claude in this project to approve.");
    }
    // What needs something first.
    let mut rows: Vec<(u8, Row)> = (map.iter())
        .map(|(name, status)| {
            let (rank, state, tone, why) = match status {
                McpStatus::Failed(e) => (0, "Failed", Tone::Danger, e.as_str()),
                McpStatus::NeedsAuth => (1, "Needs sign-in", Tone::Warning, ""),
                McpStatus::Pending => (2, "Needs approval", Tone::Warning, ""),
                McpStatus::Other(said) => (3, "", Tone::Neutral, said.as_str()),
                McpStatus::Connected => (4, "Connected", Tone::Neutral, ""),
                McpStatus::Disabled => (5, "Off for this project", Tone::Neutral, ""),
            };
            (rank, row(name, state, tone, why))
        })
        .collect();
    rows.sort_by_key(|(rank, _)| *rank);
    let name = [vec![format!("MCP {connected}")], wrong.clone()].concat();
    status(
        name.join(", "),
        wrong.into_iter().next().unwrap_or_default(),
        tone,
        todo.join("\n"),
        rows.into_iter().map(|(_, row)| row).collect(),
    )
}

fn row(name: &str, state: &str, tone: Tone, why: &str) -> Row {
    Row {
        name: clamp(name, 48),
        state: state.into(),
        tone,
        why: clamp(why.lines().next().unwrap_or_default(), 160),
    }
}

/// The Extensions item, from every enabled one's name and state: it says who stopped.
fn extensions_status(states: &[(&str, Option<&ExtStatus>)]) -> Status {
    let mut rows: Vec<Row> = (states.iter())
        .map(|(name, status)| {
            let (state, tone, why) = match status {
                None => ("Enabled", Tone::Neutral, ""),
                Some(ExtStatus::Starting) => ("Starting", Tone::Neutral, ""),
                Some(ExtStatus::Ready) => ("Running", Tone::Neutral, ""),
                Some(ExtStatus::Failed(e)) => ("Failed", Tone::Danger, e.as_str()),
                Some(ExtStatus::Crashed(e)) => ("Crashed", Tone::Danger, e.as_str()),
            };
            row(name, state, tone, why)
        })
        .collect();
    rows.sort_by_key(|row| row.tone != Tone::Danger);
    let stopped = rows.iter().filter(|r| r.tone == Tone::Danger).count();
    let words = match stopped {
        0 => String::new(),
        1 => format!("{} failed", clamp(&rows[0].name, 24)),
        n => format!("{n} failed"),
    };
    Status {
        name: match stopped {
            0 => "Extensions".into(),
            _ => format!("Extensions, {words}"),
        },
        words,
        tone: match stopped {
            0 => Tone::Neutral,
            _ => Tone::Danger,
        },
        card: Some(Card {
            title: "Extensions".into(),
            text: match rows.is_empty() {
                true => "None is on.".into(),
                false => String::new(),
            },
            rows,
            hint: "Click to open Extensions",
        }),
    }
}

/// `tag` without its `v`, clamped.
fn shown_version(tag: &str) -> String {
    clamp(tag.strip_prefix('v').unwrap_or(tag), 32)
}

/// The update item: one that waits, or whose install failed. A check that failed is a line in
/// Settings, never news here.
fn update_status(update: &UpdateStatus) -> Option<Status> {
    let (words, tone, title, text, hint) = match update {
        UpdateStatus::Ready(staged) => (
            format!("Restart to update to {}", shown_version(&staged.tag)),
            Tone::Info,
            staged.text(),
            String::new(),
            "Click to restart and install it",
        ),
        UpdateStatus::Available { release, why } => (
            format!("Update to {}", shown_version(&release.tag)),
            Tone::Info,
            release.text(),
            why.clone().unwrap_or_default(),
            "Click to open the release page",
        ),
        UpdateStatus::NotInstalled(e) => (
            "Update failed".into(),
            Tone::Danger,
            "The update was not installed".into(),
            clamp(e, LINE_CHARS),
            "Click to open Settings",
        ),
        UpdateStatus::Idle
        | UpdateStatus::Checking
        | UpdateStatus::UpToDate
        | UpdateStatus::Failed(_) => return None,
    };
    Some(Status {
        name: words.clone(),
        words,
        tone,
        card: Some(Card {
            title,
            text,
            rows: Vec::new(),
            hint,
        }),
    })
}

#[derive(Debug, PartialEq)]
enum UpdateClick {
    Restart,
    Open(String),
    Settings,
}

fn update_click(update: &UpdateStatus) -> UpdateClick {
    match update {
        UpdateStatus::Ready(_) => UpdateClick::Restart,
        UpdateStatus::Available { release, .. } => UpdateClick::Open(release.page.clone()),
        _ => UpdateClick::Settings,
    }
}

fn wrong(tone: Tone) -> bool {
    matches!(tone, Tone::Warning | Tone::Danger)
}

/// An extension's item has the icon it asked for, when wai knows it. One that warns or fails
/// always has one, and words: its colour alone would say so.
fn item_icon(state: &ItemState) -> Option<Lucide> {
    (state.icon.as_deref().and_then(lucide)).or(wrong(state.tone).then_some(Lucide::TriangleAlert))
}

/// What an extension's item says. Its card names the extension, then says its tooltip, or its
/// title when that is another name.
fn item_status(item: &BarItem) -> Status {
    let state = item.state.clone().unwrap_or_default();
    let words = state.text.as_deref().unwrap_or_default();
    let name = if words.is_empty() { &item.title } else { words };
    let title = Some(item.title.as_str()).filter(|title| *title != item.ext_name.as_ref());
    Status {
        name: name.into(),
        words: if wrong(state.tone) { name } else { words }.into(),
        tone: state.tone,
        card: Some(Card {
            title: item.ext_name.to_string(),
            text: (state.tooltip.as_deref().or(title))
                .unwrap_or_default()
                .into(),
            ..Default::default()
        }),
    }
}

/// Whether `item` is drawn: it has a state with text or an icon wai knows, and is not hidden.
fn drawn(item: &BarItem, hidden: &BTreeSet<String>) -> bool {
    let Some(state) = &item.state else {
        return false;
    };
    let text = state.text.as_deref().is_some_and(|t| !t.is_empty());
    let icon = state.icon.as_deref().and_then(lucide).is_some();
    (text || icon) && !hidden.contains(&item.key)
}

/// The widest `widths` may each be for all of them to fit `room`; no limit when they do.
fn cap(widths: impl Iterator<Item = f32>, room: f32) -> f32 {
    let mut widths: Vec<f32> = widths.collect();
    widths.sort_by(f32::total_cmp);
    let (mut left, mut n) = (room, widths.len() as f32);
    for width in widths {
        if width * n > left {
            return left / n;
        }
        left -= width;
        n -= 1.;
    }
    f32::INFINITY
}

/// The widths of the extensions' items in `room`, from each one's full and least width. They
/// shrink together, the widest first; then they drop their words; then the last ones have no
/// width: they go into a menu, whose button is `more` wide.
fn fit(items: &[(f32, f32)], more: f32, room: f32) -> Vec<f32> {
    let some = |n: usize| {
        let more = if n < items.len() { more + GAP } else { 0. };
        let (items, room) = (&items[..n], room - more - n as f32 * GAP);
        let cap = cap(items.iter().map(|(full, _)| *full), room);
        let widths = items.iter().map(|(full, least)| match cap >= WORDS {
            true => full.min(cap),
            false => *least,
        });
        let widths: Vec<f32> = widths.collect();
        (widths.iter().sum::<f32>() <= room + 0.01).then_some(widths)
    };
    (1..=items.len()).rev().find_map(some).unwrap_or_default()
}

/// How wide `text` is in the footer.
fn text_width(text: &str, weight: FontWeight, window: &Window, cx: &App) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            ..font(cx.theme().font_family.clone())
        },
        color: aurora::tinta(cx),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = text.to_string().into();
    let line = (window.text_system()).shape_line(text, fonts::ui(cx, TEXT), &[run], None);
    f32::from(line.width()).ceil()
}

/// An update's words are the only bold ones.
fn weight(tone: Tone) -> FontWeight {
    match tone {
        Tone::Info => FontWeight::SEMIBOLD,
        _ => FontWeight::NORMAL,
    }
}

/// What the pointer and the keyboard opened over the items, by their keys.
struct Opened {
    hover: Entity<Hover<SharedString>>,
    /// The item whose card a click or Esc closed, while it keeps the focus.
    closed: Entity<Option<SharedString>>,
    menu: Entity<KeyMenu>,
}

impl Opened {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        let waits = Waits {
            open: 200,
            next: 70,
            close: 200,
        };
        Self {
            hover: window.use_keyed_state("bottombar-hover", cx, |_, _| Hover::new(waits)),
            closed: window.use_keyed_state("bottombar-closed", cx, |_, _| None),
            menu: window.use_keyed_state("bottombar-menu", cx, |_, _| KeyMenu::default()),
        }
    }

    /// An item that left took its card and its menu with it: they do not come back with it.
    fn keep(&self, drawn: impl Fn(&SharedString) -> bool, cx: &mut App) {
        if (self.hover.read(cx).shown()).is_some_and(|key| !drawn(key)) {
            self.hover.update(cx, |hover, cx| hover.close(cx));
        }
        if (self.menu.read(cx).over()).is_some_and(|key| !drawn(key)) {
            self.menu.update(cx, |menu, cx| menu.close(cx));
        }
    }

    /// Whether `key`'s card is open. The keyboard opens it with the focus, the pointer with a
    /// rest; the last one used wins.
    fn shows(&self, key: &SharedString, focused: bool, window: &Window, cx: &mut App) -> bool {
        let closed = self.closed.read(cx).as_ref() == Some(key);
        if closed && !focused {
            self.closed.update(cx, |closed, _| *closed = None);
        }
        match window.last_input_was_keyboard() {
            true => focused && !closed,
            // No card opens beside a menu.
            false => self.hover.read(cx).shown() == Some(key) && !in_menu(window),
        }
    }

    /// Closes `key`'s card until the pointer or the focus comes back.
    fn close(&self, key: &SharedString, cx: &mut App) {
        self.hover.update(cx, |hover, cx| hover.close(cx));
        self.closed.update(cx, |closed, cx| {
            *closed = Some(key.clone());
            cx.notify();
        });
    }
}

/// Whether the focus is in an open menu. gpui answers only once a frame was drawn.
pub(crate) fn in_menu(window: &Window) -> bool {
    (window.context_stack().iter()).any(|at| at.contains("PopupMenu"))
}

enum Mark {
    Icon(Lucide),
    /// How full, in percent.
    Ring(u32),
}

struct Item {
    /// What hides it, and what its card, its menu and its focus go by.
    key: SharedString,
    id: ElementId,
    mark: Option<Mark>,
    status: Status,
    /// The extension it is from, and the card that one drew for it.
    ext: SharedString,
    tree: Option<Arc<Node>>,
    /// What it opens is on screen.
    on: bool,
    click: Option<Click>,
    /// The menu a click opens over it, in place of `click`.
    opens: Option<OpensMenu>,
}

impl Item {
    fn new(
        key: impl Into<SharedString>,
        id: impl Into<ElementId>,
        mark: Option<Mark>,
        status: Status,
    ) -> Self {
        Self {
            key: key.into(),
            id: id.into(),
            mark,
            status,
            ext: SharedString::default(),
            tree: None,
            on: false,
            click: None,
            opens: None,
        }
    }

    fn click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }

    /// Its width with all its words.
    fn width(&self, window: &Window, cx: &App) -> f32 {
        let words = match self.status.words.as_str() {
            "" => 0.,
            words => text_width(words, weight(self.status.tone), window, cx),
        };
        let mark = if self.mark.is_some() { MARK } else { 0. };
        let gap = if words > 0. && mark > 0. { PAD } else { 0. };
        (2. * PAD + mark + gap + words).max(LEAST)
    }

    /// Its width in a crowded footer, from its `full` one: its icon's. Without an icon, or with
    /// something wrong, it keeps some words.
    fn least(&self, full: f32) -> f32 {
        match self.mark.is_some() && !wrong(self.status.tone) {
            true => LEAST,
            false => full.min(WORDS),
        }
    }

    /// What its card says first when the item is too narrow for its words.
    fn cut(&self, width: Option<f32>, window: &Window, cx: &App) -> Option<String> {
        let words = &self.status.words;
        let cut = !words.is_empty() && width.is_some_and(|w| w < self.width(window, cx));
        cut.then(|| words.clone())
    }

    /// Its button, and over it what the pointer or the keyboard opened. An extension's item has
    /// the `width` that `fit` found; wai's own shrink only when nothing else is left to.
    fn draw(
        mut self,
        width: Option<f32>,
        opened: &Rc<Opened>,
        menu: &HideMenu,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let key = &self.key.clone();
        let focus = (ElementId::from(key.clone()), "focus");
        let focus = window.use_keyed_state(focus, cx, |_, cx| cx.focus_handle().tab_stop(true));
        let focus = focus.read(cx).clone();
        if let Some(build) = self.opens.clone() {
            self.on = opened.menu.read(cx).over() == Some(key);
            let (opened, over, focus) = (opened.clone(), key.clone(), focus.clone());
            self.click = Some(Rc::new(move |event, window, cx| {
                opened.menu.update(cx, |menu, cx| {
                    if menu.opens(event) {
                        let build = build.clone();
                        menu.open(
                            over.clone(),
                            focus.clone(),
                            move |menu, window, cx| build(menu, window, cx),
                            window,
                            cx,
                        )
                    }
                })
            }));
        }
        let status = &self.status;
        let shows = opened.shows(key, focus.is_focused(window), window, cx);
        let room = window.viewport_size().height - px(FOOTER + OVER + EDGE);
        let card = (status.card.as_ref()).filter(|_| shows).map(|card| {
            let cut = self.cut(width, window, cx).map(|words| {
                div()
                    .debug_selector(|| "bottombar-cut".into())
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(tone_text(status.tone, cx))
                    .child(words)
            });
            let card = match &self.tree {
                Some(tree) => (aurora::float(cx).children(cut.map(|cut| cut.mb(px(8.)))))
                    .child(hover_card(tree, &self.ext, cx)),
                None => words_card(card, cut, cx).debug_selector(|| "bottombar-card".into()),
            };
            above(
                card.id("card")
                    .occlude()
                    .max_h(room)
                    .overflow_y_scroll()
                    .px(px(16.))
                    .py(px(14.))
                    .on_hover(rests(opened, key, Part::Card)),
            )
        });
        let words = match width.is_some_and(|w| w <= LEAST) && self.mark.is_some() {
            true => "",
            false => status.words.as_str(),
        };
        let fixed = words.is_empty() || matches!(self.mark, Some(Mark::Ring(_)));
        let button = self.button(words, card.is_some(), &focus, opened, cx);
        let (keys, build) = (opened.clone(), menu.clone());
        let on_key = key.clone();
        let has_card = card.is_some();
        let right = opened.clone();
        let (press, pressed) = (opened.clone(), key.clone());
        div()
            .id(key.clone())
            .relative()
            .flex()
            .min_w(px(LEAST))
            .when(fixed || width.is_some(), |el| el.flex_none())
            .when_some(width, |el, width| el.w(px(width)))
            .on_hover(rests(opened, key, Part::Anchor))
            .capture_any_mouse_down(move |_, _, cx| {
                press.menu.update(cx, |menu, _| menu.press(&pressed))
            })
            // The menu that follows stands where the card is.
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                right.hover.update(cx, |hover, cx| hover.close(cx))
            })
            .on_key_down(move |event, window, cx| {
                let keystroke = &event.keystroke;
                match keystroke.key.as_str() {
                    "escape" if has_card => keys.close(&on_key, cx),
                    "f10" if keystroke.modifiers.shift => {
                        let (build, over, focus) = (build.clone(), on_key.clone(), focus.clone());
                        keys.menu.update(cx, |menu, cx| {
                            menu.open(over, focus, |menu, _, _| build(menu), window, cx)
                        });
                    }
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(button)
            .children(card)
            .children((opened.menu.read(cx)).menu_over(key).map(above))
    }

    fn button(
        &self,
        words: &str,
        open: bool,
        focus: &FocusHandle,
        opened: &Rc<Opened>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let status = &self.status;
        let (ring_color, ink) = (cx.theme().ring, aurora::tinta(cx));
        let text = match status.tone {
            Tone::Neutral if self.on => ink,
            tone => tone_text(tone, cx),
        };
        let lit = match status.tone {
            Tone::Neutral => ink,
            _ => text,
        };
        // A tooltip over an open menu would hide its last row.
        let menu_open = opened.menu.read(cx).over().is_some();
        let selected = aurora::selected(cx);
        let hover = match self.on {
            true => selected,
            false => aurora::hover_over(cx),
        };
        let pressed = pressed(cx);
        // A card stays while an extension answers a click by changing it; wai's own closes, its
        // click opened what it is about.
        let stays = self.tree.is_some();
        h_flex()
            .id(self.id.clone())
            .flex_auto()
            .min_w_0()
            .h(px(ITEM))
            .px(px(PAD - 1.))
            .justify_center()
            .rounded(px(PAD))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .text_color(text)
            .when(self.on, |el| el.bg(selected))
            .when(open, |el| el.bg(hover).text_color(lit))
            .hover(move |el| el.bg(hover).text_color(lit))
            .aria_label(status.name.clone())
            .focus_visible(move |el| el.border_color(ring_color))
            .map(|el| match (&self.click, &self.mark) {
                (Some(click), _) => {
                    let (click, opened, key) = (click.clone(), opened.clone(), self.key.clone());
                    el.role(Role::Button)
                        .aria_selected(self.on)
                        .cursor_pointer()
                        .active(move |el| el.bg(pressed))
                        .on_click(move |event, window, cx| {
                            if !stays {
                                opened.close(&key, cx);
                            }
                            click(event, window, cx);
                        })
                }
                // The pointer has nothing to do here: a press leaves the focus where it was.
                (None, mark) => match mark {
                    Some(Mark::Ring(percent)) => {
                        el.role(Role::Meter).aria_numeric_value(f64::from(*percent))
                    }
                    _ => el.role(Role::Status),
                }
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default()),
            })
            .when(status.card.is_none() && !menu_open, |el| {
                el.tooltip(campo::tip(&status.name))
            })
            .child(self.face(words, cx))
            .test_support()
            .track_focus(focus)
    }

    /// Its mark and `words`.
    fn face(&self, words: &str, cx: &App) -> Div {
        let tone = self.status.tone;
        let mark = self.mark.as_ref().map(|mark| match mark {
            Mark::Ring(percent) => ring(*percent, cx).into_any_element(),
            Mark::Icon(name) => (Icon::new(*name).size(px(MARK)).flex_none())
                .when(tone != Tone::Neutral, |icon| {
                    icon.text_color(tone_color(tone, cx))
                })
                .into_any_element(),
        });
        let words = (!words.is_empty()).then(|| words.to_string());
        h_flex()
            .min_w_0()
            .gap(px(PAD))
            .text_size(fonts::ui(cx, TEXT))
            .font_weight(weight(tone))
            .children(mark)
            .children(words.map(|words| div().min_w_0().truncate().child(words)))
    }
}

/// An item's fill while the button is down: past the hover's and the selected one's.
fn pressed(cx: &App) -> Hsla {
    aurora::tinta(cx).opacity(0.14)
}

type OpensMenu = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// How the bar's menu fills itself: the right-click's and Shift+F10's share it.
type HideMenu = Rc<dyn Fn(PopupMenu) -> PopupMenu>;

/// Tells `opened` that the pointer came to `part` of `key`'s item, or left it.
fn rests(
    opened: &Rc<Opened>,
    key: &SharedString,
    part: Part,
) -> impl Fn(&bool, &mut Window, &mut App) + 'static + use<> {
    let (opened, key) = (opened.clone(), key.clone());
    move |over, _, cx| {
        let hover = &opened.hover;
        hover.update(cx, |hover, cx| hover.hovered(key.clone(), part, *over, cx))
    }
}

/// `what` over an item, in line with its left side and inside the window.
fn above(what: impl IntoElement) -> Div {
    let over = anchored()
        .anchor(Anchor::BottomLeft)
        .offset(point(px(0.), px(-OVER)))
        .snap_to_window_with_margin(px(EDGE))
        .child(what);
    div()
        .absolute()
        .top_0()
        .left_0()
        .child(deferred(over).with_priority(gpui_kit::base::POPUP_PRIORITY))
}

/// A card in wai's words, under its title those `cut` from its item.
fn words_card(card: &Card, cut: Option<Div>, cx: &App) -> Div {
    let quiet = |size: f32| {
        div()
            .text_size(fonts::ui(cx, size))
            .text_color(aurora::nevoa(cx))
    };
    let rows = card.rows.iter().take(ROWS).map(|row| {
        let state = quiet(TEXT)
            .flex_none()
            .text_color(tone_text(row.tone, cx))
            .child(row.state.clone());
        let name = div().min_w_0().truncate().child(row.name.clone());
        v_flex()
            .child(
                h_flex()
                    .min_h(px(26.))
                    .gap(px(12.))
                    .justify_between()
                    .child(name)
                    .child(state),
            )
            .children((!row.why.is_empty()).then(|| quiet(12.).pb(px(4.)).child(row.why.clone())))
    });
    let left = card.rows.len().saturating_sub(ROWS);
    aurora::float(cx)
        .w(px(264.))
        .flex()
        .flex_col()
        .text_size(fonts::ui(cx, 13.))
        .text_color(aurora::tinta_2(cx))
        .child(
            div()
                .text_size(fonts::ui(cx, 14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx))
                .child(card.title.clone()),
        )
        .children(cut.map(|cut| cut.mt(px(3.))))
        .children((!card.text.is_empty()).then(|| div().mt(px(3.)).child(card.text.clone())))
        .children((!card.rows.is_empty()).then(|| v_flex().mt(px(3.)).children(rows)))
        .children((left > 0).then(|| quiet(TEXT).child(format!("and {left} more"))))
        .children((!card.hint.is_empty()).then(|| quiet(TEXT).mt(px(9.)).child(card.hint)))
}

/// The extensions' items without room, as one: how many, and what the first that fails, or
/// warns, says.
fn more(items: &[Item]) -> Item {
    let worst = [Tone::Danger, Tone::Warning]
        .into_iter()
        .find_map(|tone| items.iter().find(|item| item.status.tone == tone));
    let count = match items.len() {
        1 => "1 more item".to_string(),
        n => format!("{n} more items"),
    };
    let status = Status {
        name: match worst {
            Some(item) => format!("{count}, {}", item.status.name),
            None => count,
        },
        words: format!("+{}", items.len()),
        tone: worst.map_or(Tone::Neutral, |item| item.status.tone),
        card: None,
    };
    let mark = worst.map(|_| Mark::Icon(Lucide::TriangleAlert));
    Item::new("wai.more", "bottombar-more", mark, status)
}

/// An item in `more`'s menu, which opens no cards: its name, then what its card says.
fn entry_words(status: &Status) -> String {
    let said = status.card.as_ref().map_or("", |card| card.text.as_str());
    match said.is_empty() || said == status.name {
        true => status.name.clone(),
        false => clamp(&format!("{}: {said}", status.name), 80),
    }
}

/// `more`'s button: its menu has each item's words and click, under its extension.
fn more_button(items: Vec<Item>, cx: &App) -> impl IntoElement + use<> {
    let more = more(&items);
    let status = &more.status;
    let face = more.face(&status.words, cx);
    Button::new(more.id.clone())
        .ghost()
        .flex_none()
        .h(px(ITEM))
        .min_w(px(LEAST))
        .px(px(PAD))
        .rounded(px(PAD))
        .accessibility_label(status.name.clone())
        .tooltip(status.name.clone())
        .child(face.text_color(tone_text(status.tone, cx)))
        .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, window, cx| {
            let mut ext = None;
            items.iter().fold(menu.tall(window), |mut menu, item| {
                if ext.replace(&item.ext) != Some(&item.ext) {
                    menu = menu.heading(item.ext.clone());
                }
                let mut entry = PopupMenuItem::new(entry_words(&item.status));
                if let Some(Mark::Icon(name)) = item.mark {
                    let color = tone_color(item.status.tone, cx);
                    entry = entry.icon(Icon::new(name).text_color(color));
                }
                if let Some(click) = item.click.clone() {
                    entry = entry.on_click(move |event, window, cx| click(event, window, cx));
                }
                menu.row(entry)
            })
        })
}

impl Workspace {
    /// The extensions' items, hidden ones included: those declared for the top bar first, each
    /// bar's in the rail's order (extensions without a panel after, as enabled).
    pub(crate) fn bar_items(&self, cx: &App) -> Vec<BarItem> {
        let keys = self.rail_keys(cx);
        let mut items = self.ext_host.read(cx).items();
        items.sort_by_cached_key(|item| {
            let prefix = format!("{}/", item.ext.as_str());
            let rank = keys.iter().position(|key| key.starts_with(&prefix));
            (item.bar != Bar::Top, rank.unwrap_or(usize::MAX))
        });
        items
    }

    /// Opens Settings at `section` with the focus in it, so Esc closes it, also one that was
    /// open: the click left the focus on the item.
    pub(crate) fn open_page(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(section, None, window, cx);
        if let Some(view) = self.settings_view() {
            view.read(cx).focus.clone().focus(window, cx);
        }
    }

    /// MCP and Extensions, on the left.
    fn state_items(&self, cx: &Context<Self>) -> Vec<Item> {
        let mcp = (self.shown("wai.mcp"))
            .then(|| mcp_status(&self.mcp))
            .flatten()
            .map(|status| {
                let mark = Some(Mark::Icon(Lucide::Server));
                Item::new("wai.mcp", "bottombar-mcp", mark, status).click(cx.listener(
                    |this, _, window, cx| {
                        this.open_page(Section::Mcp, window, cx);
                        this.check_mcp(cx);
                    },
                ))
            });
        let mark = Some(Mark::Icon(Lucide::Puzzle));
        let status = extensions_status(&self.ext_host.read(cx).states());
        let mut extensions = Item::new("wai.extensions", "sidebar-extensions", mark, status).click(
            cx.listener(|this, _, window, cx| {
                this.show_extensions(window, cx);
            }),
        );
        // Settings stands over the page.
        extensions.on = self.extensions_open && self.settings_view().is_none();
        mcp.into_iter().chain([extensions]).collect()
    }

    /// The items of `listed` that show, in their order.
    fn extension_items(&self, listed: &[BarItem], cx: &Context<Self>) -> Vec<Item> {
        (listed.iter())
            .filter(|item| drawn(item, &self.hidden_items))
            .enumerate()
            .map(|(ix, item)| {
                let state = item.state.as_ref();
                let icon = state.and_then(item_icon);
                let (ext, id) = (item.ext.clone(), item.id.clone());
                Item {
                    ext: item.ext_name.clone(),
                    tree: state.and_then(|s| s.card.clone()),
                    ..Item::new(
                        item.key.clone(),
                        ("bottombar-item", ix),
                        icon.map(Mark::Icon),
                        item_status(item),
                    )
                }
                .click(cx.listener(move |this, _, _, cx| {
                    this.ext_host.read(cx).item_action(&ext, &id);
                }))
            })
            .collect()
    }

    /// The limits of the account, each with its ring when the agent gave a number.
    fn usage_items(&self, wide: bool) -> Vec<Item> {
        let items = (self.shown("wai.usage")).then(|| self.usage.items(wide));
        (items.into_iter().flatten())
            .map(|item| {
                let mark = match item.percent {
                    Some(percent) => Mark::Ring(percent),
                    None => Mark::Icon(Lucide::Gauge),
                };
                let status = Status {
                    name: format!("{}, {}", item.title, item.line),
                    words: item.words,
                    tone: item.tone,
                    card: Some(Card {
                        title: item.title.into(),
                        text: item.line,
                        ..Default::default()
                    }),
                };
                Item::new(item.id, item.id, Some(mark), status)
            })
            .collect()
    }

    /// An update that waits, Interface and Settings, on the right.
    fn window_items(&self, wide: bool, cx: &Context<Self>) -> Vec<Item> {
        let update = (self.shown("wai.version"))
            .then(|| update_status(&self.update))
            .flatten()
            .map(|status| {
                let mark = match status.tone {
                    Tone::Danger => Lucide::CircleX,
                    _ => Lucide::Download,
                };
                Item::new(
                    "wai.version",
                    "bottombar-version",
                    Some(Mark::Icon(mark)),
                    status,
                )
                .click(cx.listener(|this, _, window, cx| {
                    match update_click(&this.update) {
                        UpdateClick::Restart => this.leave(Leave::Update, window, cx),
                        UpdateClick::Open(url) => cx.open_url(&url),
                        UpdateClick::Settings => this.open_page(Section::Updates, window, cx),
                    }
                }))
            });
        let interface = self.shown("wai.interface").then(|| {
            let status = Status {
                name: "Interface".into(),
                words: if wide {
                    "Interface".into()
                } else {
                    String::new()
                },
                tone: Tone::Neutral,
                card: None,
            };
            let mark = Some(Mark::Icon(Lucide::LayoutTemplate));
            let mut item = Item::new("wai.interface", "bottombar-interface", mark, status);
            let workspace = cx.entity();
            item.opens = Some(Rc::new(move |menu, window, cx| {
                interface_menu(menu, &workspace, window, cx)
            }));
            item
        });
        let status = Status {
            name: campo::keys("Settings (⌘,)", "Settings (Ctrl+,)").into(),
            words: if wide {
                "Settings".into()
            } else {
                String::new()
            },
            tone: Tone::Neutral,
            card: None,
        };
        let mark = Some(Mark::Icon(Lucide::Settings));
        let mut settings = Item::new("wai.settings", "topbar-settings", mark, status)
            .click(cx.listener(|this, _, window, cx| this.open_page(Section::Ai, window, cx)));
        settings.on = self.settings_view().is_some();
        (update.into_iter().chain(interface))
            .chain([settings])
            .collect()
    }

    /// The footer, on the frame and as wide as the window.
    pub(crate) fn render_bottom_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let width = f32::from(window.viewport_size().width);
        let listed = self.bar_items(cx);
        let left = self.state_items(cx);
        let mut items = self.extension_items(&listed, cx);
        let usage = self.usage_items(width >= WIDE);
        let right = self.window_items(width >= WIDE, cx);

        let own = left.iter().chain(&usage).chain(&right);
        let own: f32 = own.map(|item| item.width(window, cx) + GAP).sum();
        let apart = if usage.is_empty() { 0. } else { APART - GAP };
        let sizes: Vec<(f32, f32)> = (items.iter())
            .map(|item| {
                let full = item.width(window, cx);
                (full, item.least(full))
            })
            .collect();
        let more = more(&items).width(window, cx);
        let widths = fit(&sizes, more, width - 2. * SIDE - own - apart);
        let rest = items.split_off(widths.len());

        let opened = Rc::new(Opened::new(window, cx));
        let shown = left.iter().chain(&items).chain(&usage).chain(&right);
        let shown: BTreeSet<SharedString> = shown.map(|item| item.key.clone()).collect();
        opened.keep(|key| shown.contains(key), cx);

        let entries = hide_entries(
            &[
                ("wai.mcp", "MCP servers"),
                ("wai.usage", "Usage limits"),
                ("wai.version", "Updates"),
                ("wai.interface", "Interface"),
            ],
            &listed,
        );
        let (hidden, workspace) = (self.hidden_items.clone(), cx.entity().downgrade());
        let menu: HideMenu =
            Rc::new(move |menu| hide_menu(menu, &entries, &hidden, workspace.clone()));
        let mut draw = |item: Item, width| item.draw(width, &opened, &menu, window, cx);
        let left: Vec<_> = left.into_iter().map(|item| draw(item, None)).collect();
        let items: Vec<_> = (items.into_iter().zip(widths))
            .map(|(item, width)| draw(item, Some(width)))
            .collect();
        let usage: Vec<_> = (usage.into_iter().enumerate())
            .map(|(ix, item)| draw(item, None).when(ix == 0, |el| el.ml(px(APART - GAP))))
            .collect();
        let right: Vec<_> = right.into_iter().map(|item| draw(item, None)).collect();
        h_flex()
            .id("bottombar")
            .debug_selector(|| "bottombar".into())
            .flex_none()
            .w_full()
            .h(px(FOOTER))
            .px(px(SIDE))
            .gap(px(GAP))
            .children(left)
            .children(items)
            .children((!rest.is_empty()).then(|| more_button(rest, cx)))
            .children(usage)
            .child(div().flex_1())
            .children(right)
            .test_support()
            .context_menu(move |bar, _, _| menu(bar))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::time::Duration;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        Bounds, Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, point,
        px, size,
    };
    use wai_ext::Bar;
    use wai_ext::panel::{ItemState, Tone};
    use wai_settings::claude::McpStatus::{self, Connected, Disabled, Failed, NeedsAuth, Pending};

    use super::{
        Item, LEAST, Mark, UpdateClick, WORDS, drawn, entry_words, extensions_status, fit,
        item_icon, item_status, mcp_status, pressed, update_click, update_status, version,
    };
    use crate::aurora;
    use crate::claude_config::NO_CLAUDE;
    use crate::ext_host::{BarItem, ExtStatus};
    use crate::settings_view::Section;
    use crate::settings_view::claude::McpCheck;
    use crate::sidebar::tests::label;
    use crate::update::{Release, Staged, UpdateStatus};
    use crate::usage::{Level, Limit, RateLimit};
    use crate::workspace::Workspace;
    use crate::workspace::tests::{click, fake_settings, open};

    fn staged() -> Staged {
        Staged {
            tag: "v0.10.0".into(),
            file: "wai.zip".into(),
            sha256: "00".into(),
        }
    }

    fn available(why: Option<&str>) -> UpdateStatus {
        UpdateStatus::Available {
            release: Release {
                assets: Vec::new(),
                tag: "v0.10.0".into(),
                page: "https://github.com/o/r/releases/tag/v0.10.0".into(),
            },
            why: why.map(Into::into),
        }
    }

    /// The version, then the commit this test binary was built from (build.rs); only the
    /// version outside a git checkout.
    #[test]
    fn version_names_the_build() {
        let head = std::process::Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned());
        let expected = match head {
            Some(head) => format!("{} ({head})", env!("CARGO_PKG_VERSION")),
            None => env!("CARGO_PKG_VERSION").to_string(),
        };
        assert_eq!(version(), expected);
    }

    /// What waits or was not installed is said; a check that failed is not.
    #[test]
    fn update_status_by_state() {
        let said = |update: &UpdateStatus| {
            update_status(update).map(|s| {
                let card = s.card.unwrap();
                (s.words, s.tone, card.title, card.text)
            })
        };
        let is = |words: &str, tone, title: &str, text: &str| {
            Some((words.into(), tone, title.into(), text.into()))
        };
        assert_eq!(
            said(&UpdateStatus::Ready(staged())),
            is(
                "Restart to update to 0.10.0",
                Tone::Info,
                "wai 0.10.0 is ready",
                ""
            )
        );
        assert_eq!(
            said(&available(Some("It is read-only"))),
            is(
                "Update to 0.10.0",
                Tone::Info,
                "wai 0.10.0 is available",
                "It is read-only"
            )
        );
        assert_eq!(
            said(&UpdateStatus::NotInstalled("disk full".into())),
            is(
                "Update failed",
                Tone::Danger,
                "The update was not installed",
                "disk full"
            )
        );
        for quiet in [
            UpdateStatus::Idle,
            UpdateStatus::Checking,
            UpdateStatus::UpToDate,
            UpdateStatus::Failed("no network".into()),
        ] {
            assert_eq!(said(&quiet), None);
        }
    }

    #[test]
    fn update_click_targets() {
        assert_eq!(
            update_click(&UpdateStatus::Ready(staged())),
            UpdateClick::Restart
        );
        assert_eq!(
            update_click(&available(None)),
            UpdateClick::Open("https://github.com/o/r/releases/tag/v0.10.0".into())
        );
        for status in [
            UpdateStatus::NotInstalled("no".into()),
            UpdateStatus::UpToDate,
        ] {
            assert_eq!(update_click(&status), UpdateClick::Settings);
        }
    }

    /// Who stopped is named, several are counted; the card has every extension, those first.
    #[test]
    fn extensions_status_by_state() {
        let crashed = ExtStatus::Crashed("exit code 1\nstack".into());
        let failed = ExtStatus::Failed("no such file".into());
        let said = |states: &[(&str, Option<&ExtStatus>)]| {
            let status = extensions_status(states);
            let rows = status.card.unwrap().rows.into_iter();
            let rows: Vec<_> = rows.map(|r| (r.name, r.state, r.why)).collect();
            (status.name, status.words, status.tone, rows)
        };
        let row = |name: &str, state: &str, why: &str| (name.into(), state.into(), why.into());

        assert_eq!(
            said(&[]),
            ("Extensions".into(), "".into(), Tone::Neutral, vec![])
        );
        assert_eq!(
            said(&[
                ("Theme", None),
                ("Bars", Some(&ExtStatus::Ready)),
                ("wai-rotinas", Some(&crashed)),
            ]),
            (
                "Extensions, wai-rotinas failed".into(),
                "wai-rotinas failed".into(),
                Tone::Danger,
                vec![
                    row("wai-rotinas", "Crashed", "exit code 1"),
                    row("Theme", "Enabled", ""),
                    row("Bars", "Running", ""),
                ]
            )
        );
        let two = said(&[("a", Some(&failed)), ("b", Some(&crashed))]);
        assert_eq!(
            (two.0.as_str(), two.1.as_str()),
            ("Extensions, 2 failed", "2 failed")
        );
    }

    fn servers(servers: &[(&str, McpStatus)]) -> McpCheck {
        let servers = servers.iter().map(|(n, s)| (n.to_string(), s.clone()));
        McpCheck::Done(servers.collect())
    }

    /// Words only for what is wrong; the name aloud always counts the connected.
    #[test]
    fn mcp_status_by_state() {
        let said = |check: &McpCheck| mcp_status(check).map(|s| (s.name, s.words, s.tone));
        let is = |name: &str, words: &str, tone| Some((name.into(), words.into(), tone));
        assert_eq!(said(&McpCheck::NotRun), None);
        assert_eq!(said(&McpCheck::Failed(NO_CLAUDE.into())), None);
        assert_eq!(said(&servers(&[])), None);
        assert_eq!(
            said(&McpCheck::Running),
            is("MCP, checking", "", Tone::Neutral)
        );
        assert_eq!(
            said(&McpCheck::Failed("Check failed: x".into())),
            is("MCP, check failed", "Check failed", Tone::Warning)
        );
        assert_eq!(
            said(&servers(&[("a", Connected), ("b", Connected)])),
            is("MCP 2", "", Tone::Neutral)
        );
        let need = [("a", Connected), ("b", NeedsAuth), ("c", NeedsAuth)];
        assert_eq!(
            said(&servers(&need)),
            is("MCP 1, 2 need sign-in", "2 need sign-in", Tone::Warning)
        );
        assert_eq!(
            said(&servers(&[("db", Pending)])),
            is("MCP 0, 1 needs approval", "1 needs approval", Tone::Warning)
        );
        assert_eq!(
            said(&servers(&[
                ("a", NeedsAuth),
                ("b", Pending),
                ("c", Pending)
            ])),
            is(
                "MCP 0, 1 needs sign-in, 2 need approval",
                "1 needs sign-in",
                Tone::Warning
            )
        );
        assert_eq!(
            said(&servers(&[
                ("a", Connected),
                ("b", Failed("down".into())),
                ("c", NeedsAuth)
            ])),
            is("MCP 1, 1 failed", "1 failed", Tone::Danger)
        );
    }

    /// The card says what to do, then every server, what needs something first.
    #[test]
    fn mcp_card_lists_what_needs_something_first() {
        let check = servers(&[
            ("a", Connected),
            ("b", Disabled),
            ("c", Pending),
            ("d", NeedsAuth),
            ("e", Failed("down\nstack".into())),
        ]);
        let card = mcp_status(&check).unwrap().card.unwrap();
        assert_eq!(
            card.text,
            "Run /mcp in Claude to sign in.\nStart Claude in this project to approve."
        );
        let rows = card.rows.iter();
        let rows: Vec<_> = rows
            .map(|r| (r.name.as_str(), r.state.as_str(), r.why.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("e", "Failed", "down"),
                ("d", "Needs sign-in", ""),
                ("c", "Needs approval", ""),
                ("a", "Connected", ""),
                ("b", "Off for this project", ""),
            ]
        );
        let failed = mcp_status(&McpCheck::Failed("Check failed: x".into())).unwrap();
        assert_eq!(failed.card.unwrap().text, "Check failed: x");
    }

    fn bar_item(state: Option<ItemState>) -> BarItem {
        let manifest = "id = \"bars\"\nname = \"Bars\"\nversion = \"1.0.0\"\n";
        BarItem {
            key: "bars#prs".into(),
            ext: wai_ext::parse_manifest(manifest, Path::new("."))
                .unwrap()
                .id,
            ext_name: "Bars".into(),
            id: "prs".into(),
            bar: Bar::Bottom,
            title: "PRs".into(),
            state,
        }
    }

    #[test]
    fn items_need_text_or_a_known_icon() {
        let item = |text: Option<&str>, icon: Option<&str>| {
            bar_item(Some(ItemState {
                text: text.map(Into::into),
                icon: icon.map(Into::into),
                ..Default::default()
            }))
        };
        let none = std::collections::BTreeSet::new();
        assert!(!drawn(&item(None, Some("no-such-icon")), &none));
        assert!(drawn(&item(Some("hi"), Some("no-such-icon")), &none));
        assert!(drawn(&item(None, Some("server")), &none));
        let hidden = ["bars#prs".to_string()].into();
        assert!(!drawn(&item(Some("hi"), None), &hidden));
    }

    /// An item's card names its extension, then has its tooltip, or its title.
    #[test]
    fn item_card_names_the_extension() {
        let said = |tooltip: Option<&str>| {
            let state = ItemState {
                tooltip: tooltip.map(Into::into),
                ..Default::default()
            };
            let status = item_status(&bar_item(Some(state)));
            let card = status.card.unwrap();
            (status.name, card.title, card.text)
        };
        let is = |text: &str| ("PRs".into(), "Bars".into(), text.into());
        assert_eq!(said(Some("2 green")), is("2 green"));
        assert_eq!(said(None), is("PRs"));
        let mut named = bar_item(Some(ItemState::default()));
        named.title = "Bars".into();
        assert_eq!(item_status(&named).card.unwrap().text, "", "not said twice");
    }

    /// The "+3" menu says what a card would: the item has none there.
    #[test]
    fn a_menu_entry_has_the_tooltip() {
        let said = |text: Option<&str>, tooltip: Option<&str>| {
            let state = ItemState {
                text: text.map(Into::into),
                tooltip: tooltip.map(Into::into),
                ..Default::default()
            };
            entry_words(&item_status(&bar_item(Some(state))))
        };
        assert_eq!(said(Some("Down"), Some("no network")), "Down: no network");
        assert_eq!(said(Some("3"), None), "3: PRs");
        assert_eq!(said(None, None), "PRs");
    }

    /// An extension may send a colour and nothing else to say what it means: the item then has
    /// its title and a triangle.
    #[test]
    fn what_is_wrong_has_an_icon_and_words() {
        use gpui_kit::assets::IconName::{Server, TriangleAlert};
        let said = |tone, text: Option<&str>, icon: Option<&str>| {
            let state = ItemState {
                text: text.map(Into::into),
                icon: icon.map(Into::into),
                tone,
                ..Default::default()
            };
            (item_icon(&state), item_status(&bar_item(Some(state))).words)
        };
        let is = |icon, words: &str| (icon, words.to_string());
        for tone in [Tone::Warning, Tone::Danger] {
            assert_eq!(said(tone, None, Some("server")), is(Some(Server), "PRs"));
            assert_eq!(
                said(tone, Some("Down"), None),
                is(Some(TriangleAlert), "Down")
            );
        }
        assert_eq!(said(Tone::Info, None, Some("server")), is(Some(Server), ""));
        assert_eq!(said(Tone::Info, Some("Up"), None), is(None, "Up"));
    }

    /// The widest shrink first, down to one width; then the words go; then the last items.
    #[test]
    fn items_shrink_then_drop_their_words_then_leave() {
        let items = [(100., LEAST), (200., LEAST), (60., LEAST)];
        let more = 40.;
        let none: [f32; 0] = [];
        // Two pixels go between two items.
        assert_eq!(fit(&items, more, 366.), [100., 200., 60.]);
        assert_eq!(fit(&items, more, 306.), [100., 140., 60.]);
        assert_eq!(fit(&items, more, 246.), [90., 90., 60.]);
        assert_eq!(fit(&items, more, 200.), [LEAST; 3]);
        assert_eq!(fit(&items, more, 96.), [LEAST; 3]);
        // "+1" and its gap take 42 of the room.
        assert_eq!(fit(&items, more, 95.), [LEAST]);
        assert_eq!(fit(&items, more, 74.), [LEAST]);
        assert_eq!(fit(&items, more, 73.), none);
        assert_eq!(fit(&items, more, -50.), none);
        assert_eq!(fit(&[], more, 500.), none);
    }

    /// In a crowded footer an item keeps some words when something is wrong, and when it has
    /// nothing else to show.
    #[test]
    fn what_is_wrong_keeps_its_words() {
        let least = |icon: bool, tone: Tone, full: f32| {
            let state = ItemState {
                text: Some("x".into()),
                tone,
                ..Default::default()
            };
            let mark = icon.then_some(Mark::Icon(gpui_kit::assets::IconName::Server));
            Item::new("k", "k", mark, item_status(&bar_item(Some(state)))).least(full)
        };
        assert_eq!(least(true, Tone::Neutral, 200.), LEAST);
        assert_eq!(least(true, Tone::Danger, 200.), WORDS);
        assert_eq!(least(true, Tone::Warning, 50.), 50.);
        assert_eq!(least(false, Tone::Neutral, 200.), WORDS);
    }

    /// Under the pointer, selected and pressed are three fills, each further from the frame.
    #[gpui_kit::test]
    fn each_state_has_its_fill(cx: &mut TestAppContext) {
        for theme in [
            wai_settings::ThemeChoice::Dark,
            wai_settings::ThemeChoice::Light,
        ] {
            let mut settings = wai_settings::Settings::default();
            settings.theme.mode = theme;
            cx.update(|cx| {
                crate::app::init(&settings, cx);
                let frame = aurora::frame(cx);
                let far = [aurora::hover_over(cx), aurora::selected(cx), pressed(cx)]
                    .map(|fill| (frame.blend(fill).l - frame.l).abs());
                assert!(far[0] > 0.04 && far[1] > far[0], "{far:?}");
                assert!(far[2] > far[1] + 0.02, "{far:?}");
            });
        }
    }

    /// A workspace with a failed MCP server, and no Claude to check it again.
    fn with_mcp(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        workspace.update(cx, |w, cx| {
            w.claude_program = Some("/nonexistent/claude".into());
            let check = servers(&[("db", Failed("down".into())), ("docs", Connected)]);
            w.set_mcp(check, cx);
        });
        (workspace, cx)
    }

    /// The card on screen, after `ms` more.
    fn card(ms: u64, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.draw(cx).clear(cx);
        });
        cx.debug_bounds("bottombar-card")
    }

    fn rest_on(id: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.hover(id, cx)
        });
    }

    fn bounds(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds()
        })
    }

    /// Whether item `id` has the focus.
    fn focused(id: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).focused() == Some(true)
        })
    }

    /// How many entries the open menu has.
    fn menu_entries(cx: &mut VisualTestContext) -> usize {
        crate::workspace::tests::menu_rows(cx).len()
    }

    /// Presses Tab until item `id` has the focus.
    pub(crate) fn tab_to(id: &'static str, cx: &mut VisualTestContext) {
        for _ in 0..80 {
            cx.simulate_keystrokes("tab");
            if focused(id, cx) {
                return;
            }
        }
        panic!("Tab never reached {id}");
    }

    fn section(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Section> {
        workspace.read_with(cx, |w, cx| Some(w.settings_view()?.read(cx).section()))
    }

    /// A card opens over the item the pointer rests on, closes once it leaves, and closes on a
    /// click, which opens what the card is about.
    #[gpui_kit::test]
    fn a_card_opens_on_a_rest_and_closes_on_a_click(cx: &mut TestAppContext) {
        let (workspace, cx) = with_mcp(cx);
        rest_on("bottombar-mcp", cx);
        assert_eq!(card(190, cx), None);
        let open = card(10, cx).expect("the card is open");
        let item = bounds("bottombar-mcp", cx);
        assert!(open.bottom() < item.top() && open.left() == item.left());

        rest_on("bottombar-interface", cx);
        assert_eq!(card(200, cx), None, "Interface has a tooltip, no card");

        rest_on("bottombar-mcp", cx);
        assert!(card(200, cx).is_some());
        click("bottombar-mcp", cx);
        assert_eq!(card(1_000, cx), None);
        assert_eq!(section(&workspace, cx), Some(Section::Mcp));
    }

    /// A card stays while the pointer is on it, and a long one is not taller than the window.
    #[gpui_kit::test]
    fn a_card_stays_under_the_pointer_and_in_the_window(cx: &mut TestAppContext) {
        let (workspace, cx) = with_mcp(cx);
        cx.simulate_resize(size(px(760.), px(400.)));
        let why = "it did not answer ".repeat(9);
        let failed = |ix| (format!("server {ix}"), Failed(why.clone()));
        let check = McpCheck::Done((0..20).map(failed).collect());
        workspace.update(cx, |w, cx| w.set_mcp(check, cx));
        rest_on("bottombar-mcp", cx);
        let open = card(200, cx).expect("the card is open");
        let item = bounds("bottombar-mcp", cx);
        assert!(
            open.top() >= px(8.) && open.bottom() < item.top(),
            "{open:?}"
        );
        cx.simulate_mouse_move(open.center(), None, Modifiers::none());
        assert!(card(1_000, cx).is_some());
        cx.simulate_mouse_move(point(px(600.), px(200.)), None, Modifiers::none());
        assert_eq!(card(200, cx), None);
    }

    /// The menu of a right-click takes the place of the card, and no other opens beside it.
    #[gpui_kit::test]
    fn no_card_opens_beside_a_menu(cx: &mut TestAppContext) {
        let (_, cx) = with_mcp(cx);
        rest_on("bottombar-mcp", cx);
        assert!(card(200, cx).is_some());
        let at = bounds("bottombar-mcp", cx).center();
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        // In the frame that has the menu: no other follows by itself.
        assert!(cx.debug_bounds("bottombar-card").is_none());
        assert_eq!(menu_entries(cx), 4);
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        rest_on("sidebar-extensions", cx);
        assert_eq!(card(1_000, cx), None);
        cx.simulate_keystrokes("escape");
        rest_on("bottombar-mcp", cx);
        assert!(card(200, cx).is_some());

        // The pointer reaches the other items beside the menu that the keyboard opened.
        tab_to("bottombar-mcp", cx);
        cx.simulate_keystrokes("shift-f10");
        cx.run_until_parked();
        rest_on("sidebar-extensions", cx);
        assert_eq!(card(1_000, cx), None);
        assert_eq!(menu_entries(cx), 4);
    }

    /// A press on a limit, which does nothing, leaves the focus where it was.
    #[gpui_kit::test]
    fn a_press_on_a_limit_keeps_the_focus(cx: &mut TestAppContext) {
        let (workspace, cx) = with_mcp(cx);
        let level = Level {
            percent: 52,
            resets_at: None,
        };
        let usage = RateLimit {
            levels: [(Limit::Week, level)].into(),
            ..Default::default()
        };
        workspace.update(cx, |w, cx| w.set_rate_limit(usage, cx));
        tab_to("bottombar-mcp", cx);
        let ring = bounds("bottombar-usage-week", cx).center();
        cx.simulate_click(ring, Modifiers::none());
        assert!(focused("bottombar-mcp", cx));
        tab_to("bottombar-usage-week", cx);
    }

    /// An item that leaves takes its card and its menu along: they do not open with its return.
    #[gpui_kit::test]
    fn a_card_leaves_with_its_item(cx: &mut TestAppContext) {
        let (workspace, cx) = with_mcp(cx);
        rest_on("bottombar-mcp", cx);
        assert!(card(200, cx).is_some());
        let was = workspace.read_with(cx, |w, _| w.mcp.clone());
        workspace.update(cx, |w, cx| w.set_mcp(McpCheck::NotRun, cx));
        assert_eq!(card(0, cx), None);
        rest_on("topbar-free", cx);
        workspace.update(cx, |w, cx| w.set_mcp(was.clone(), cx));
        assert_eq!(card(0, cx), None);

        tab_to("bottombar-mcp", cx);
        cx.simulate_keystrokes("shift-f10");
        cx.run_until_parked();
        assert_eq!(menu_entries(cx), 4);
        workspace.update(cx, |w, cx| w.set_mcp(McpCheck::NotRun, cx));
        assert_eq!(menu_entries(cx), 0);
        workspace.update(cx, |w, cx| w.set_mcp(was, cx));
        assert_eq!(menu_entries(cx), 0);
    }

    /// The focus opens an item's card at once. Esc closes it and leaves the focus; it opens
    /// again when the focus comes back.
    #[gpui_kit::test]
    fn the_keyboard_opens_and_closes_a_card(cx: &mut TestAppContext) {
        let (_, cx) = with_mcp(cx);
        tab_to("bottombar-mcp", cx);
        assert!(card(0, cx).is_some());
        cx.simulate_keystrokes("escape");
        assert_eq!(card(0, cx), None);
        assert!(focused("bottombar-mcp", cx));
        cx.simulate_keystrokes("tab");
        assert!(focused("sidebar-extensions", cx));
        assert!(card(0, cx).is_some());
        cx.simulate_keystrokes("shift-tab");
        assert!(card(0, cx).is_some());
        // The pointer has its own way: the card is not open where it does not rest.
        rest_on("topbar-free", cx);
        assert_eq!(card(0, cx), None);
    }

    /// Shift+F10 opens the bar's menu over the item in focus. Esc gives the focus back; an item
    /// hidden from there leaves the focus somewhere.
    #[gpui_kit::test]
    fn shift_f10_opens_the_menu_that_hides(cx: &mut TestAppContext) {
        let (workspace, cx) = with_mcp(cx);
        tab_to("bottombar-mcp", cx);
        cx.simulate_keystrokes("shift-f10");
        cx.run_until_parked();
        assert_eq!(menu_entries(cx), 4);
        assert_eq!(card(0, cx), None, "the menu stands where the card was");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(menu_entries(cx), 0);
        assert!(focused("bottombar-mcp", cx));

        cx.simulate_keystrokes("shift-f10");
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert!(label("bottombar-mcp", cx).is_none());
        assert!(workspace.read_with(cx, |w, _| w.hidden_items.contains("wai.mcp")));
        assert!(cx.update(|window, cx| window.focused(cx).is_some()));
    }

    /// Interface opens its menu, whose last word is Appearance; Settings and Extensions open their pages and are selected
    /// while those show.
    #[gpui_kit::test]
    fn the_footer_opens_settings_and_extensions(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let selected = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).selected()
            })
        };
        click("bottombar-interface", cx);
        assert_eq!(section(&workspace, cx), None);
        assert_eq!(selected("bottombar-interface", cx), Some(true));
        click("All appearance settings", cx);
        assert_eq!(section(&workspace, cx), Some(Section::Appearance));
        assert_eq!(selected("bottombar-interface", cx), Some(false));
        click("topbar-settings", cx);
        assert_eq!(section(&workspace, cx), Some(Section::Ai));
        assert_eq!(selected("topbar-settings", cx), Some(true));
        cx.simulate_keystrokes("escape");
        assert_eq!(section(&workspace, cx), None);
        assert_eq!(selected("topbar-settings", cx), Some(false));

        click("sidebar-extensions", cx);
        assert!(workspace.read_with(cx, |w, _| w.extensions_open));
        assert_eq!(selected("sidebar-extensions", cx), Some(true));
        // Extensions stays under Settings, which stands over it.
        click("topbar-settings", cx);
        assert_eq!(section(&workspace, cx), Some(Section::Ai));
        assert_eq!(selected("sidebar-extensions", cx), Some(false));
        cx.simulate_keystrokes("escape");
        assert_eq!(selected("sidebar-extensions", cx), Some(true));
    }

    /// Extensions and Settings always show, whatever an older wai saved as hidden.
    #[gpui_kit::test]
    fn extensions_and_settings_cannot_be_hidden(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        workspace.update(cx, |w, cx| {
            let keys = ["wai.extensions", "wai.settings", "wai.interface"];
            w.hidden_items = keys.map(String::from).into();
            cx.notify();
        });
        assert!(label("sidebar-extensions", cx).is_some());
        assert!(label("topbar-settings", cx).is_some());
        assert!(label("bottombar-interface", cx).is_none());
    }

    /// A window under 1080 px takes the words of Interface and Settings, not their names.
    #[gpui_kit::test]
    fn a_narrow_window_leaves_the_icons(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, fake_settings(""));
        cx.simulate_resize(size(px(1080.), px(700.)));
        assert!(bounds("bottombar-interface", cx).size.width > px(60.));
        cx.simulate_resize(size(px(1079.), px(700.)));
        for (id, name) in [
            ("bottombar-interface", "Interface"),
            ("topbar-settings", "Settings (⌘,)"),
        ] {
            assert_eq!(bounds(id, cx).size.width, px(LEAST));
            assert_eq!(label(id, cx).as_deref(), Some(name));
        }
    }

    /// The version is not in the footer: an update is, while it waits or was not installed.
    #[gpui_kit::test]
    fn only_an_update_shows_a_version(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        let mut said = |update: UpdateStatus| {
            workspace.update(cx, |w, cx| w.set_update(update, cx));
            label("bottombar-version", cx)
        };
        assert_eq!(said(UpdateStatus::UpToDate), None);
        assert_eq!(said(UpdateStatus::Failed("no network".into())), None);
        assert_eq!(said(available(None)).as_deref(), Some("Update to 0.10.0"));
        let failed = UpdateStatus::NotInstalled("disk full".into());
        assert_eq!(said(failed).as_deref(), Some("Update failed"));
        click("bottombar-version", cx);
        assert_eq!(section(&workspace, cx), Some(Section::Updates));
    }
}
