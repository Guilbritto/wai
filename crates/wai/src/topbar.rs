//! The top bar, the window's first row: the places, the project tabs, how many sessions wait for
//! the user, the search and the account. On macOS it is the title bar, with the traffic lights in
//! it.

mod tabs;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu};
use gpui_kit::component::{ActiveTheme as _, Icon, TitleBar, h_flex};
use gpui_kit::*;

use crate::app::OpenPalette;
use crate::appearance::fonts;
use crate::bars::in_menu;
use crate::menus::account_menu;
use crate::pins::{KeyMenu, hide_entries, hide_menu};
use crate::workspace::{TOP_BAR, WIDE, Workspace};
use crate::{aurora, campo};

pub(crate) use tabs::state_word;

/// What is left of the bar to move the window by, however many tabs there are.
const FREE: f32 = 28.;

impl Workspace {
    pub(crate) fn render_top_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let search = match cfg!(target_os = "macos") {
            true => "Search everything (⌘K)",
            false => "Search everything (Ctrl+K)",
        };
        let palette = campo::bar_button("topbar-palette", Lucide::Search, search, 30., false, cx)
            .on_click(
                cx.listener(|this, _, window, cx| this.open_palette(&OpenPalette, window, cx)),
            )
            .test_support();
        let right = h_flex()
            .debug_selector(|| "topbar-actions".into())
            // The title bar moves the window on a press anywhere in it, then a 1 px move, and
            // zooms on a double click; neither may start on a button.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex_none()
            .gap(px(8.))
            .children(self.waiting_button(window, cx))
            .children(self.shown("wai.palette").then_some(palette))
            .child(self.account_button(cx));
        let entries = hide_entries(&[("wai.palette", "Search")], &[]);
        let (hidden, workspace) = (self.hidden_items.clone(), cx.entity().downgrade());
        let build: Rc<dyn Fn(PopupMenu) -> PopupMenu> =
            Rc::new(move |menu| hide_menu(menu, &entries, &hidden, workspace.clone()));
        let menu = window.use_keyed_state("topbar-menu", cx, |_, _| KeyMenu::default());
        let opened = menu.read(cx).menu_over("topbar").map(|menu| {
            let under = anchored()
                .anchor(Anchor::TopRight)
                .snap_to_window_with_margin(px(8.))
                .child(menu);
            div()
                .absolute()
                .right(px(12.))
                .bottom(px(4.))
                .child(deferred(under).with_priority(gpui_kit::base::POPUP_PRIORITY))
        });

