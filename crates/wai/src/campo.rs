//! "Campo": one look for every control, dark and light. Colors gpui-component paints itself come
//! from the theme (aurora.json); the shapes it cannot express live here.
//! Spec: docs/superpowers/specs/2026-11-16-wai-campo-design.md.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{Dialog, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::panel::{RowTone, Swatch, Tone};

use crate::appearance::colors::{Palette, readable};
use crate::appearance::fonts;
use crate::aurora;

pub(crate) mod menu;
pub(crate) mod toast;

/// Height of every clickable control in a row: field, select, button, menu trigger.
pub(crate) const H: f32 = 28.;
/// Control corners.
pub(crate) const RADIUS: f32 = 8.;
/// The corners of what only labels: a badge, a tag, a count.
pub(crate) const TAG_RADIUS: f32 = 6.;

/// Inputs, selects and logs sit below the surface.
pub(crate) fn recessed(cx: &App) -> Hsla {
    Palette::global(cx).control_recessed
}
/// Cards and list rows.
pub(crate) fn glass(cx: &App) -> Hsla {
    Palette::global(cx).control_glass
}
pub(crate) fn glass_hover(cx: &App) -> Hsla {
    Palette::global(cx).control_glass_hover
}
/// A control's border.
pub(crate) fn line(cx: &App) -> Hsla {
    cx.theme().border
}
/// Faint text: table headers, placeholders.
pub(crate) fn dim(cx: &App) -> Hsla {
    Palette::global(cx).control_dim
}
/// `boreal`: a selected card's edge, progress.
pub(crate) fn violet(cx: &App) -> Hsla {
    Palette::global(cx).boreal
}

/// The focus halo: 3 px of the theme's `ring` around the control.
pub(crate) fn halo(cx: &App) -> Vec<BoxShadow> {
    let alpha = if cx.theme().is_dark() { 0x33 } else { 0x2e };
    let color = cx.theme().ring.alpha(alpha as f32 / 255.);
    vec![BoxShadow::new(px(0.), px(0.), color).spread_radius(px(3.))]
}

/// A field: 28 px, 8 px corners, recessed, a hairline border; `ring` with the halo when `focused`.
/// gpui-component's `Input` and `Select` draw their own focus from the theme's `ring`, so pass
/// `false` for them.
pub(crate) fn field<E: Styled>(el: E, focused: bool, cx: &App) -> E {
    let el = el.h(px(H)).rounded(px(8.)).border_1().bg(recessed(cx));
    match focused {
        true => el.border_color(cx.theme().ring).shadow(halo(cx)),
        false => el.border_color(line(cx)),
    }
}

/// A search or filter field: `field` with a 14 px `nevoa` glyph, 8 px from the edge and 8 px from
/// the text. What goes at its right (a toggle, a key cap) is the caller's.
pub(crate) fn search_field(
    icon: Lucide,
    input: &Entity<InputState>,
    window: &Window,
    cx: &App,
) -> Div {
    let focused = input.focus_handle(cx).contains_focused(window, cx);
    let glyph = Icon::new(icon)
        .with_size(px(14.))
        .text_color(Palette::global(cx).nevoa);
    field(gpui_kit::component::h_flex(), focused, cx)
        .px(px(8.))
        .gap(px(8.))
        .items_center()
        .child(div().flex_none().child(glyph))
        .child(
            Input::new(input)
                .appearance(false)
                .small()
                .px_0()
                .flex_1()
                .min_w_0(),
        )
}

/// A tone's (background, text, border): tinted, the tone as text. The tint is laid over the
/// sheet's own colour, opaque, so the text reads the same on a selected row or the frame. The
/// neutral one is translucent instead, a step from whatever is under it: opaque, it is the frame's
/// own grey.
pub(crate) fn tint(tone: Tone, cx: &App) -> (Hsla, Hsla, Hsla) {
    let p = Palette::global(cx);
    let color = tone_color(tone, cx);
    let (fill, edge) = match tone {
        Tone::Neutral => (glass_hover(cx), line(cx)),
        Tone::Warning => (p.ambar_fill, color.opacity(0.38)),
        _ if cx.theme().is_dark() => (color.opacity(0.15), color.opacity(0.38)),
        _ => (color.opacity(0.12), color.opacity(0.38)),
    };
    let (fill, seen) = match tone {
        Tone::Neutral => (fill, grounds(cx).map(|under| under.blend(fill)).to_vec()),
        _ => (p.noite.blend(fill), vec![p.noite.blend(fill)]),
    };
    (fill, readable(tone_text(tone, cx), p.tinta, &seen), edge)
}

