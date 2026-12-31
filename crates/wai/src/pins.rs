//! What the user hid or reordered in a bar, by key, and the menu that hides and shows it, from a
//! right-click or from the keyboard.

use std::collections::BTreeSet;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::campo::menu::{Menu as _, unchecked};
use crate::ext_host::BarItem;
use crate::settings_view::claude::McpCheck;
use crate::tools::own;
use crate::workspace::Workspace;

/// `default`'s keys: those in `order` first, in its order, then the rest as `default` has them.
fn ordered(default: &[String], order: &[String]) -> Vec<String> {
    let first = order.iter().filter(|key| default.contains(key));
    let rest = default.iter().filter(|key| !order.contains(key));
    first.chain(rest).cloned().collect()
}

/// One hideable item in a bar's menu; entries with a group list under its heading.
#[derive(Clone)]
pub(crate) struct HideEntry {
    pub key: String,
    pub label: SharedString,
    pub group: Option<SharedString>,
}

/// `menu` with a checked entry per item; a click shows or hides it.
pub(crate) fn hide_menu(
    menu: PopupMenu,
    entries: &[HideEntry],
    hidden: &BTreeSet<String>,
    workspace: WeakEntity<Workspace>,
) -> PopupMenu {
    let mut groups: Vec<&SharedString> = Vec::new();
    for group in entries.iter().filter_map(|e| e.group.as_ref()) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    let section = |menu: PopupMenu, group: Option<&SharedString>| {
        entries
            .iter()
            .filter(|e| e.group.as_ref() == group)
            .fold(menu, |menu, e| {
                let (key, workspace) = (e.key.clone(), workspace.clone());
                let item = PopupMenuItem::new(e.label.clone());
                let item = match hidden.contains(&e.key) {
                    true => unchecked(item),
                    false => item.checked(true),
                };
                menu.row(item.on_click(move |_, _, cx| {
                    workspace.update(cx, |w, cx| w.toggle_hidden(&key, cx)).ok();
                }))
            })
    };
    let mut menu = section(menu.dressed(), None);
    for group in groups {
        menu = menu.heading(group.clone());
        menu = section(menu, Some(group));
    }
    menu
}

/// wai's `own` entries, then `items` grouped under their extension's name.
pub(crate) fn hide_entries(own: &[(&str, &str)], items: &[BarItem]) -> Vec<HideEntry> {
    let own = own.iter().map(|(key, label)| HideEntry {
        key: key.to_string(),
        label: label.to_string().into(),
        group: None,
    });
    let ext = items.iter().map(|i| HideEntry {
        key: i.key.clone(),
        label: i.title.clone().into(),
        group: Some(i.ext_name.clone()),
    });
    own.chain(ext).collect()
}

/// A bar's menu that Shift+F10 opened over one of its items, by key; a right-click's is the
/// context menu's own.
#[derive(Default)]
pub(crate) struct KeyMenu {
    open: Option<(SharedString, Entity<PopupMenu>, Subscription)>,
    /// The press under way is on the item whose menu it closes: its click does not open it again.
    pressed: bool,
}

impl KeyMenu {
    /// Opens the menu that `build` fills, with the focus in it; closing it gives `focus` back.
    pub(crate) fn open(
        &mut self,
        over: SharedString,
        focus: FocusHandle,
        build: impl FnOnce(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
            build(menu.action_context(focus), window, cx)
        });
        menu.focus_handle(cx).focus(window, cx);
        let closed = cx.subscribe_in(&menu, window, |this, menu, _: &DismissEvent, window, cx| {
            if !crate::menus::kept(menu, window, cx) {
                this.close(cx)
            }
        });
        self.open = Some((over, menu, closed));
        cx.notify();
    }

    /// The button is down on `key`'s item.
    pub(crate) fn press(&mut self, key: &str) {
        self.pressed = self.over().is_some_and(|over| over == key);
    }

    /// The click that follows `press` opens the menu, unless the press closed it.
    pub(crate) fn opens(&mut self, click: &ClickEvent) -> bool {
        !std::mem::take(&mut self.pressed) || matches!(click, ClickEvent::Keyboard(_))
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        cx.notify();
    }

    /// The item it is open over.
    pub(crate) fn over(&self) -> Option<&SharedString> {
        self.open.as_ref().map(|(over, ..)| over)
    }

    /// The menu, while it is open over `key`.
    pub(crate) fn menu_over(&self, key: &str) -> Option<Entity<PopupMenu>> {
        (self.open.as_ref())
            .filter(|(over, ..)| over == key)
            .map(|(_, menu, _)| menu.clone())
    }
}