        let bar = h_flex()
            .id("topbar")
            .debug_selector(|| "topbar".into())
            .relative()
            // Width 0, then grown: the title bar's row sizes to its content otherwise, and many
            // tabs would push the actions out of the window.
            .w_0()
            .flex_1()
            .h_full()
            .gap(px(8.))
            .pr(px(12.))
            .items_center()
            .child(self.render_places(cx))
            .child(self.render_tabs(window, cx))
            .child(
                div()
                    .id("topbar-free")
                    .flex_1()
                    .min_w(px(FREE))
                    .h_full()
                    .test_support(),
            )
            .child(right)
            .children(opened)
            .test_support()
            // The right-click's menu, from any of its buttons; a tab has its own.
            .on_key_down({
                let build = build.clone();
                move |event, window, cx| {
                    let key = &event.keystroke;
                    if key.key != "f10" || !key.modifiers.shift || in_menu(window) {
                        return;
                    }
                    let Some(focus) = window.focused(cx) else {
                        return;
                    };
                    cx.stop_propagation();
                    menu.update(cx, |menu, cx| {
                        menu.open("topbar".into(), focus, |m, _, _| build(m), window, cx)
                    });
                }
            })
            .context_menu(move |menu, _, _| build(menu));
        if cfg!(target_os = "macos") {
            // After the traffic lights; full screen has none, and there the title bar brings a
            // `pl_3` of its own.
            let start = match window.is_fullscreen() {
                true => px(16.) - rems(0.75).to_pixels(window.rem_size()),
                false => px(86.),
            };
            TitleBar::new()
                .bg(transparent_black())
                .border_0()
                .pl(start)
                .h(px(TOP_BAR))
                .child(bar)
                .into_any_element()
        } else {
            h_flex()
                .flex_none()
                .h(px(TOP_BAR))
                .pl(px(16.))
                .child(bar)
                .into_any_element()
        }
    }

    /// How many sessions need the user, in every project; none, no button. A click goes to the one
    /// that has waited the longest, the next click to the next.
    fn waiting_button(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let n = self.waiting(cx).len();
        let label = format!("{n} waiting for you");
        let words = match window.viewport_size().width < px(WIDE) {
            true => format!("{n} waiting"),
            false => label.clone(),
        };
        let (ring, hover) = (cx.theme().ring, aurora::hover_over(cx));
        (n > 0).then(|| {
            h_flex()
                .id("topbar-waiting")
                .flex_none()
                .h(px(30.))
                .px(px(9.))
                .rounded(px(campo::RADIUS))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .whitespace_nowrap()
                .text_size(fonts::ui(cx, 13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::brasa_text(cx))
                .hover(move |el| el.bg(hover))
                .role(Role::Button)
                .aria_label(label)
                .tab_index(0)
                .focus_visible(move |el| el.border_color(ring))
                .tooltip(campo::tip("Go to the next one, the longest wait first"))
                .on_click(cx.listener(|this, _, window, cx| this.show_next_waiting(window, cx)))
                .child(words)
                .test_support()
        })
    }

    /// The account's disc: its initial, or a person when no one is signed in.
    fn account_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let account = self.account.read(cx);
        let login = account.login().filter(|login| !login.is_empty());
        let label = match login {
            Some(login) => format!("Account, {login}"),
            None => "Account, not signed in".into(),
        };
        let mark = match login.and_then(|login| login.chars().next()) {
            Some(letter) => div()
                .text_size(fonts::ui(cx, 12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx))
                .child(letter.to_uppercase().to_string())
                .into_any_element(),
            None => Icon::new(Lucide::User)
                .size(px(15.))
                .text_color(aurora::tinta_2(cx))
                .into_any_element(),
        };
        let workspace = cx.entity();
        Button::new("topbar-account")
            .ghost()
            .flex_none()
            .size(px(28.))
            .p_0()
            .rounded_full()
            .bg(aurora::selected(cx))
            .accessibility_label(label.clone())
            .tooltip(label)
            .child(mark)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                account_menu(menu, &workspace, window, cx)
            })
    }
}

#[cfg(test)]
mod review_tests {
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};

    use crate::chat::TurnState;
    use crate::sidebar::tests::{label, with_sessions};
    use crate::workspace::Workspace;
    use crate::workspace::tests::{click, menu_item, wait_until};

    /// One idle session, shown in the focused pane.
    fn shown_session(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = with_sessions(1, cx);
        wait_until(cx, "the resume to end", |cx| {
            workspace.read_with(cx, |w, cx| {
                w.sessions[0].read(cx).model.state == TurnState::Idle
            })
        });
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(session, false, window, cx)));
        cx.run_until_parked();
        (workspace, cx)
    }

    use gpui_kit::test::TestWindowExt as _;

    fn review_button(cx: &mut VisualTestContext) -> gpui_kit::test::ElementSnapshot {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("topbar-review")
        })
    }

    #[gpui_kit::test]
    fn rev_review_button_is_pressed_while_open(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        assert_eq!(review_button(cx).selected(), Some(false));
        click("topbar-review", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_some()));
        assert_eq!(review_button(cx).selected(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_close_button_and_pressed_button_close_review(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        click("topbar-review", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_some()));
        click("tool-close", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
        assert_eq!(review_button(cx).selected(), Some(false));
        click("topbar-review", cx);
        assert_eq!(review_button(cx).selected(), Some(true));
        click("topbar-review", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
        assert_eq!(review_button(cx).selected(), Some(false));
    }

    #[gpui_kit::test]
    fn rev_hidden_review_button_keeps_the_shortcut(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        menu_item("tools", "Review", cx);
        assert!(label("topbar-review", cx).is_none());
        cx.simulate_keystrokes("secondary-alt-r");
        assert!(workspace.read_with(cx, |w, _| w.review().is_some()));
        cx.simulate_keystrokes("secondary-alt-r");
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
    }
}