/// What a tag may sit on: the sheet, the frame and a selected row.
fn grounds(cx: &App) -> [Hsla; 3] {
    let frame = aurora::frame(cx);
    let sheet = aurora::noite(cx);
    [sheet, frame, frame.blend(aurora::selected(cx))]
}

/// A tone's colour as words: `tone_color`, except a warning's, which is `ambar_text`.
pub(crate) fn tone_text(tone: Tone, cx: &App) -> Hsla {
    match tone {
        Tone::Warning => Palette::global(cx).ambar_text,
        tone => tone_color(tone, cx),
    }
}

/// A tone's colour as a mark (an icon, a bar), from the palette roles: `ceu` info, `ok` success,
/// `ambar` warning, `erro` danger; its words are `tone_text`. Never `brasa`, which is for what
/// needs the user.
pub(crate) fn tone_color(tone: Tone, cx: &App) -> Hsla {
    let p = Palette::global(cx);
    match tone {
        Tone::Neutral => p.nevoa,
        Tone::Info => p.ceu,
        Tone::Success => p.ok,
        Tone::Warning => p.ambar,
        Tone::Danger => p.erro,
    }
}

/// A table row's tint (API 1.19) as (fill, edge colour): warning, danger and success are the tone
/// roles; added and removed are the diff pair (`ok` and `erro`), a little stronger.
pub(crate) fn row_tone(tone: RowTone, cx: &App) -> (Hsla, Hsla) {
    let (color, fill) = match tone {
        RowTone::Warning => {
            let fill = Palette::global(cx).ambar_fill;
            return (fill.opacity(0.6), tone_color(Tone::Warning, cx));
        }
        RowTone::Danger => (tone_color(Tone::Danger, cx), 0.10),
        RowTone::Success => (tone_color(Tone::Success, cx), 0.10),
        RowTone::Added => (tone_color(Tone::Success, cx), 0.16),
        RowTone::Removed => (tone_color(Tone::Danger, cx), 0.16),
    };
    (color.opacity(fill), color)
}

/// The colour a `pixels` palette token names.
pub(crate) fn swatch(swatch: Swatch, cx: &App) -> Hsla {
    let p = Palette::global(cx);
    match swatch {
        Swatch::Ink => p.tinta,
        Swatch::Dim => p.nevoa,
        Swatch::Accent => p.boreal,
        Swatch::Signal => p.brasa,
        Swatch::Ok => p.ok,
        Swatch::Warn => p.ambar,
        Swatch::Danger => p.erro,
        Swatch::Info => p.ceu,
        Swatch::Plate(n) => p.plate[usize::from(n).min(5)],
        Swatch::PlateInk => p.plate_ink,
    }
}

/// The default button: a plain fill (the theme's `button.*`), 28 px, 13 px medium.
pub(crate) fn button(b: Button, cx: &App) -> Button {
    Styled::h(b, px(H))
        .px_3()
        .border_0()
        .rounded(px(RADIUS))
        .text_size(fonts::ui(cx, 13.))
        .font_weight(FontWeight::MEDIUM)
}

/// The one filled button: `boreal`, semibold.
pub(crate) fn primary(b: Button, cx: &App) -> Button {
    button(b.primary(), cx).font_weight(FontWeight::SEMIBOLD)
}

/// Grey like the default button, the label red (the theme's `button.danger.*`).
pub(crate) fn danger(b: Button, cx: &App) -> Button {
    button(b.danger(), cx)
}

/// A menu item that destroys something: red words, like a `danger` button. It goes last, under a
/// separator.
pub(crate) fn danger_item(label: impl Into<SharedString>, cx: &App) -> PopupMenuItem {
    let (label, color) = (label.into(), Palette::global(cx).erro);
    PopupMenuItem::element(move |_, _| {
        div()
            .id("danger-item")
            .aria_label(label.clone())
            .test_support()
            .text_color(color)
            .child(label.clone())
    })
}

