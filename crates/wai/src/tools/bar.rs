//! The right bar, on the frame right of the sheet: an icon for each of the project's tools, then
//! the extensions' panels and More.

use std::collections::HashMap;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _};
use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Tool, own};
use crate::appearance::fonts;
use crate::ext_host::{Panel, PanelIcon};
use crate::hover::Part;
use crate::pins::{HideEntry, hide_menu};
use crate::sidebar::needs_words;
use crate::workspace::{Preview, Workspace};
use crate::{aurora, campo};

/// The right bar's width.
pub(crate) const TOOL_BAR: f32 = 54.;
/// A tool's icon: its box and its glyph.
const ITEM: f32 = 38.;
const GLYPH: f32 = 17.;

/// An extension panel's mark on the bar: the first letters of its first two words, else of its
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

/// A tool's icon in the middle of a drag.
struct ToolDrag {
    key: String,
    label: SharedString,
}

/// What a click on a tool's icon does now, with its keys: "Hide terminal (⌃`)".
fn toggle_label(name: &str, shown: bool, keys: &str) -> String {
    let verb = if shown { "Hide" } else { "Show" };
    format!("{verb} {} ({keys})", name.to_lowercase())
}

impl Workspace {
    /// The agent of the session in focus opened a page the user has not seen.
    pub(crate) fn page_waits(&self, cx: &App) -> bool {
        (self.tools_session(cx)).is_some_and(|id| self.tools.waiting_pages.contains(&id))
    }

    /// What waits behind a tool's icon.
    pub(super) fn tool_waits(&self, tool: Tool, cx: &App) -> Option<String> {
        match tool {
            Tool::Summary => {
                let waiting = self.waiting(cx).len();
                (waiting > 0).then(|| needs_words(waiting))
            }
            Tool::Browser => match (self.browsers.len(), self.page_waits(cx)) {
                (_, true) => Some("Page waiting".into()),
                (0, _) => None,
                (1, _) => Some("1 page open".into()),
                (n, _) => Some(format!("{n} pages open")),
            },
            _ => None,
        }
    }

    /// What the icon of one of wai's tools says: what a click does, then what waits behind it.
    fn tool_label(&self, own: &super::Own, shown: bool, cx: &App) -> String {
        let mut label = toggle_label(own.name, shown, own.keys);
        label.extend(
            self.tool_waits(own.tool, cx)
                .map(|more| format!(". {more}")),
        );
        label
    }

