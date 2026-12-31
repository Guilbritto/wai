//! The look of every menu. gpui-component draws a menu's box and fixes the height of its own rows,
//! so a row here is one of its custom items with wai's content, and the box's edge is drawn over
//! its own.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::appearance::fonts;
use crate::aurora;

/// A menu's row.
pub(crate) const ROW: f32 = 33.;
const RADIUS: f32 = 13.;
const PAD: f32 = 6.;
const ICON: f32 = 15.;

/// What a screen reader says of a row that cannot be picked.
pub(crate) const OFF: &str = "Unavailable";

/// A menu's icon: `nevoa`.
pub(crate) fn glyph(icon: Lucide, cx: &App) -> Icon {
    Icon::new(icon).text_color(aurora::nevoa(cx))
}

/// wai's rows for a `PopupMenu`. Every builder starts with `dressed`.
pub(crate) trait Menu: Sized {
    /// The width and the box of a menu. One too long for its window scrolls.
    fn dressed(self) -> Self;
    /// `dressed`, for a menu that may take the window's height.
    fn tall(self, window: &Window) -> Self;
    /// An item as a row of wai's: its icon, its words and at the right its keys.
    fn row(self, item: PopupMenuItem) -> Self;
    /// A quiet name over the rows that follow.
    fn heading(self, name: impl Into<SharedString>) -> Self;
    /// A row that opens a second menu at its right.
    fn sub(
        self,
        icon: Icon,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> Self;
}

impl Menu for PopupMenu {
    fn dressed(self) -> Self {
        // `edge` reads the box from the clip of what scrolls.
        self.min_w(px(210.)).scrollable(true)
    }

    fn tall(self, window: &Window) -> Self {
        let room = window.viewport_size().height - px(60.);
        self.dressed().max_h(room.min(px(600.)))
    }

    fn row(self, item: PopupMenuItem) -> Self {
        self.item(dress(item))
    }