impl Workspace {
    pub(crate) fn shown(&self, key: &str) -> bool {
        !self.hidden_items.contains(key)
    }

    /// Hiding the icon of a tool closes it in the panel or column; a strip and a pane stay open.
    pub(crate) fn toggle_hidden(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.hidden_items.remove(key) {
            self.hidden_items.insert(key.to_string());
            self.tools.hide(key);
        } else if key == "wai.mcp" && matches!(self.mcp, McpCheck::NotRun) {
            self.check_mcp(cx);
        }
        if let Some(view) = &self.extensions {
            let hidden = self.hidden_items.clone();
            view.update(cx, |v, cx| v.set_hidden(hidden, cx));
        }
        self.save_state(cx);
        cx.notify();
    }

    /// The right bar's keys in the user's order, hidden ones included.
    pub(crate) fn rail_keys(&self, cx: &App) -> Vec<String> {
        let panels = self.ext_host.read(cx).rail_panels();
        let default: Vec<String> = own()
            .map(|own| own.key.to_string())
            .chain(panels.iter().map(|p| p.key()))
            .collect();
        ordered(&default, &self.rail_order)
    }

    /// Puts the bar's icon `from` where `to` is.
    pub(crate) fn move_rail(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        let mut keys = self.rail_keys(cx);
        let (Some(at), Some(was)) = (
            keys.iter().position(|k| k == to),
            keys.iter().position(|k| k == from),
        ) else {
            return;
        };
        let key = keys.remove(was);
        keys.insert(at, key);
        self.rail_order = keys;
        self.save_state(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use wai_settings::AppState;

    use super::ordered;
    use crate::sidebar::tests::label;
    use crate::update::UpdateStatus;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{
        click, fake_settings, launch, menu_item, open, open_at, question,
    };

    /// Hiding Updates in the footer's menu removes the one that waits, and a relaunch keeps it
    /// hidden.
    #[gpui_kit::test]
    fn bottom_items_hide_and_survive_a_relaunch(
        cx: &mut TestAppContext,
        relaunch: &mut TestAppContext,
    ) {
        let drawn = |cx: &mut VisualTestContext| label("bottombar-version", cx).is_some();
        let found = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            let failed = UpdateStatus::NotInstalled("disk full".into());
            workspace.update(cx, |w, cx| w.set_update(failed, cx));
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        cx.executor().allow_parking();
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        found(&workspace, cx);
        assert!(drawn(cx));
        menu_item("bottombar", "Updates", cx);
        assert!(!drawn(cx));
        assert!(AppState::load(&path).hidden.contains("wai.version"));

        relaunch.executor().allow_parking();
        let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while question(&workspace, cx).is_some() {
            click("approval-allow", cx);
        }
        found(&workspace, cx);
        assert!(!drawn(cx));
        menu_item("bottombar", "Updates", cx);
        assert!(drawn(cx));
    }

    /// Hiding a tool's icon removes it.
    #[gpui_kit::test]
    fn tool_icons_hide(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, fake_settings(""));
        assert!(label("topbar-terminal", cx).is_some());
        menu_item("tools", "Terminal", cx);
        assert!(label("topbar-terminal", cx).is_none());
    }

    #[test]
    fn ordered_skips_gone_keys_and_appends_new_ones() {
        let keys = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        assert_eq!(
            ordered(&keys(&["a", "b", "c", "d"]), &keys(&["c", "x", "a"])),
            keys(&["c", "a", "b", "d"])
        );
    }
}
