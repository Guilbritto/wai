//! What the draft screen and a running conversation share on their prompt box: the column it
//! sits in, the row of buttons under its text, and the extension panels drawn in and beside it.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::input::token_pill;
use crate::appearance::fonts;
use crate::campo::menu::{Menu as _, glyph};
use crate::ext_panel::ExtPanel;
use crate::{aurora, campo};

/// An extension's prompt panel (API 1.6), its width, and whether a side one has a box (API 1.7).
#[derive(Clone, PartialEq)]
pub struct PromptSlot {
    pub view: Entity<ExtPanel>,
    pub width: Pixels,
    pub frame: bool,
}

/// The prompt panels of `owner`, the focused pane's session or draft: `inside` its prompt box,
/// `side` beside it. The workspace sets it when one of them changes.
#[derive(Clone, Default, PartialEq)]
pub struct PromptSlots {
    pub owner: Option<EntityId>,
    pub inside: Option<PromptSlot>,
    pub side: Option<PromptSlot>,
}

impl Global for PromptSlots {}

/// Whether the prompt box holding the slots has text: bubbles (API 1.8) dim and wait meanwhile.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PromptTyping(pub bool);

impl Global for PromptTyping {}

/// Sets `PromptTyping` to `typing` when `owner` holds the prompt slots and the value changes.
pub(crate) fn set_typing(owner: EntityId, typing: bool, cx: &mut App) {
    let holds = cx.try_global::<PromptSlots>().and_then(|s| s.owner) == Some(owner);
    let now = cx.try_global::<PromptTyping>().copied().unwrap_or_default();
    if holds && now != PromptTyping(typing) {
        cx.set_global(PromptTyping(typing));
    }
}

/// The widest a session's prompt box gets. A panel beside it adds its own width.
pub(super) const WIDTH: f32 = 700.;

/// The widest the New session page's prompt box gets.
pub(super) const DRAFT_WIDTH: f32 = 640.;

/// The narrowest the prompt box gets for a slot: in a narrower pane the slots hide.
const MIN_FIELD: Pixels = px(360.);

/// The corners of the box, and of a framed panel beside it.
const RADIUS: f32 = 16.;

/// Between the box and the panel beside it.
const GAP: Pixels = px(8.);

/// Whether a pane `width` wide is too narrow for the usual paddings, labels and columns; 0 is a
/// pane not measured yet.
pub(super) fn narrow(width: Pixels) -> bool {
    width > px(0.) && width < MIN_FIELD + px(24.)
}

/// Whether a pane is one of four in a small window: what stood on one line takes two, and what can
/// be left out is. 0 is a pane not measured yet.
pub(super) fn tiny(width: Pixels) -> bool {
    width > px(0.) && width < px(150.)
}

/// The room between the prompt box and each side of a pane `width` wide.
pub(super) fn margin(width: Pixels) -> Pixels {
    match narrow(width) {
        true => px(12.),
        false => px(24.),
    }
}

/// The panels of `owner` that fit a pane `width` wide: the one inside its box, the one beside it.
fn slots(owner: EntityId, width: Pixels, cx: &App) -> (Option<PromptSlot>, Option<PromptSlot>) {
    let slots = cx
        .try_global::<PromptSlots>()
        .filter(|s| s.owner == Some(owner));
    let mut room = width - margin(width) * 2. - MIN_FIELD;
    let mut fit = |slot: Option<&PromptSlot>| {
        let slot = slot.filter(|s| s.width <= room)?.clone();
        room -= slot.width;
        Some(slot)
    };
    let inside = fit(slots.and_then(|s| s.inside.as_ref()));
    (inside, fit(slots.and_then(|s| s.side.as_ref())))
}

/// The room at the left and right of the prompt box of `owner` in a pane `width` wide, the panel
/// beside it included.
pub(super) fn pads(owner: EntityId, width: Pixels, cx: &App) -> (Pixels, Pixels) {
    let beside = slots(owner, width, cx).1.map_or(px(0.), |s| s.width + GAP);
    (margin(width), margin(width) + beside)
}

/// `child` as wide as the prompt box of `owner` and in line with it, over or under it, in a pane
/// `width` wide. `max` is the widest the box gets.
pub(super) fn column(
    owner: EntityId,
    width: Pixels,
    max: f32,
    child: impl IntoElement,
    cx: &App,
) -> Div {
    let (left, right) = pads(owner, width, cx);
    h_flex()
        .w_full()
        .justify_center()
        .pl(left)
        .pr(right)
        .child(div().flex_1().min_w_0().max_w(px(max)).child(child))
}