/// An icon-only button: a 28 px square.
pub(crate) fn icon(b: Button) -> Button {
    b.ghost().size(px(H))
}

/// What a shortcut's label says: `mac` on macOS, `other` on Windows and Linux.
pub(crate) const fn keys(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

/// An icon button of the window's bars, `size` px square: 26 in the footer, 30 in the top bar, 38
/// in the right bar and the folded list. `on` while what it opens shows. The caller adds the click
/// and `test_support`.
pub(crate) fn bar_button(
    id: impl Into<ElementId>,
    icon: Lucide,
    label: impl Into<SharedString>,
    size: f32,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let glyph = if size >= 28. { 17. } else { 15. };
    bar_item(id, label, size, on, cx).child(Icon::new(icon).size(px(glyph)))
}

/// `bar_button` without its icon, for a mark of another kind (an extension's file, its initials).
pub(crate) fn bar_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    size: f32,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    bar_plain(id, label.clone(), size, on, cx).tooltip(tip(&label))
}

/// `bar_item` without a tooltip: a card that opens under the pointer says it all.
pub(crate) fn bar_plain(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    size: f32,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let (ring, ink) = (cx.theme().ring, aurora::tinta(cx));
    let hover = match on {
        true => aurora::selected(cx),
        false => aurora::hover_over(cx),
    };
    let radius = match size {
        s if s >= 38. => 10.,
        s if s >= 28. => 8.,
        _ => 7.,
    };
    div()
        .id(id)
        .relative()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .text_color(if on { ink } else { aurora::nevoa(cx) })
        .when(on, |el| el.bg(aurora::selected(cx)))
        .cursor_pointer()
        .hover(move |el| el.bg(hover).text_color(ink))
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(on)
        .tab_index(0)
        .focus_visible(move |el| el.border_color(ring))
}

/// How many wait for the user, beside a name: a bare number in the accent. What it counts is in
/// the label of the control it sits in.
pub(crate) fn count(n: usize, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(aurora::brasa_text(cx))
        .child(n.to_string())
}

/// The widest a tooltip's text gets before it wraps.
const TIP: f32 = 400.;

/// A tooltip that says all of `text`: a long one wraps instead of leaving the window.
pub(crate) fn tip(text: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let text = SharedString::from(text.to_string());
    move |window, cx| {
        let text = text.clone();
        // The text of `Tooltip::new` never wraps.
        let words = move |_: &mut Window, _: &mut App| {
            (div().debug_selector(|| "tip".into()))
                .max_w(px(TIP))
                .child(text.clone())
        };
        Tooltip::element(words).build(window, cx)
    }
}

/// A line `h` high that drops its last parts when there is no room for them: they wrap under it,
/// out of sight. Each part is `h` high. The first stays, cut to the line; an empty one before it
/// lets it drop too.
pub(crate) fn dropping(h: Pixels) -> Div {
    div().flex().flex_wrap().min_w_0().h(h).overflow_hidden()
}

/// A part of a `dropping` line that takes the room left: it gives way down to `min`, then it and
/// the parts after it drop.
pub(crate) fn filling(h: Pixels, min: f32) -> Div {
    div()
        .flex()
        .items_center()
        .h(h)
        .flex_grow(1.)
        .flex_shrink(1.)
        .flex_basis(px(min))
        .min_w_0()
}

/// A changed file on a line `h` high: its `name`, then its `folder` in `small` text. The name
/// keeps its width; the folder gives way from its start, and drops out once only a few letters of
/// it would show. `ids` are the two parts'.
pub(crate) fn file_line(
    ids: [ElementId; 2],
    name: &str,
    folder: &str,
    h: Pixels,
    small: Pixels,
    cx: &App,
) -> Div {
    let part = |id: ElementId, text: &str| {
        let text = SharedString::from(text.to_string());
        (div().id(id).aria_label(text.clone()).min_w_0().truncate())
            .child(text)
            // Registers the id so tests can find it.
            .test_support()
    };
    let [name_id, folder_id] = ids;
    let letters = folder.chars().count().min(6) as f32;
    dropping(h)
        .flex_1()
        .child(
            (div().flex().items_center().flex_none().max_w_full().h(h)).child(part(name_id, name)),
        )
        .when(!folder.is_empty(), |el| {
            el.child(
                filling(h, 4. + letters * 0.6 * f32::from(small))
                    .pl(px(4.))
                    .child(
                        part(folder_id, folder)
                            .text_ellipsis_start()
                            .text_size(small)
                            .text_color(aurora::nevoa(cx)),
                    ),
            )
        })
}