    /// The icon of extension panel `p`, the `ix`th. A main panel's opens its pane, or shows it
    /// alone.
    fn panel_item(&self, ix: usize, p: &Panel, cx: &Context<Self>) -> AnyElement {
        let tool = Tool::Ext(p.view.entity_id());
        let on = self.tool_shown(tool, cx);
        let ink = match on {
            true => aurora::tinta(cx),
            false => aurora::nevoa(cx),
        };
        let mark = match &p.icon {
            Some(PanelIcon::Lucide(name)) => Icon::new(*name).size(px(GLYPH)).into_any_element(),
            Some(PanelIcon::Svg(path)) => svg()
                .external_path(path.clone())
                .size(px(GLYPH))
                .text_color(ink)
                .into_any_element(),
            None => div()
                .id(("panel-initials", ix))
                .test_support()
                .size(px(20.))
                .rounded(px(campo::TAG_RADIUS))
                .border(px(1.5))
                .border_color(ink)
                .flex()
                .items_center()
                .justify_center()
                .text_size(fonts::ui(cx, 11.))
                .child(initials(&p.title))
                .into_any_element(),
        };
        // Its peek has its name; while it is open, or as it has no peek, the tooltip does.
        campo::bar_plain(("tab-panel", ix), p.title.clone(), ITEM, on, cx)
            .when(on || p.main(), |el| el.tooltip(campo::tip(&p.title)))
            .child(mark)
            .when(!p.main(), |el| {
                el.on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    this.hover_tool(tool, Part::Anchor, *over, cx)
                }))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.toggle_tool(tool, window, cx)
            }))
            // Registers the id so tests can find and click it.
            .test_support()
            .into_any_element()
    }

    /// The bar's icons by key, and the entries of the menu that hides and shows them.
    fn tool_items(&self, cx: &Context<Self>) -> (HashMap<String, AnyElement>, Vec<HideEntry>) {
        let panels = self.ext_host.read(cx).rail_panels();
        let own_items = own().map(|own| {
            let on = self.tool_shown(own.tool, cx);
            let label = self.tool_label(own, on, cx);
            let tool = own.tool;
            // The peek says what the tooltip would, which would cover it.
            let item = campo::bar_plain(own.id, label.clone(), ITEM, on, cx)
                .when(on, |el| el.tooltip(campo::tip(&label)))
                .child(Icon::new(own.icon).size(px(GLYPH)))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    this.hover_tool(tool, Part::Anchor, *over, cx)
                }))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.toggle_tool(own.tool, window, cx)
                }))
                .when(own.tool == Tool::Browser && self.page_waits(cx), |el| {
                    el.relative().child(
                        div()
                            .id("browser-dot")
                            .aria_label("Page waiting")
                            .absolute()
                            .top(px(6.))
                            .right(px(6.))
                            .size(px(8.))
                            .rounded_full()
                            .bg(aurora::brasa(cx))
                            .test_support(),
                    )
                })
                .test_support();
            (own.key.to_string(), item.into_any_element())
        });
        let items = panels.iter().enumerate();
        let items = items.map(|(ix, p)| (p.key(), self.panel_item(ix, p, cx)));
        let entries = own().map(|own| HideEntry {
            key: own.key.into(),
            label: own.name.into(),
            group: None,
        });
        let entries = entries.chain(panels.iter().map(|p| HideEntry {
            key: p.key(),
            label: p.title.clone().into(),
            group: Some(p.ext_name.clone()),
        }));
        (own_items.chain(items).collect(), entries.collect())
    }

    /// The right bar: the tools in the user's order (a drag moves one), a rule before the first
    /// extension's panel, then More, which hides and shows them as the bar's own menu does.
    pub(crate) fn render_tool_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (mut items, entries) = self.tool_items(cx);
        let order = self.rail_keys(cx);
        let mut bar: Vec<AnyElement> = Vec::new();
        let (mut own_seen, mut ruled) = (false, false);
        for key in order.iter().filter(|key| self.shown(key)) {
            let (Some(item), Some(entry)) =
                (items.remove(key), entries.iter().find(|e| e.key == *key))
            else {
                continue;
            };
            let extension = entry.group.is_some();
            if extension && own_seen && !ruled {
                ruled = true;
                bar.push(
                    div()
                        .id("rail-sep")
                        .flex_none()
                        .w(px(22.))
                        .h(px(1.))
                        .my(px(4.))
                        .bg(aurora::borda_forte(cx))
                        .into_any_element(),
                );
            }
            own_seen |= !extension;
            bar.push(self.movable(entry, order.clone(), item, cx));
        }
        let (hidden, workspace) = (self.hidden_items.clone(), cx.entity().downgrade());
        let more = {
            let (entries, hidden, workspace) = (entries.clone(), hidden.clone(), workspace.clone());
            Button::new("rail-more")
                .ghost()
                .flex_none()
                .size(px(ITEM))
                .p_0()
                .rounded(px(10.))
                .accessibility_label("More")
                .tooltip("More")
                .child(
                    Icon::new(Lucide::Ellipsis)
                        .size(px(GLYPH))
                        .text_color(aurora::nevoa(cx)),
                )
                .dropdown_menu(move |menu, _, _| {
                    hide_menu(menu, &entries, &hidden, workspace.clone())
                })
        };
        v_flex()
            .id("tools")
            .debug_selector(|| "tools".into())
            .flex_none()
            .w(px(TOOL_BAR))
            .h_full()
            .items_center()
            .py(px(6.))
            .gap(px(4.))
            // More panels than the window is high.
            .overflow_y_scroll()
            .children(bar)
            .child(more)
            .test_support()
            .context_menu(move |menu, _, _| hide_menu(menu, &entries, &hidden, workspace.clone()))
    }

    /// `item` where a drag picks it up and another one is dropped. The edge it would go to is
    /// lit, in the colour of a drop zone's: the bottom one when dragged down, as it takes the
    /// target's place.
    fn movable(
        &self,
        entry: &HideEntry,
        order: Vec<String>,
        item: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let key = entry.key.clone();
        let (over, target) = (key.clone(), key.clone());
        let line = aurora::boreal(cx).alpha(0.45);
        let seen: Vec<_> = order.iter().filter(|key| self.shown(key)).collect();
        let at = seen.iter().position(|k| **k == key);
        let beside = |by: isize| {
            let to = at.and_then(|at| at.checked_add_signed(by));
            to.and_then(|to| seen.get(to)).map(|key| key.to_string())
        };
        let (up, down, moved) = (beside(-1), beside(1), key.clone());
        let drag = ToolDrag {
            key: key.clone(),
            label: entry.label.clone(),
        };
        div()
            .id(SharedString::from(format!("rail-{key}")))
            .flex_none()
            .border_t_2()
            .border_b_2()
            // The borders take no room: the icons sit where they did.
            .my(px(-2.))
            .border_color(transparent_black())
            .on_drag(drag, |drag, offset, _, cx| {
                cx.new(|_| Preview(drag.label.clone(), offset))
            })
            .drag_over(move |style, drag: &ToolDrag, _, _| {
                let at = |k: &str| order.iter().position(|o| o == k);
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
            .on_drop(cx.listener(move |this, drag: &ToolDrag, _, cx| {
                this.move_rail(&drag.key, &target, cx)
            }))
            // The keyboard's drag: Option (Alt) with an arrow.
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let to = match event.keystroke.key.as_str() {
                    "up" => &up,
                    "down" => &down,
                    _ => return,
                };
                if let (true, Some(to)) = (event.keystroke.modifiers.alt, to) {
                    cx.stop_propagation();
                    this.move_rail(&moved, to, cx)
                }
            }))
            .child(item)
            .into_any_element()
    }
}