/// Whether `text` fits on one line of the box of `owner`, in a pane `width` wide (0: not measured
/// yet). A guess on the safe side, by its letters.
pub(super) fn one_line(text: &str, owner: EntityId, width: Pixels, cx: &App) -> bool {
    let (inside, side) = slots(owner, width, cx);
    let beside = side.map_or(px(0.), |s| s.width + GAP);
    let field = (width - margin(width) * 2. - beside).min(px(WIDTH));
    // 18 px at each side of the text, the hairline included.
    let room = field - inside.map_or(px(0.), |s| s.width) - px(36.);
    width == px(0.) || fonts::chat(cx, 7.5) * text.chars().count() as f32 <= room
}

/// The prompt box's row, as wide as its pane: `field`, centred, which holds `strip` over
/// `content`, plus the slots of `owner` that fit `width`, the row's width last frame. `measured`
/// gets this frame's. `field` says the widest it gets (`max_w`).
pub(super) fn prompt_row(
    owner: EntityId,
    strip: Option<AnyElement>,
    field: Stateful<Div>,
    content: Div,
    width: Pixels,
    measured: impl Fn(Pixels, &mut App) + 'static,
    cx: &App,
) -> Div {
    let (inside, side) = slots(owner, width, cx);
    // A click in a slot is the extension's: it does not put the caret in the textarea.
    let slot = |id: &'static str, slot: PromptSlot| {
        div()
            .id(id)
            .flex_none()
            .w(slot.width)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(slot.view)
    };
    let content = v_flex()
        .pt(px(13.))
        .px(px(8.))
        .pb(px(8.))
        .children(strip)
        .child(content);
    let field = match inside {
        Some(inside) => field.flex_row().child(content.flex_1().min_w_0()).child(
            slot("prompt-slot", inside)
                .border_l_1()
                .border_color(aurora::borda(cx))
                // Registers the id so tests can find it.
                .test_support(),
        ),
        None => field.child(content),
    }
    .flex_1()
    .min_w_0()
    // Registers the id so tests can find it.
    .test_support();
    let side = side.map(|side| {
        let (frame, width) = (side.frame, side.width);
        let el = slot("prompt-side", side);
        match frame {
            true => {
                el.rounded(px(RADIUS))
                    .border_1()
                    .overflow_hidden()
                    .bg(aurora::noite(cx))
                    .border_color(aurora::borda_forte(cx))
                    // Registers the id so tests can find it.
                    .test_support()
                    .into_any_element()
            }
            // Frameless, it floats: only its width is reserved, and anchored to the row's bottom
            // it grows up over what is above instead of moving it.
            false => div()
                .flex_none()
                .w(width)
                .relative()
                .child(el.absolute().bottom_0().left_0().test_support())
                .into_any_element(),
        }
    });
    let measure = canvas(
        move |bounds, _, cx| measured(bounds.size.width, cx),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    h_flex()
        .relative()
        .w_full()
        .px(margin(width))
        .justify_center()
        .items_end()
        .gap(GAP)
        .child(measure)
        .child(field)
        .children(side)
}

/// The box: raised, a hairline that is stronger while `focused` (its textarea draws no ring).
pub(super) fn frame(field: Stateful<Div>, focused: bool, cx: &App) -> Stateful<Div> {
    let line = match focused {
        true => cx.theme().input,
        false => aurora::borda_forte(cx),
    };
    field
        .font_family(fonts::chat_family(cx))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(line)
        .bg(aurora::noite_2(cx))
}

/// The box's text, 14.5 px on lines of 24, 17 px in from its edge. `paste` takes ⌘V of files and
/// images; it takes what height the box has.
pub(super) fn text(
    input: &Entity<TextareaState>,
    paste: impl Fn(&ClipboardItem, &mut Window, &mut App) -> bool + 'static,
    cx: &App,
) -> Div {
    let text = Textarea::new(input)
        .appearance(false)
        // Pads it 4 px at the sides, the least there is.
        .xsmall()
        .text_size(fonts::chat(cx, 14.5))
        .line_height(fonts::chat(cx, 24.))
        .token(|token, _, _| token_pill(token))
        .on_paste(paste);
    div().flex_grow(1.).px(px(5.)).child(text)
}