    fn heading(self, name: impl Into<SharedString>) -> Self {
        let name: SharedString = name.into();
        self.item(
            PopupMenuItem::element(move |_, cx| {
                // The row around it is as wide as what it holds: a name out of the flow has no width.
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .items_end()
                    .pb(px(5.))
                    .child(
                        div()
                            .id(name.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(fonts::ui(cx, 12.5))
                            .text_color(aurora::nevoa(cx))
                            .aria_label(name.clone())
                            .test_support()
                            .child(name.clone()),
                    )
            })
            .disabled(true),
        )
    }

    fn sub(
        self,
        icon: Icon,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> Self {
        // The library's own row: the icon's margins make it as high as the others.
        let icon = placed(icon).my(px((ROW - ICON) / 2.));
        self.submenu_with_icon(Some(icon), name, window, cx, build)
    }
}

/// An icon in a row's icon column.
fn placed(icon: Icon) -> Icon {
    // The library sets its own, smaller size last.
    icon.min_w(px(ICON)).min_h(px(ICON)).ml(px(2.)).mr(px(7.))
}

fn dress(item: PopupMenuItem) -> PopupMenuItem {
    match item {
        PopupMenuItem::Item {
            icon,
            label,
            disabled,
            checked,
            is_link,
            action,
            handler,
        } => {
            let shown = action.as_ref().map(|action| action.boxed_clone());
            let face = move |window: &mut Window, cx: &mut App| {
                let nevoa = aurora::nevoa(cx);
                let keys = shown.as_ref().and_then(|action| keys(&**action, window));
                row_face()
                    .id(label.clone())
                    .role(Role::MenuItem)
                    .aria_label(label.clone())
                    .when(checked, |el| el.aria_toggled(Toggled::True))
                    // The library says it of its own rows only.
                    .when(disabled, |el| el.aria_description(OFF))
                    .test_support()
                    .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                    .children(keys.map(|keys| {
                        div()
                            .flex_none()
                            .text_size(fonts::ui(cx, 12.5))
                            .text_color(nevoa)
                            .child(keys)
                    }))
                    .when(is_link, |el| {
                        el.child(
                            Icon::new(Lucide::ExternalLink)
                                .size(px(13.))
                                .text_color(nevoa),
                        )
                    })
                    .child(edge())
                    .into_any_element()
            };
            PopupMenuItem::ElementItem {
                icon: match (icon, checked) {
                    (Some(icon), _) => Some(placed(icon)),
                    (None, true) => Some(placed(Icon::new(Lucide::Check))),
                    (None, false) => None,
                },
                disabled,
                checked,
                action,
                render: Box::new(face),
                handler,
            }
        }
        PopupMenuItem::ElementItem {
            icon,
            disabled,
            checked,
            action,
            render,
            handler,
        } => PopupMenuItem::ElementItem {
            icon: match (icon, checked) {
                (None, true) => Some(placed(Icon::new(Lucide::Check))),
                (icon, _) => icon.map(placed),
            },
            disabled,
            checked,
            action,
            render: Box::new(move |window, cx| {
                let inner = render(window, cx);
                (row_face().child(inner).child(edge())).into_any_element()
            }),
            handler,
        },
        other => other,
    }
}

/// An unchecked row of a menu whose other rows have a check: its words stay in line with theirs.
pub(crate) fn unchecked(item: PopupMenuItem) -> PopupMenuItem {
    item.icon(Icon::empty())
}

fn row_face() -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        // The library lets a row be wider than its menu: long words end in "…" before the edge.
        .max_w(px(440.))
        .h(px(ROW))
        .pr(px(2.))
        .gap(px(12.))
}

/// The keys that run `action` in the window, as the system writes them.
fn keys(action: &dyn Action, window: &Window) -> Option<String> {
    let context = KeyContext::parse("Workspace").ok()?;
    let binding = window.highest_precedence_binding_for_action_in_context(action, context)?;
    let key = binding.keystrokes().first()?;
    Some(Kbd::format(key.as_keystroke()))
}

/// The menus whose edge this frame has already, the outermost first.
#[derive(Default)]
struct Edged(Rc<std::cell::RefCell<Vec<EntityId>>>);
impl Global for Edged {}

/// The menu's edge: the box the library draws has 8 px corners and 4 px of padding, and takes no
/// style. The first row to be placed draws a band of the menu's own colour around it, up to
/// `RADIUS` and `PAD`, with a hairline.
fn edge() -> impl IntoElement {
    canvas(
        |_, window, cx| {
            let menus = cx.default_global::<Edged>().0.clone();
            let menu = window.current_view();
            if menus.borrow().contains(&menu) {
                return;
            }
            // A second menu stands over the one that opened it.
            let level = menus.borrow().len();
            menus.borrow_mut().push(menu);
            // `dressed` made it scroll: the clip is the box.
            let around = window.content_mask().bounds;
            let grow = px(PAD) - window.rem_size() * 0.25;
            let ring = around.dilate(grow + px(1.));
            let band = div()
                .absolute()
                .inset(px(1.))
                .rounded(px(RADIUS))
                .border(grow + px(2.))
                .border_color(cx.theme().popover);
            let mut edge = div()
                .relative()
                .w(ring.size.width)
                .h(ring.size.height)
                .child(band)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(RADIUS + 1.))
                        .border_1()
                        .border_color(aurora::borda_forte(cx)),
                )
                .into_any_element();
            edge.layout_as_root(ring.size.map(AvailableSpace::Definite), window, cx);
            let over = gpui_kit::base::POPUP_PRIORITY + level;
            window.defer_draw(edge, ring.origin, over, None);
        },
        |_, _, window, cx| {
            let menu = window.current_view();
            let menus = cx.default_global::<Edged>().0.clone();
            menus.borrow_mut().retain(|m| *m != menu);
        },
    )
    .absolute()
    .size_0()
}