/// The tile of a dialog, over an alert's title or before a sheet's: 32 px, `vidro` fill, a
/// `tinta_2` glyph.
pub(crate) fn alert_tile(icon: Lucide, cx: &App) -> Div {
    let p = Palette::global(cx);
    div()
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(p.vidro)
        .child(Icon::new(icon).with_size(px(18.)).text_color(p.tinta_2))
}

/// The surface of a dialog: `noite_2`, 16 px corners, a hairline and its shadow, no close button.
fn floating(dialog: Dialog, cx: &App) -> Dialog {
    let p = Palette::global(cx);
    dialog
        .close_button(false)
        .bg(p.noite_2)
        .border_color(p.borda)
        .rounded(px(16.))
        .shadow_lg()
        .p(px(20.))
}

/// A macOS alert: 300 px, centred, no close button; the tile, the title and the body in the
/// middle. Its buttons go in `alert_actions`.
pub(crate) fn alert(
    dialog: Dialog,
    icon: Lucide,
    title: impl IntoElement,
    body: impl IntoElement,
    cx: &App,
) -> Dialog {
    let p = Palette::global(cx);
    let title = gpui_kit::component::v_flex()
        .w_full()
        .items_center()
        .gap(px(8.))
        .child(alert_tile(icon, cx))
        .child(
            div()
                .text_center()
                .text_size(fonts::ui(cx, 13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        );
    let body = div()
        .w_full()
        .text_center()
        .text_size(fonts::ui(cx, 12.))
        .text_color(p.tinta_2)
        .child(body);
    floating(dialog, cx)
        .w(px(300.))
        .centered()
        .title(title)
        .child(body)
}

/// An alert's buttons: one column of 32 px capsules without an edge, each as wide as the alert.
/// The default first, Cancel last.
pub(crate) fn alert_actions(buttons: impl IntoIterator<Item = Button>, cx: &App) -> DialogFooter {
    DialogFooter::new()
        .flex_col()
        .items_stretch()
        .pt(px(8.))
        .children(
            buttons
                .into_iter()
                .map(|b| b.w_full().h(px(32.)).border_0().into_any_element()),
        )
        .text_size(fonts::ui(cx, 13.))
}

/// A form sheet: 420 px, the tile and the title in a row. Its buttons end the footer, the default
/// one last.
pub(crate) fn sheet(dialog: Dialog, icon: Lucide, title: impl IntoElement, cx: &App) -> Dialog {
    floating(dialog, cx)
        .w(px(420.))
        .title(sheet_head(icon, title, cx))
}

/// A sheet's heading: the tile and the title in a row.
pub(crate) fn sheet_head(icon: Lucide, title: impl IntoElement, cx: &App) -> Div {
    gpui_kit::component::h_flex()
        .gap(px(12.))
        .items_center()
        .child(alert_tile(icon, cx))
        .child(
            div()
                .text_size(fonts::ui(cx, 15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

/// An empty state, centred in its pane: a 44 px `nevoa` glyph, a title, a line under it and the
/// buttons (the primary first).
pub(crate) fn empty(
    icon: Lucide,
    title: impl IntoElement,
    body: Option<AnyElement>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> Div {
    centred(icon, Palette::global(cx).nevoa, title, body, actions, cx)
}

/// `empty` for something that failed: the glyph is a red `CircleAlert`, and the line says why.
pub(crate) fn failed(
    title: impl IntoElement,
    why: impl IntoElement,
    actions: Vec<AnyElement>,
    cx: &App,
) -> Div {
    let (icon, color) = (Lucide::CircleAlert, Palette::global(cx).erro);
    centred(
        icon,
        color,
        title,
        Some(why.into_any_element()),
        actions,
        cx,
    )
}

fn centred(
    icon: Lucide,
    color: Hsla,
    title: impl IntoElement,
    body: Option<AnyElement>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> Div {
    gpui_kit::component::v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px_6()
        .child(Icon::new(icon).with_size(px(44.)).text_color(color))
        .child(
            div()
                .text_size(fonts::ui(cx, 17.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_center()
                .child(title),
        )
        .children(body.map(|body| {
            div()
                .max_w(px(320.))
                .text_size(fonts::ui(cx, 13.))
                .text_color(cx.theme().muted_foreground)
                .text_center()
                .child(body)
        }))
        .when(!actions.is_empty(), |el| {
            el.child(
                gpui_kit::component::h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.))
                    .pt(px(8.))
                    .children(actions),
            )
        })
}

/// A small sentence-case label: table and section headers, settings groups.
pub(crate) fn label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(fonts::ui(cx, 11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A card, as extension panels and settings groups draw it: `noite_2`, a hairline, radius 10.
pub(crate) fn card(cx: &App) -> Div {
    let p = Palette::global(cx);
    div()
        .rounded(px(10.))
        .border_1()
        .border_color(p.borda)
        .bg(p.noite_2)
}

/// A tinted tag, no border.
pub(crate) fn badge(text: impl Into<SharedString>, tone: Tone, cx: &App) -> Div {
    let (fill, color, _) = tint(tone, cx);
    div()
        .flex_none()
        .px(px(8.))
        .rounded(px(TAG_RADIUS))
        .bg(fill)
        .text_size(fonts::ui(cx, 11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(text.into())
}

/// A quiet tag: a count, or where a row comes from. What says a state is a `badge`.
pub(crate) fn chip(child: impl IntoElement, cx: &App) -> Div {
    div()
        .flex_none()
        .min_w(px(20.))
        .px(px(6.))
        .rounded(px(TAG_RADIUS))
        .bg(aurora::vidro(cx))
        .text_size(fonts::ui(cx, 11.))
        .text_center()
        .text_color(aurora::tinta_2(cx))
        .child(child)
}

/// A badge with an icon before the text: a tone says its state in words and a glyph too.
pub(crate) fn tag(
    icon: Option<Lucide>,
    text: impl Into<SharedString>,
    tone: Tone,
    cx: &App,
) -> Div {
    let (fill, color, _) = tint(tone, cx);
    gpui_kit::component::h_flex()
        .flex_none()
        .h(px(18.))
        .px(px(8.))
        .gap(px(3.))
        .items_center()
        .rounded(px(TAG_RADIUS))
        .bg(fill)
        .text_size(fonts::ui(cx, 11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .children(icon.map(|i| Icon::new(i).with_size(px(11.))))
        .child(text.into())
}

/// A status line: an icon that means something (check, alert, cross, a dashed circle for "not
/// run", a spinner while `busy`) and the words. Only the icon is toned: the words say the state on
/// their own.
pub(crate) fn status(tone: Tone, busy: bool, text: impl Into<SharedString>, cx: &App) -> Div {
    let p = Palette::global(cx);
    let mark = match (busy, tone) {
        (true, _) => Spinner::new().xsmall().color(p.nevoa).into_any_element(),
        (_, tone) => {
            let (icon, color) = match tone {
                Tone::Success => (Lucide::CircleCheck, p.ok),
                Tone::Warning => (Lucide::CircleAlert, p.ambar),
                Tone::Danger => (Lucide::CircleX, p.erro),
                _ => (Lucide::CircleDashed, p.nevoa),
            };
            Icon::new(icon)
                .with_size(px(13.))
                .text_color(color)
                .into_any_element()
        }
    };
    // The mark is as tall as one line of the text, so it stays beside the first when they wrap.
    let line = (fonts::ui(cx, 12.) * 1.618).round();
    let mark = gpui_kit::component::h_flex()
        .flex_none()
        .h(line)
        .debug_selector(|| "status-mark".into())
        .child(mark);
    gpui_kit::component::h_flex()
        .gap_1()
        .items_start()
        .text_size(fonts::ui(cx, 12.))
        .text_color(p.tinta_2)
        .child(mark)
        // It may shrink, so a long text wraps in the room there is.
        .child(div().min_w_0().child(text.into()))
}

/// The colour of an extension's monogram: `boreal`, then the five tile keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tile {
    Blue,
    Grey,
    Purple,
    Teal,
    Pink,
    Indigo,
}

impl Tile {
    pub(crate) fn color(self, cx: &App) -> Hsla {
        let p = Palette::global(cx);
        match self {
            Tile::Blue => p.boreal,
            Tile::Grey => p.tile_grey,
            Tile::Purple => p.tile_purple,
            Tile::Teal => p.tile_teal,
            Tile::Pink => p.tile_pink,
            Tile::Indigo => p.tile_indigo,
        }
    }
}

/// `text` with its `code` ranges in the `mono` family and `style`. gpui changes the family of
/// whole runs only, so the highlights cut each range into a run of its own.
pub(crate) fn code_text(
    text: impl Into<SharedString>,
    code: Vec<std::ops::Range<usize>>,
    mono: SharedString,
    style: HighlightStyle,
) -> StyledText {
    let families: Vec<_> = code.iter().map(|r| (r.clone(), mono.clone())).collect();
    StyledText::new(text)
        .with_highlights(code.into_iter().map(|r| (r, style)))
        .with_font_family_overrides(families)
}

/// `text` with each match of `query` (case-insensitive) marked: the accent at 22%.
pub(crate) fn marked(text: &str, query: &str, cx: &App) -> StyledText {
    let style = HighlightStyle {
        background_color: Some(Palette::global(cx).boreal.opacity(0.22)),
        ..Default::default()
    };
    StyledText::new(text.to_string()).with_highlights(matches(text, query).map(|r| (r, style)))
}

/// Byte ranges of `text` that equal `query` ignoring case. Only for text whose lowercase form
/// keeps its byte offsets (ASCII, or the same length), else nothing is marked.
pub(crate) fn matches(text: &str, query: &str) -> impl Iterator<Item = std::ops::Range<usize>> {
    let (lower, query) = (text.to_lowercase(), query.trim().to_lowercase());
    let ok = lower.len() == text.len() && !query.is_empty();
    let found: Vec<_> = match ok {
        true => lower
            .match_indices(&query)
            .map(|(i, m)| i..i + m.len())
            .collect(),
        false => Vec::new(),
    };
    found.into_iter()
}

/// One side of a segmented control, on its `vidro` track: 22 px high, the `chosen` one with
/// the `control.chosen` fill, a `borda_forte` hairline and semibold ink.
pub(crate) fn side<E: Styled>(el: E, chosen: bool, cx: &App) -> E {
    let p = Palette::global(cx);
    let el = el
        .h(px(H - 6.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS - 1.))
        .border_1()
        .text_size(fonts::ui(cx, 12.));
    match chosen {
        true => el
            .bg(p.control_chosen)
            .border_color(p.borda_forte)
            .text_color(p.tinta)
            .font_weight(FontWeight::SEMIBOLD),
        false => el
            .border_color(gpui_kit::transparent_black())
            .text_color(p.nevoa),
    }
}

/// A segmented control: a `vidro` track, one of its sides chosen (`side`).
/// `options` are (id, label, selected); the caller adds the click handlers.
pub(crate) fn segmented<const N: usize, L: Into<SharedString>>(
    options: [(&'static str, L, bool); N],
    on_pick: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    segment_track(options, on_pick, false, cx)
}

/// `segmented`, as wide as its container, the sides sharing it.
pub(crate) fn segmented_fill<const N: usize, L: Into<SharedString>>(
    options: [(&'static str, L, bool); N],
    on_pick: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    segment_track(options, on_pick, true, cx)
}

fn segment_track<const N: usize, L: Into<SharedString>>(
    options: [(&'static str, L, bool); N],
    on_pick: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    fill: bool,
    cx: &App,
) -> Div {
    let p = Palette::global(cx);
    let (track, ink, hover) = (p.vidro, p.tinta, cx.theme().list_hover);
    gpui_kit::component::h_flex()
        .when(fill, |el| el.w_full())
        .when(!fill, |el| el.flex_none())
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(RADIUS + 1.))
        .bg(track)
        .children(
            options
                .into_iter()
                .enumerate()
                .map(|(ix, (id, label, on))| {
                    let on_pick = on_pick.clone();
                    let label: SharedString = label.into();
                    side(div().id(id), on, cx)
                        .px_3()
                        .when(fill, |el| el.flex_1())
                        .cursor_pointer()
                        .aria_label(label.clone())
                        .test_support()
                        .when(!on, |el| el.hover(move |el| el.bg(hover).text_color(ink)))
                        .child(label)
                        .on_click(move |_, window, cx| on_pick(ix, window, cx))
                }),
        )
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        Context, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Render,
        StatefulInteractiveElement as _, Styled as _, TestAppContext, TestSupportExt as _,
        VisualTestContext, Window, div, point, px,
    };
    use wai_ext::panel::Tone;
    use wai_settings::{Settings, ThemeChoice, ThemeSettings};

    use crate::appearance::colors::{READABLE, contrast};
    use crate::aurora::{erro, hex, noite};
    use crate::{app, appearance};

    #[test]
    fn matches_ignore_case_and_find_every_hit() {
        let hits: Vec<_> = super::matches("Fonts and fonts", " FONT").collect();
        assert_eq!(hits, [0..4, 10..14]);
        assert_eq!(super::matches("abc", "").count(), 0);
    }

    #[gpui_kit::test]
    fn tint_mixes_the_tone(cx: &mut TestAppContext) {
        cx.update(|cx| {
            app::init(&Default::default(), cx);
            let (fill, text, border) = super::tint(Tone::Danger, cx);
            assert_eq!(hex(text), hex(erro(cx)));
            assert_eq!(hex(fill), hex(noite(cx).blend(erro(cx).opacity(0.15))));
            assert_eq!(fill.a, 1.);
            assert!((border.a - 0.38).abs() < 0.01);
        });
    }

    /// A changed file's line, wide to narrow: the folder gives way from its start, then drops out
    /// whole instead of showing a few letters; the name goes on to the last.
    #[gpui_kit::test]
    fn a_files_folder_gives_way_then_drops_out(cx: &mut TestAppContext) {
        struct Line(f32, &'static str);
        impl Render for Line {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let ids = ["name", "folder"].map(Into::into);
                let line = super::file_line(ids, "zed.rs", self.1, px(20.), px(12.), cx);
                div()
                    .flex()
                    .w(px(self.0))
                    .child(line.id("line").test_support())
            }
        }
        cx.update(|cx| app::init(&Default::default(), cx));
        let (view, cx) = cx.add_window_view(|_, _| Line(400., "crates/wai/src/theme"));
        let mut at = |width: f32, folder: &'static str| {
            view.update(cx, |line, cx| {
                *line = Line(width, folder);
                cx.notify();
            });
            cx.update(|window, cx| {
                window.render_frame(cx);
                ["line", "name", "folder"].map(|id| window.find(id).bounds())
            })
        };
        let deep = "crates/wai/src/theme";
        let [_, name, whole] = at(400., deep);
        assert!(
            whole.left() > name.right() && whole.size.width > px(80.),
            "{whole:?}"
        );

        let [line, same, folder] = at(f32::from(name.size.width) + 60., deep);
        assert_eq!(same.size.width, name.size.width, "the name keeps its width");
        assert!(folder.right() <= line.right() && folder.top() < line.bottom());
        assert!(folder.size.width < whole.size.width, "{folder:?} gave way");

        let [line, same, folder] = at(f32::from(name.size.width) + 30., deep);
        assert_eq!(same.size.width, name.size.width, "the name keeps its width");
        assert!(
            folder.top() >= line.bottom(),
            "{folder:?} is out of {line:?}"
        );

        // A short folder still fits there, whole.
        let [line, _, folder] = at(f32::from(name.size.width) + 30., "src");
        assert!(folder.right() <= line.right() && folder.top() < line.bottom());

        let [line, cut, _] = at(20., deep);
        assert_eq!(
            cut.size.width, line.size.width,
            "a longer name is cut to the line"
        );
    }

    /// The mark of a status line stays beside its first line when the text wraps.
    #[gpui_kit::test]
    fn status_mark_stays_on_the_first_line(cx: &mut TestAppContext) {
        struct Narrow;
        impl Render for Narrow {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let text = "Pending approval. Start Claude in this project to approve";
                let status = super::status(Tone::Warning, false, text, cx);
                div()
                    .w(px(140.))
                    .child(status.debug_selector(|| "status".into()))
            }
        }
        cx.update(|cx| app::init(&Default::default(), cx));
        let (_, cx) = cx.add_window_view(|_, _| Narrow);
        cx.run_until_parked();
        let (all, mark) = (
            cx.debug_bounds("status").unwrap(),
            cx.debug_bounds("status-mark").unwrap(),
        );
        assert_eq!(mark.top(), all.top());
        assert!(all.size.height >= mark.size.height * 2., "{all:?} {mark:?}");
    }

    /// A long tooltip wraps and stays in the window; a short one is as wide as its words.
    #[gpui_kit::test]
    fn tooltips_wrap(cx: &mut TestAppContext) {
        struct Tips;
        impl Render for Tips {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let spot = |id: &'static str, text: &str| {
                    div().id(id).size(px(40.)).tooltip(super::tip(text))
                };
                let long = "word ".repeat(100);
                (div().size_full())
                    .child(spot("long", &long))
                    .child(spot("short", "word"))
            }
        }
        cx.update(|cx| app::init(&Default::default(), cx));
        let (_, cx) = cx.add_window_view(|_, _| Tips);
        let tip = |y: f32, cx: &mut VisualTestContext| {
            cx.simulate_mouse_move(point(px(20.), px(y)), None, Modifiers::none());
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            cx.debug_bounds("tip").expect("the tooltip")
        };
        let long = tip(20., cx);
        assert!(long.size.width <= px(400.), "{long:?}");
        assert!(long.size.height > px(60.), "{long:?}");
        let window = cx.update(|window, _| window.viewport_size());
        assert!(long.right() <= window.width, "{long:?}");
        let short = tip(60., cx);
        assert!(short.size.width < px(80.), "{short:?}");
    }

    /// Every tone's words read on its tint and the tint shows, on the sheet, the frame and a
    /// selected row, in the themes wai ships and in an imported one.
    #[gpui_kit::test]
    fn tint_reads_in_every_theme(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("themes")).unwrap();
        let theme = |name, mode, back, ink| {
            serde_json::json!({"name": name, "appearance": mode, "style": {
                "background": back, "text": ink, "text.muted": "#808080",
                "warning": "#ffff00", "error": "#ff8080", "success": "#80ff80",
            }})
        };
        let themes = [
            theme("Faint Dark", "dark", "#303030", "#d0d0d0"),
            theme("Faint Light", "light", "#f0f0f0", "#404040"),
        ];
        let file = serde_json::json!({"name": "Faint", "author": "a", "themes": themes});
        std::fs::write(dir.path().join("themes/faint.json"), file.to_string()).unwrap();
        for (light, dark) in [
            ("wai Titanium Light", "wai Titanium"),
            ("wai Aurora Light", "wai Aurora"),
            ("Faint Light", "Faint Dark"),
        ] {
            for mode in [ThemeChoice::Light, ThemeChoice::Dark] {
                let theme = ThemeSettings {
                    mode,
                    light: Some(light.into()),
                    dark: Some(dark.into()),
                    ..Default::default()
                };
                let settings = Settings {
                    theme,
                    ..Default::default()
                };
                cx.update(|cx| {
                    app::init(&settings, cx);
                    let notices = appearance::apply(&settings, Some(dir.path()), &[], None, cx);
                    assert!(notices.is_empty(), "{notices:?}");
                    for tone in [
                        Tone::Neutral,
                        Tone::Info,
                        Tone::Success,
                        Tone::Warning,
                        Tone::Danger,
                    ] {
                        let (fill, text, _) = super::tint(tone, cx);
                        for under in super::grounds(cx) {
                            let seen = under.blend(fill);
                            let ratio = contrast(text, seen);
                            assert!(ratio >= READABLE, "{light}, {mode:?}, {tone:?}: {ratio}");
                            assert_ne!(hex(seen), hex(under), "{light}, {mode:?}, {tone:?}");
                        }
                    }
                });
            }
        }
    }
}