/// A quiet button of the row under the text, 30 px high: `icon`, then `words`, whose first gives
/// way when there is no room. No fill until the pointer is over it or what it opens shows.
/// `label` says all of it.
pub(super) fn pill(
    id: &'static str,
    icon: Option<Lucide>,
    words: Vec<SharedString>,
    label: String,
    cx: &App,
) -> Button {
    let icon_only = words.is_empty();
    let icon = icon.map(|icon| Icon::new(icon).with_size(px(15.)).flex_none());
    let words = words.into_iter().enumerate().map(|(ix, word)| {
        let el = div().whitespace_nowrap().child(word);
        match ix {
            0 => el.min_w_0().truncate(),
            _ => el.flex_none(),
        }
    });
    let content = h_flex()
        .when(!icon_only, |el| el.min_w_0().gap(px(7.)))
        .text_size(fonts::ui(cx, 13.))
        .children(icon)
        .children(words);
    let button = Button::new(id)
        .ghost()
        .tooltip(label.clone())
        .accessibility_label(label)
        .rounded(px(campo::RADIUS))
        .text_color(aurora::nevoa(cx))
        .child(content);
    match icon_only {
        true => button.size(px(30.)).p_0().flex_none(),
        false => button.h(px(30.)).px(px(9.)).min_w_0(),
    }
}

/// The "+" at the left of the row under the text; `build` fills the menu it opens over it, with
/// `plus_item`s.
pub(super) fn plus_menu<F>(build: F, cx: &App) -> impl IntoElement + use<F>
where
    F: Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
{
    Button::new("plus")
        .ghost()
        .icon(Icon::new(Lucide::Plus).with_size(px(17.)))
        .tooltip("Attach, mention, commands")
        .accessibility_label("Add")
        .size(px(30.))
        .rounded(px(campo::RADIUS))
        .text_color(aurora::tinta_2(cx))
        .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, window, cx| {
            build(menu.dressed().min_w(px(240.)), window, cx)
        })
}

/// A row of the "+" menu, `hint` at its end: another way to the same.
pub(super) fn plus_item(
    id: &'static str,
    icon: Lucide,
    label: &'static str,
    hint: &'static str,
    cx: &App,
) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        h_flex()
            .id(id)
            .role(Role::MenuItem)
            .aria_label(label)
            .flex_1()
            .justify_between()
            .gap_4()
            .child(label)
            .child(div().text_color(aurora::nevoa(cx)).child(hint))
            // Registers the id so tests can find and click it.
            .test_support()
    })
    .icon(glyph(icon, cx))
}

pub(super) fn attach_item(cx: &App) -> PopupMenuItem {
    plus_item(
        "attach",
        Lucide::Paperclip,
        "Attach files",
        "Or paste, drop",
        cx,
    )
}

pub(super) fn mention_item(cx: &App) -> PopupMenuItem {
    plus_item("plus-mention", Lucide::AtSign, "Mention a file", "@", cx)
}

/// The row under the text: "+" and the permission mode at the left, the model and the box's one
/// button at the right. In a narrow pane the pills' words give way, the buttons never; in a `tiny`
/// one the button goes under the pills.
pub(super) fn bar(
    plus: impl IntoElement,
    mode: Option<AnyElement>,
    model: Option<AnyElement>,
    go: Button,
    tiny: bool,
) -> Div {
    h_flex()
        .gap(px(2.))
        .when(tiny, |el| el.flex_wrap().justify_end())
        .child(div().flex_none().child(plus))
        .children(mode)
        .when(!tiny, |el| el.child(div().flex_1()))
        .children(model)
        .child(go.flex_none().ml(px(6.)))
}

#[cfg(test)]
mod tests {
    use super::{PromptSlots, PromptTyping, set_typing};
    use gpui_kit::{AppContext as _, TestAppContext};

    #[gpui_kit::test]
    fn only_the_slot_owner_sets_typing(cx: &mut TestAppContext) {
        let (a, b) = cx.update(|cx| (cx.new(|_| ()).entity_id(), cx.new(|_| ()).entity_id()));
        cx.update(|cx| {
            cx.set_global(PromptSlots {
                owner: Some(a),
                inside: None,
                side: None,
            });
            set_typing(b, true, cx);
            assert_eq!(
                cx.try_global::<PromptTyping>().copied().unwrap_or_default(),
                PromptTyping(false)
            );
            set_typing(a, true, cx);
            assert_eq!(*cx.global::<PromptTyping>(), PromptTyping(true));
            set_typing(a, false, cx);
            assert_eq!(*cx.global::<PromptTyping>(), PromptTyping(false));
        });
    }
}
