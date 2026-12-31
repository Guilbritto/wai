//! The Extensions page: the list on the left, the selected extension's page on the right.

use std::path::{Component, Path, PathBuf};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::{MarkdownNode, MarkdownParseContext, TextView, markdown_ast};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_account::extensions::{FROM_OTHER_COMPUTERS, NOT_LISTED, Offer};
use wai_ext::icon::MAX_ICON_BYTES;
use wai_ext::index::Listing;
use wai_ext::panel::{Tone, clamp};
use wai_ext::{ExtId, Installed, Manifest};

use super::{
    Available, DESCRIPTION_CHARS, DetailTab, ExtensionsView, InstallPlugin, LIMITATION, ListTab,
    NAME_CHARS, PLUGINS_SHOWN, ToggleRail, permission_icon, permission_text, plugin_install,
};
use crate::app::ToggleSidebar;
use crate::appearance::colors::Palette;
use crate::appearance::fonts;
use crate::aurora;
use crate::campo::menu::Menu as _;
use crate::campo::{self, Tile};
use crate::claude_plugins;
use crate::ext_host::ExtStatus;
use crate::marketplace::Entry;
use crate::nav;

/// What a row says under an installed extension's name.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum RowStatus {
    Running,
    Starting,
    Enabled,
    Crashed(String),
    Failed(String),
    Disabled,
}

impl RowStatus {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Starting => "Starting",
            Self::Enabled => "Enabled",
            Self::Crashed(_) => "Crashed",
            Self::Failed(_) => "Failed",
            Self::Disabled => "Disabled",
        }
    }
}

pub(super) fn row_status(enabled: bool, status: Option<&ExtStatus>) -> RowStatus {
    match status {
        _ if !enabled => RowStatus::Disabled,
        None => RowStatus::Enabled,
        Some(ExtStatus::Ready) => RowStatus::Running,
        Some(ExtStatus::Starting) => RowStatus::Starting,
        Some(ExtStatus::Crashed(tail)) => RowStatus::Crashed(tail.clone()),
        Some(ExtStatus::Failed(error)) => RowStatus::Failed(error.clone()),
    }
}

pub(super) fn listing_for<'a>(id: &ExtId, entries: &'a [Entry]) -> Option<&'a Entry> {
    entries.iter().find(|e| e.listing.id == *id)
}

/// The listing to update `ext` to: same id, a package for this platform, another version.
pub(super) fn listed_update<'a>(ext: &Installed, entries: &'a [Entry]) -> Option<&'a Listing> {
    let listing = &listing_for(&ext.manifest.id, entries)?.listing;
    (listing.package().is_some() && listing.version != ext.manifest.version).then_some(listing)
}

/// The manifest's contributions by kind, only the kinds it has.
pub(super) fn features(m: &Manifest) -> Vec<(&'static str, Vec<String>)> {
    fn names<T>(list: &[T], name: impl Fn(&T) -> &str) -> Vec<String> {
        list.iter().map(|t| clamp(name(t), NAME_CHARS)).collect()
    }
    let c = &m.contributes;
    [
        ("Panels", names(&c.panels, |p| &p.title)),
        ("Bar items", names(&c.items, |i| &i.title)),
        ("Commands", names(&c.commands, |c| &c.title)),
        ("Agents", names(&c.agents, |a| &a.name)),
        ("MCP servers", names(&c.mcp_servers, |s| &s.name)),
        ("Templates", names(&c.templates, |t| &t.name)),
        ("Themes", names(&c.themes, |t| t)),
    ]
    .into_iter()
    .filter(|(_, names)| !names.is_empty())
    .collect()
}

/// A GitHub repository's releases page.
pub(super) fn releases_url(repository: &str) -> Option<String> {
    let repo = repository.trim_end_matches('/');
    let path = repo.strip_prefix("https://github.com/")?;
    let (owner, name) = path.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .then(|| format!("{repo}/releases"))
}

/// `url` as a reader needs it: without its scheme, `www.` and last slash.
pub(super) fn short_url(url: &str) -> &str {
    let url = url.strip_prefix("https://").unwrap_or(url);
    (url.strip_prefix("www.").unwrap_or(url)).trim_end_matches('/')
}

/// The monogram's color, picked from the id: one of six.
pub(super) fn tint(id: &str) -> usize {
    id.bytes().map(usize::from).sum::<usize>() % 6
}

/// The search: any field contains the query, ignoring case.
pub(super) fn matches(query: &str, fields: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || fields.iter().any(|f| f.to_lowercase().contains(&query))
}

pub(super) fn platform_label(key: &str) -> String {
    let (os, arch) = key.split_once('-').unwrap_or((key, ""));
    let os = match os {
        "darwin" => "macOS",
        "linux" => "Linux",
        "windows" => "Windows",
        "any" => "Any",
        other => other,
    };
    format!("{os} {arch}").trim_end().to_string()
}

/// The detail's subject: an installed extension, with its store index, or a listing.
enum Subject<'a> {
    Installed(usize, &'a Installed),
    Listed(&'a Entry),
}

/// The list on screen and the rows its search leaves, each with its store or index position.
struct Rows<'a> {
    on: ListTab,
    installed: Vec<(usize, &'a Installed)>,
    /// From the user's other computers; under Installed.
    offers: Vec<Offer>,
    listed: Vec<(usize, &'a Entry)>,
}

impl Rows<'_> {
    /// The ids in the list on screen, an installed one first.
    fn ids(&self) -> Vec<ExtId> {
        let offers = (self.offers.iter()).filter_map(|o| ExtId::new(&o.id).ok());
        match self.on {
            ListTab::Installed => (self.installed.iter())
                .map(|(_, ext)| ext.manifest.id.clone())
                .chain(offers)
                .collect(),
            ListTab::Available => (self.listed.iter())
                .map(|(_, entry)| entry.listing.id.clone())
                .collect(),
        }
    }
}

/// The list's width beside an extension's page, and the least that page takes. A stage with no
/// room for both shows one of them.
const LIST: f32 = 340.;
const DETAIL: f32 = 400.;

/// The least the hero's tile and words take: with less, its buttons go under them.
const HERO: f32 = 300.;

/// Said of a listing with no package for this system.
const NO_PACKAGE: &str = "Not available for this platform";

/// The page's width from which its facts are two to a row.
const TWO_FACTS: f32 = 550.;

/// A found requirement's path, as much as shows.
const PATH_CHARS: usize = 80;

/// The tile colours a monogram picks from, by `tint`. No state colour is among them.
const TILES: [Tile; 6] = [
    Tile::Purple,
    Tile::Teal,
    Tile::Indigo,
    Tile::Blue,
    Tile::Pink,
    Tile::Grey,
];

/// The extension's icon image, else a rounded square in its tile colour with its panel's icon,
/// else its initial.
fn monogram(
    id: &ExtId,
    name: &str,
    icon: Option<Lucide>,
    image: Option<ImageSource>,
    size: f32,
    cx: &App,
) -> Div {
    let ink = Palette::global(cx).noite;
    let color = TILES[tint(id.as_str())].color(cx);
    let radius = px(if size > 40. { 14. } else { 8. });
    let letter = (name.chars().find(|c| c.is_alphanumeric()))
        .map_or("?".into(), |c| c.to_uppercase().to_string());
    let text = fonts::ui(cx, size * 0.45);
    let tile = move || {
        let tile = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(size))
            .rounded(radius)
            .bg(color)
            .text_color(ink);
        match icon {
            Some(icon) => tile.child(Icon::new(icon).with_size(px(size * 0.55)).text_color(ink)),
            None => tile
                .text_size(text)
                .font_weight(FontWeight::SEMIBOLD)
                .child(letter.clone()),
        }
    };
    match image {
        Some(image) => div().flex_none().size(px(size)).child(
            img(image)
                .size(px(size))
                .rounded(radius)
                .debug_selector(|| format!("ext-icon: {}", id.as_str()))
                .with_fallback(move || tile().into_any_element()),
        ),
        None => tile(),
    }
}

/// The extension's icon file when it can be drawn: a regular file (not a symlink) within
/// `MAX_ICON_BYTES` that starts like a PNG. Reads 24 bytes, not the file.
pub(super) fn installed_icon(ext: &Installed) -> Option<PathBuf> {
    use std::io::Read as _;
    let path = ext.dir.join(ext.manifest.icon.as_ref()?);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_ICON_BYTES as u64 {
        return None;
    }
    let mut head = [0u8; 24];
    std::fs::File::open(&path)
        .ok()?
        .read_exact(&mut head)
        .ok()?;
    // png_size also wants the file's length; the first 24 bytes are all it reads.
    (head.starts_with(b"\x89PNG\r\n\x1a\n") && &head[12..16] == b"IHDR").then_some(path)
}

/// A larger README is not shown.
const MAX_README_BYTES: u64 = 256 * 1024;

/// What the extension's README.md adds to the top of the page (`readme_body`), when it is a
/// regular file (not a symlink) within `MAX_README_BYTES`.
// ponytail: read on every render, like the icon and requirements; cache if the page gets heavy.
fn installed_readme(ext: &Installed) -> Option<String> {
    let path = ext.dir.join("README.md");
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_README_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let description = ext.manifest.description.as_deref().unwrap_or_default();
    Some(readme_body(&text, description).to_string())
}

/// The README after what the hero already shows: its leading `# ` title, then a first paragraph
/// that is only the `description`.
fn readme_body<'a>(text: &'a str, description: &str) -> &'a str {
    let text = text.trim_start();
    let body = match text.strip_prefix("# ") {
        Some(title) => title.split_once('\n').map_or("", |(_, body)| body),
        None => text,
    };
    let start = body.trim_start();
    let end = (["\n\n", "\n\r\n"].iter())
        .filter_map(|gap| start.find(gap))
        .min();
    let (first, rest) = start.split_at(end.unwrap_or(start.len()));
    // However it is wrapped, with or without its last period.
    let words = |s: &str| {
        let words: Vec<_> = s.trim().trim_end_matches('.').split_whitespace().collect();
        words.join(" ")
    };
    match !first.is_empty() && words(first) == words(description) {
        true => rest,
        false => body,
    }
}

/// A README image inside the extension's folder: a relative path without `..`. A URL or an
/// absolute path is not loaded, so a README never makes wai fetch or read anything else.
fn readme_image(dir: &Path, uri: &str) -> Option<PathBuf> {
    let rel = Path::new(uri);
    let inside = (rel.components()).all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    (!uri.is_empty() && !uri.contains(':') && inside).then(|| dir.join(rel))
}

/// The tallest a README picture is drawn.
const PICTURE_HEIGHT: f32 = 360.;

/// An image of a README: its file (`None` when it is not there, or no image), its pixels when the
/// file says them (an SVG does not), its alt text.
struct Picture {
    path: Option<PathBuf>,
    pixels: Option<(u32, u32)>,
    alt: SharedString,
}

/// A paragraph of images alone, drawn by `pictures`: TextView gives each of their pixels a whole
/// point, twice their size on a Retina screen. `None` leaves the block to TextView.
fn picture_block(
    dir: &Path,
    node: &markdown_ast::Node,
    cx: &MarkdownParseContext,
) -> Option<MarkdownNode> {
    use markdown_ast::Node;
    let Node::Paragraph(paragraph) = node else {
        return None;
    };
    let mut pictures = Vec::new();
    for child in &paragraph.children {
        match child {
            Node::Image(image) => {
                let path = readme_image(dir, &image.url)?;
                let pixels = image::image_dimensions(&path).ok();
                let svg = path.extension().is_some_and(|e| e == "svg") && path.is_file();
                pictures.push(Picture {
                    path: (pixels.is_some() || svg).then_some(path),
                    pixels,
                    alt: image.alt.clone().into(),
                });
            }
            Node::Text(text) if text.value.trim().is_empty() => {}
            Node::Break(_) => {}
            _ => return None,
        }
    }
    let alt: Vec<_> = pictures.iter().map(|p| p.alt.to_string()).collect();
    let source = cx.node_source(node).unwrap_or_default().to_string();
    (!pictures.is_empty()).then(|| {
        MarkdownNode::new("ext-pictures", pictures)
            .text(alt.join("\n"))
            .markdown(source)
    })
}

/// How large a picture is drawn: at most its own pixels on this screen, and `PICTURE_HEIGHT`.
fn picture_size((w, h): (u32, u32), scale: f32) -> (f32, f32) {
    let (w, h) = (w.max(1) as f32 / scale, h.max(1) as f32 / scale);
    let fit = (PICTURE_HEIGHT / h).min(1.);
    (w * fit, h * fit)
}

/// `picture_block`'s images, each with a hairline, so a screenshot does not pass for controls. One
/// that cannot be drawn is its alt text.
fn pictures(node: &MarkdownNode, window: &Window, cx: &App) -> Stateful<Div> {
    let (scale, line) = (window.scale_factor(), Palette::global(cx).borda);
    let all = node.data::<Vec<Picture>>().into_iter().flatten();
    // Each paragraph numbers its images from 0.
    let at = node.source_range().map_or(0, |r| r.start);
    h_flex()
        .id(("ext-pictures", at))
        .flex_wrap()
        .items_start()
        .gap_2()
        .children(all.enumerate().map(|(ix, picture)| {
            // With an id, a GIF plays.
            let image = (picture.path.clone()).map(|p| img(p).id("image").rounded(px(8.)));
            let frame = div().absolute().inset_0().rounded(px(8.)).border_1();
            let area = match (image, picture.pixels) {
                (Some(image), Some(pixels)) => {
                    let (w, h) = picture_size(pixels, scale);
                    let image = image.absolute().inset_0().size_full();
                    div().w(px(w)).aspect_ratio(w / h).child(image)
                }
                (Some(image), None) => div().child(image.max_w_full().max_h(px(PICTURE_HEIGHT))),
                (None, _) => (div().text_color(aurora::nevoa(cx))).child(picture.alt.clone()),
            };
            area.id(("ext-picture", ix))
                .role(Role::Image)
                .aria_label(picture.alt.clone())
                .test_support()
                .relative()
                .max_w_full()
                .when(picture.path.is_some(), |el| {
                    el.child(frame.border_color(line))
                })
        }))
}

/// The README as Markdown, its images from the extension's folder; links open only on the web.
fn readme_view(ext: &Installed, text: String) -> TextView {
    let (dir, folder) = (ext.dir.clone(), ext.dir.clone());
    TextView::markdown(
        SharedString::from(format!("ext-readme: {}", ext.manifest.id.as_str())),
        text,
    )
    .text_sm()
    .image_source(move |uri| ImageSource::from(readme_image(&dir, uri).unwrap_or_default()))
    .markdown_block_parser(move |node, cx| picture_block(&folder, node, cx))
    .markdown_block_renderer("ext-pictures", |node, window, cx| {
        pictures(node, window, cx)
    })
    .on_link_click(|url, _, _, cx| {
        if wai_ext::panel::web_url(url) {
            cx.open_url(url);
        }
    })
}

/// The icon of the extension's first panel, when it is a bundled Lucide one.
fn panel_icon(m: &Manifest) -> Option<Lucide> {
    (m.contributes.panels.iter())
        .find_map(|p| p.icon.as_deref())
        .and_then(crate::ext_panel::lucide)
}

/// Its state in a word and a glyph: green check, red cross, a pause, a dashed circle.
fn status_line(status: &RowStatus, cx: &App) -> Div {
    let p = Palette::global(cx);
    let mark = match status {
        RowStatus::Starting => Spinner::new().xsmall().color(p.nevoa).into_any_element(),
        status => {
            let (icon, color) = match status {
                RowStatus::Running => (Lucide::CircleCheck, p.ok),
                RowStatus::Crashed(_) | RowStatus::Failed(_) => (Lucide::CircleX, p.erro),
                RowStatus::Disabled => (Lucide::CirclePause, p.nevoa),
                _ => (Lucide::CircleDashed, p.nevoa),
            };
            Icon::new(icon)
                .with_size(px(12.))
                .text_color(color)
                .into_any_element()
        }
    };
    h_flex()
        .flex_none()
        .gap(px(4.))
        .items_center()
        .text_size(fonts::ui(cx, 12.))
        .text_color(p.tinta_2)
        .child(mark)
        .child(status.label())
}

/// A small label over a group: Panels, About.
fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(fonts::ui(cx, 12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A group of rows on a `noite_2` card with a hairline between them; each row is named
/// `<prefix>: <text>` for tests, and may lead with a tile icon.
fn card(prefix: &'static str, lines: Vec<(Option<Lucide>, String)>, cx: &App) -> Div {
    let p = Palette::global(cx);
    let (border, fill, ink) = (p.borda, p.vidro, p.tinta_2);
    v_flex()
        .rounded(px(10.))
        .border_1()
        .border_color(border)
        .bg(p.noite_2)
        .overflow_hidden()
        .text_sm()
        .children(lines.into_iter().enumerate().map(|(n, (icon, line))| {
            let selector = format!("{prefix}: {line}");
            h_flex()
                .gap_3()
                .items_center()
                .px_3()
                .py_2()
                .when(n > 0, |el| el.border_t_1().border_color(border))
                .debug_selector(move || selector)
                .children(icon.map(|icon| {
                    h_flex()
                        .flex_none()
                        .size(px(24.))
                        .justify_center()
                        .rounded(px(6.))
                        .bg(fill)
                        .child(Icon::new(icon).with_size(px(14.)).text_color(ink))
                }))
                .child(div().flex_1().min_w_0().child(line))
        }))
}

fn features_tab(ext: &Installed, cx: &App) -> Div {
    let kinds = features(&ext.manifest);
    if kinds.is_empty() {
        return (div().text_sm().text_color(cx.theme().muted_foreground))
            .child("This extension adds no panels, commands, agents, MCP servers or themes.");
    }
    v_flex()
        .gap_4()
        .children(kinds.into_iter().map(|(kind, names)| {
            (v_flex().gap_2()).child(heading(kind, cx)).child(card(
                "ext-feature",
                names.into_iter().map(|n| (None, n)).collect(),
                cx,
            ))
        }))
}

fn permissions_tab(ext: &Installed, cx: &App) -> Div {
    let selector = format!("ext-permission: {LIMITATION}");
    let lines = match ext.granted.is_empty() {
        true => vec![(None, "No permissions".to_string())],
        false => (ext.granted.iter())
            .map(|p| (Some(permission_icon(p)), permission_text(p)))
            .collect(),
    };
    let p = Palette::global(cx);
    v_flex()
        .gap_2()
        .child(card("ext-permission", lines, cx))
        .child(
            h_flex()
                .gap_2()
                .items_start()
                .text_size(fonts::ui(cx, 12.))
                .text_color(p.tinta_2)
                .debug_selector(move || selector)
                .child(
                    div()
                        .debug_selector(|| "ext-limitation-mark".into())
                        .flex_none()
                        .mt(px(3.)) // centred on the first line
                        .child(
                            Icon::new(Lucide::TriangleAlert)
                                .with_size(px(13.))
                                .text_color(campo::tone_color(Tone::Warning, cx)),
                        ),
                )
                .child(div().flex_1().min_w_0().child(LIMITATION)),
        )
}

/// A key and its value, in one cell of the details grid.
fn pair(label: &'static str, value: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_3()
        .items_center()
        .text_sm()
        .child(
            div()
                .w(px(88.))
                .flex_none()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().flex_1().min_w_0().truncate().child(value))
}

fn mono(text: String, cx: &App) -> Div {
    (div().min_w_0().truncate().text_xs())
        .font_family(fonts::editor_family(cx))
        .child(text)
}

/// A web address, shortened, as a link that opens it in the browser.
fn link(id: &'static str, url: String, cx: &App) -> Div {
    let short = clamp(short_url(&url), NAME_CHARS);
    h_flex().child(
        h_flex()
            .id(id)
            .role(Role::Link)
            .aria_label(short.clone())
            .test_support()
            .min_w_0()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .text_color(aurora::ceu(cx))
            .child(div().min_w_0().truncate().child(short))
            .child(
                Icon::new(Lucide::ExternalLink)
                    .flex_none()
                    .with_size(px(11.)),
            )
            .on_click(move |_, _, cx| cx.open_url(&url)),
    )
}

fn muted(text: &'static str, cx: &App) -> Div {
    (div().px_3().py_2().text_sm())
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Where a listing came from: the user's index, or the official one.
fn index_label(entry: &Entry) -> String {
    (entry.from.as_deref()).map_or("Official index".into(), |from| clamp(from, NAME_CHARS))
}

impl ExtensionsView {
    /// The list as the window's left column (`list_left`).
    pub(crate) fn side(&self, window: &Window, cx: &Context<Self>) -> Div {
        let installed = self.store.list();
        let rows = self.rows(&installed, cx);
        let current = self.current(rows.ids());
        self.list_pane(&rows, installed.is_empty(), current.as_ref(), window, cx)
    }

    /// `width`: the stage's. The current one's page; while the left column is folded, the list
    /// with that page beside it; with no room for both, the list alone, then the page of the one the user picks, with a way back.
    pub(super) fn page(
        &self,
        width: Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let installed = self.store.list();
        let rows = self.rows(&installed, cx);
        let current = self.current(rows.ids());
        let current = current.as_ref();
        let list = |current| self.list_pane(&rows, installed.is_empty(), current, window, cx);
        let stage = h_flex()
            .id("extensions")
            .size_full()
            .items_stretch()
            .debug_selector(|| "extensions-page".into());
        // The list stands left of the sheet.
        if self.list_left {
            return stage.child(self.detail(&installed, &rows.offers, current, width, cx));
        }
        if width >= px(LIST + DETAIL) {
            let list = list(current).w(px(LIST)).flex_none().border_r_1();
            return stage
                .child(list.border_color(cx.theme().border))
                .child(self.detail(&installed, &rows.offers, current, width - px(LIST), cx));
        }
        match current.filter(|id| self.selected.as_ref() == Some(*id)) {
            // No row is marked: no page beside the list is of one.
            None => stage.child(list(None).flex_1().min_w_0()),
            picked => stage.child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.back(cx))
                    .child(self.detail(&installed, &rows.offers, picked, width, cx))
                    .children(self.preparing(cx)),
            ),
        }
    }

    /// While a package downloads: under the list, or under the page that shows alone.
    fn preparing(&self, cx: &Context<Self>) -> Option<Div> {
        self.staging.as_ref()?;
        let color = cx.theme().muted_foreground;
        Some(
            h_flex()
                .debug_selector(|| "ext-preparing".into())
                .flex_none()
                .px_4()
                .py_2()
                .gap_2()
                .items_center()
                .text_size(fonts::ui(cx, 12.))
                .text_color(color)
                .child(Spinner::new().xsmall().color(color))
                .child("Preparing…"),
        )
    }

    /// Over an extension's page that shows alone: back to the list.
    fn back(&self, cx: &Context<Self>) -> Div {
        let back = Button::new("ext-back")
            .icon(Lucide::ChevronLeft)
            .label("All extensions");
        h_flex()
            .flex_none()
            .px_6()
            .pt_4()
            .child(
                campo::button(back, cx).on_click(cx.listener(|this, _, _, cx| {
                    this.selected = None;
                    cx.notify();
                })),
            )
    }

    /// The list on screen, and what the search leaves of each.
    fn rows<'a>(&'a self, installed: &'a [Installed], cx: &App) -> Rows<'a> {
        let query = self.search.read(cx).value();
        let found = |name: &str, id: &str, description: Option<&str>| {
            matches(&query, &[name, id, description.unwrap_or_default()])
        };
        let is_installed = |id: &ExtId| installed.iter().any(|i| i.manifest.id == *id);
        let mut offers = self.offers(installed, cx);
        let on = self.shown_list(installed, &offers);
        offers.retain(|offer| {
            let listing = (self.entries().iter())
                .map(|e| &e.listing)
                .find(|l| l.id.as_str() == offer.id);
            let name = listing.map_or(offer.id.as_str(), |l| l.name.as_str());
            found(
                name,
                &offer.id,
                listing.and_then(|l| l.description.as_deref()),
            )
        });
        Rows {
            on,
            offers,
            installed: (installed.iter().enumerate())
                .filter(|(_, ext)| {
                    let m = &ext.manifest;
                    found(&m.name, m.id.as_str(), m.description.as_deref())
                })
                .collect(),
            listed: (self.entries().iter().enumerate())
                .filter(|(_, e)| !is_installed(&e.listing.id))
                .filter(|(_, e)| {
                    let l = &e.listing;
                    found(&l.name, l.id.as_str(), l.description.as_deref())
                })
                .collect(),
        }
    }

    fn select(&mut self, id: ExtId, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.tab = DetailTab::Details;
        cx.notify();
    }

    /// `none`: nothing is installed.
    fn list_pane(
        &self,
        rows: &Rows,
        none: bool,
        current: Option<&ExtId>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let listings = match &self.available {
            Available::Loaded(listings) => Some(listings),
            _ => None,
        };
        let searching = !self.search.read(cx).value().trim().is_empty();
        let no_match = |section: &'static str| {
            muted("No extensions match", cx)
                .debug_selector(move || format!("ext-no-match: {section}"))
        };
        let this = cx.weak_entity();
        let more = campo::icon(Button::new("ext-more"))
            .icon(Lucide::Ellipsis)
            .tooltip("More actions")
            .dropdown_menu(move |menu, _, _| {
                let (folder, git, index) = (this.clone(), this.clone(), this.clone());
                (menu.dressed())
                    .row(PopupMenuItem::new("Install from folder…").on_click(
                        move |_, window, cx| {
                            folder
                                .update(cx, |this, cx| this.pick_folder(window, cx))
                                .ok();
                        },
                    ))
                    .row(PopupMenuItem::new("Install from git URL…").on_click(
                        move |_, window, cx| {
                            git.update(cx, |this, cx| this.install_url_dialog(window, cx))
                                .ok();
                        },
                    ))
                    .row(
                        PopupMenuItem::new("Add index…").on_click(move |_, window, cx| {
                            index
                                .update(cx, |this, cx| this.add_index_dialog(window, cx))
                                .ok();
                        }),
                    )
            });
        let on = rows.on;
        let counts = [
            Some(rows.installed.len()),
            listings.map(|_| rows.listed.len()),
        ];
        let label = |name: &str, n: Option<usize>| match n {
            Some(n) => format!("{name} {n}"),
            None => name.to_string(),
        };
        let picker = {
            let this = cx.weak_entity();
            campo::segmented_fill(
                [
                    (
                        "ext-list-installed",
                        label("Installed", counts[0]),
                        on == ListTab::Installed,
                    ),
                    (
                        "ext-list-available",
                        label("Available", counts[1]),
                        on == ListTab::Available,
                    ),
                ],
                move |ix, _, cx| {
                    let tab = [ListTab::Installed, ListTab::Available][ix];
                    this.update(cx, |this, cx| {
                        this.list = Some(tab);
                        cx.notify();
                    })
                    .ok();
                },
                cx,
            )
        };
        let body = match on {
            ListTab::Installed => v_flex()
                .when(!rows.offers.is_empty(), |el| {
                    el.child(self.offers_section(&rows.offers, current, cx))
                })
                .when(none, |el| el.child(muted("No extensions installed", cx)))
                .when(
                    searching && !none && rows.installed.is_empty() && rows.offers.is_empty(),
                    |el| el.child(no_match("installed")),
                )
                .children(rows.installed.iter().map(|(ix, ext)| {
                    let selected = current == Some(&ext.manifest.id);
                    self.installed_row(*ix, ext, selected, cx)
                })),
            ListTab::Available => {
                let errors = listings.map_or(&[][..], |l| &l.errors[..]);
                let (fill, words, _) = campo::tint(Tone::Warning, cx);
                v_flex()
                    .children(errors.iter().enumerate().map(|(ix, error)| {
                        let error = clamp(error, DESCRIPTION_CHARS);
                        h_flex()
                            .id(("ext-index-error", ix))
                            .aria_label(error.clone())
                            .test_support()
                            .mx_1()
                            .mb_1()
                            .px_3()
                            .py_2()
                            .gap_2()
                            .items_start()
                            .rounded(px(8.))
                            .bg(fill)
                            .text_size(fonts::ui(cx, 12.))
                            .text_color(words)
                            .child(
                                Icon::new(Lucide::TriangleAlert)
                                    .flex_none()
                                    .mt(px(3.))
                                    .with_size(px(13.)),
                            )
                            .child(div().flex_1().min_w_0().child(error))
                    }))
                    .when(listings.is_none(), |el| {
                        el.child(muted("Loading extensions…", cx))
                    })
                    .when(listings.is_some_and(|l| l.entries.is_empty()), |el| {
                        el.child(muted("No extensions listed", cx))
                    })
                    .when(listings.is_some_and(|l| !l.entries.is_empty()), |el| {
                        el.when(searching && rows.listed.is_empty(), |el| {
                            el.child(no_match("available"))
                        })
                    })
                    .children(rows.listed.iter().map(|(ix, entry)| {
                        let selected = current == Some(&entry.listing.id);
                        self.listing_row(*ix, entry, selected, cx)
                    }))
            }
        };
        let left = self.list_left;
        let hide = left.then(|| {
            let label = campo::keys("Hide sidebar (⌘B)", "Hide sidebar (Ctrl+B)");
            campo::bar_button("ext-nav-hide", Lucide::PanelLeft, label, 28., false, cx)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx))
                .test_support()
        });
        let (sides, top) = match left {
            true => (px(10.), px(5.)),
            false => (px(16.), px(16.)),
        };
        v_flex()
            .min_h_0()
            .child(
                v_flex()
                    .px(sides)
                    .pt(top)
                    .pb_2()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(
                                campo::search_field(Lucide::Search, &self.search, window, cx)
                                    .debug_selector(|| "ext-search".into())
                                    .flex_1()
                                    .min_w_0(),
                            )
                            .child(
                                campo::icon(Button::new("ext-refresh"))
                                    .icon(Lucide::RefreshCw)
                                    .tooltip("Refresh")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(more)
                            .children(hide),
                    )
                    .child(picker),
            )
            .child(
                div()
                    .id("ext-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.list_scroll)
                    .px_2()
                    .pb_3()
                    .child(body),
            )
            // Under the rows, so none moves while a package downloads.
            .children(self.preparing(cx))
    }

    /// Tile, name and one line under it (its description, or `under`), then what is at the right.
    fn row(
        &self,
        id: ElementId,
        selected: bool,
        (ext, name, description, icon, image): (
            &ExtId,
            &str,
            Option<&str>,
            Option<Lucide>,
            Option<ImageSource>,
        ),
        under: Option<AnyElement>,
        trail: Div,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let under = under.unwrap_or_else(|| {
            div()
                .truncate()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(clamp(description.unwrap_or_default(), DESCRIPTION_CHARS))
                .into_any_element()
        });
        let select = ext.clone();
        aurora::tab(selected, cx)
            .id(id)
            .w_full()
            .min_h(px(52.))
            .gap_3()
            .px_2()
            .py_1()
            .rounded(px(10.))
            .items_center()
            .child(monogram(ext, name, icon, image, 32., cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(clamp(name, NAME_CHARS)),
                    )
                    .child(under),
            )
            .child(trail)
            .on_click(cx.listener(move |this, _, _, cx| this.select(select.clone(), cx)))
            .test_support()
    }

    /// Its state, an Update when an index lists another version, and the Manage menu.
    fn installed_row(
        &self,
        ix: usize,
        ext: &Installed,
        selected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let m = &ext.manifest;
        let status = row_status(ext.enabled, self.host.read(cx).status(&m.id));
        let update = listed_update(ext, self.entries()).map(|listing| {
            let listing = listing.clone();
            campo::button(Button::new(("ext-update", ix)).label("Update"), cx).on_click(
                cx.listener(move |this, _, window, cx| {
                    // The click is the button's: the row under it is not picked.
                    cx.stop_propagation();
                    this.install_listing(&listing, window, cx)
                }),
            )
        });
        let (this, id, enabled) = (cx.weak_entity(), m.id.clone(), ext.enabled);
        let manage = campo::icon(Button::new(("ext-manage", ix)))
            .icon(Lucide::Ellipsis)
            .tooltip(format!("Manage {}", clamp(&m.name, NAME_CHARS)))
            .dropdown_menu(move |menu, _, cx| {
                let (toggle, remove) = (this.clone(), this.clone());
                let (on, off) = (id.clone(), id.clone());
                let label = if enabled { "Disable" } else { "Enable" };
                (menu.dressed())
                    .row(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        (toggle.update(cx, |this, cx| this.set_enabled(&on, !enabled, window, cx)))
                            .ok();
                    }))
                    .separator()
                    .row(
                        campo::danger_item("Uninstall…", cx).on_click(move |_, window, cx| {
                            remove
                                .update(cx, |this, cx| this.confirm_uninstall(&off, window, cx))
                                .ok();
                        }),
                    )
            });
        // The left column has no room for the state beside the name: it goes under it, where the
        // description is in the sheet.
        let state = status_line(&status, cx).into_any_element();
        let (under, state) = match self.list_left {
            true => (Some(state), None),
            false => (None, Some(state)),
        };
        let trail = (h_flex().flex_none().gap_2().items_center())
            .children(state)
            .children(update)
            .child(manage);
        let image = installed_icon(ext).map(ImageSource::from);
        let fields = (
            &m.id,
            &*m.name,
            m.description.as_deref(),
            panel_icon(m),
            image,
        );
        self.row(("ext-row", ix).into(), selected, fields, under, trail, cx)
    }

    /// Why an offer cannot be installed: no index has it, once they are read.
    fn unlisted(&self) -> &'static str {
        match self.available {
            Available::Loaded(_) => NOT_LISTED,
            _ => "Loading…",
        }
    }

    /// SYNC-07: the extensions of the user's other computers missing here, each with Install or
    /// why it cannot be.
    fn offers_section(
        &self,
        offers: &[Offer],
        current: Option<&ExtId>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let entries = self.entries();
        let why = self.unlisted();
        let rows = offers.iter().enumerate().filter_map(|(ix, offer)| {
            let id = ExtId::new(&offer.id).ok()?;
            let entry = listing_for(&id, entries);
            let listing = entry.map(|e| &e.listing);
            let image = entry.and_then(|e| e.icon.clone()).map(ImageSource::from);
            let name = listing.map_or(offer.id.as_str(), |l| l.name.as_str());
            let description = listing.and_then(|l| l.description.as_deref());
            let trail = h_flex().flex_none().gap_2().items_center();
            let trail = match offer.installable {
                true => {
                    let button = Button::new(("ext-offer-install", ix)).label("Install");
                    let offer = offer.id.clone();
                    trail.child(campo::button(button, cx).on_click(cx.listener(
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.install_offer(&offer, window, cx)
                        },
                    )))
                }
                false => trail.child(
                    div()
                        .id(("ext-offer-not-listed", ix))
                        .aria_label(why)
                        .test_support()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(why),
                ),
            };
            let selected = current == Some(&id);
            let fields = (&id, name, description, None, image);
            Some(self.row(("ext-offer", ix).into(), selected, fields, None, trail, cx))
        });
        v_flex()
            .pb_2()
            .debug_selector(|| format!("ext-offers: {FROM_OTHER_COMPUTERS}"))
            .child(
                nav::heading(FROM_OTHER_COMPUTERS, cx)
                    .mt(px(4.))
                    .id("ext-offers-title")
                    .aria_label(FROM_OTHER_COMPUTERS)
                    .test_support(),
            )
            .children(rows.collect::<Vec<_>>())
    }

    /// A listing that is not installed: Install, or why it cannot be.
    fn listing_row(
        &self,
        ix: usize,
        entry: &Entry,
        selected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let l = &entry.listing;
        let trail = h_flex().flex_none().gap_2().items_center();
        let trail = match l.package() {
            Some(_) => {
                let listing = l.clone();
                trail.child(
                    campo::button(Button::new(("ext-available", ix)).label("Install"), cx)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            // The list stays, unless this one is being read (`install`).
                            this.list = Some(ListTab::Available);
                            this.install_listing(&listing, window, cx)
                        })),
                )
            }
            None => trail.child(
                div()
                    .id(("ext-no-package", ix))
                    .aria_label(NO_PACKAGE)
                    .test_support()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(NO_PACKAGE),
            ),
        };
        let image = entry.icon.clone().map(ImageSource::from);
        let fields = (&l.id, &*l.name, l.description.as_deref(), None, image);
        self.row(
            ("ext-listing", ix).into(),
            selected,
            fields,
            None,
            trail,
            cx,
        )
    }

    fn detail(
        &self,
        installed: &[Installed],
        offers: &[Offer],
        current: Option<&ExtId>,
        width: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let subject = current.and_then(|id| {
            let mut installed = installed.iter().enumerate();
            match installed.find(|(_, i)| i.manifest.id == *id) {
                Some((ix, ext)) => Some(Subject::Installed(ix, ext)),
                None => listing_for(id, self.entries()).map(Subject::Listed),
            }
        });
        let Some(subject) = subject else {
            let note = match (current, &self.available) {
                // An offer no index lists: only its id is known here.
                (Some(id), _) => {
                    let git = (offers.iter()).any(|o| o.id == id.as_str() && o.installable);
                    let (why, install) = match git {
                        true => (None, vec![self.offer_install(id, cx)]),
                        false => (Some(self.unlisted()), vec![]),
                    };
                    Some((clamp(id.as_str(), NAME_CHARS), why, install))
                }
                (None, Available::Loaded(_)) => {
                    Some(("No extension selected".into(), None, vec![]))
                }
                // Blank until the list is here: its first one shows then.
                (None, _) => None,
            };
            return div()
                .flex_1()
                .min_w_0()
                .debug_selector(|| "ext-empty-detail".into())
                .children(note.map(|(title, why, install)| {
                    let why = why.map(|why| {
                        (div().id("ext-empty-why").aria_label(why).test_support())
                            .child(why)
                            .into_any_element()
                    });
                    campo::empty(Lucide::Blocks, title, why, install, cx)
                }))
                .into_any_element();
        };
        let (id, tab) = match subject {
            Subject::Installed(_, ext) => (ext.manifest.id.clone(), self.tab),
            Subject::Listed(entry) => (entry.listing.id.clone(), DetailTab::Details),
        };
        let selector = format!("ext-detail: {}", id.as_str());
        v_flex()
            // Its own scroll: another one's page starts at its top.
            .id(SharedString::from(selector.clone()))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .gap_4()
            .p_6()
            .debug_selector(move || selector)
            .child(self.hero(&subject, cx))
            .children(self.problem(&subject, cx))
            .child(self.meta(&subject, width >= px(TWO_FACTS), cx))
            .children(self.rail_toggle(&subject, cx))
            .children(matches!(subject, Subject::Installed(..)).then(|| self.tabs(tab, cx)))
            .child(match (tab, &subject) {
                (DetailTab::Features, Subject::Installed(_, ext)) => {
                    features_tab(ext, cx).into_any_element()
                }
                (DetailTab::Permissions, Subject::Installed(_, ext)) => {
                    permissions_tab(ext, cx).into_any_element()
                }
                _ => self.details(&subject, cx).into_any_element(),
            })
            .into_any_element()
    }

    /// Install, on the page of an offer that comes from a git URL.
    fn offer_install(&self, id: &ExtId, cx: &Context<Self>) -> AnyElement {
        let id = id.clone();
        let install = Button::new("ext-offer-install-page")
            .icon(Lucide::Download)
            .label("Install");
        campo::primary(install, cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                // `install` keeps the selected one's page on screen.
                this.select(id.clone(), cx);
                this.install_offer(id.as_str(), window, cx)
            }))
            .into_any_element()
    }

    /// The facts, `two` to a row or one: Identifier and Version, API version and Index,
    /// Repository and Releases (when known), then the Folder or the platforms across.
    fn meta(&self, subject: &Subject, two: bool, cx: &Context<Self>) -> Div {
        let entries = self.entries();
        let (id, version, api, entry, folder) = match subject {
            Subject::Installed(_, ext) => {
                let m = &ext.manifest;
                let update = listed_update(ext, entries).map(|l| {
                    let to = format!(" → {}", clamp(&l.version, NAME_CHARS));
                    div().text_color(aurora::ceu(cx)).child(to)
                });
                let version = (h_flex().text_sm())
                    .child(clamp(&m.version, NAME_CHARS))
                    .children(update)
                    .into_any_element();
                let api = m.api.map_or("1.0".into(), |(a, b)| format!("{a}.{b}"));
                (
                    &m.id,
                    version,
                    Some(api),
                    listing_for(&m.id, entries),
                    Some(ext.dir.display().to_string()),
                )
            }
            Subject::Listed(entry) => {
                let l = &entry.listing;
                let version = div()
                    .child(clamp(&l.version, NAME_CHARS))
                    .into_any_element();
                (&l.id, version, None, Some(*entry), None)
            }
        };
        let index = match (entry, &self.available) {
            (Some(entry), _) => index_label(entry),
            (None, Available::Loaded(_)) => "Not listed".into(),
            (None, _) => "Loading…".into(),
        };
        let repository = (entry.and_then(|e| e.listing.repository.clone()))
            .filter(|url| wai_ext::index::https_url(url));
        let releases = repository.as_deref().and_then(releases_url);
        let line = |fact: Div| h_flex().min_h(px(24.)).child(fact);
        let row = |a: Div, b: Option<Div>| match two {
            true => line(a).gap_6().child(b.unwrap_or_else(|| div().flex_1())),
            false => v_flex().gap_1().child(line(a)).children(b.map(line)),
        };
        let index = (div()
            .id("ext-index")
            .aria_label(index.clone())
            .test_support())
        .child(index);
        let index = pair("Index", index, cx);
        v_flex()
            .gap_1()
            .child(row(
                pair("Identifier", mono(clamp(id.as_str(), NAME_CHARS), cx), cx),
                Some(pair("Version", version, cx)),
            ))
            .child(match api {
                Some(api) => row(pair("API version", api, cx), Some(index)),
                None => row(index, None),
            })
            .children(repository.map(|url| {
                row(
                    pair("Repository", link("ext-link-repository", url, cx), cx),
                    releases.map(|url| pair("Releases", link("ext-link-releases", url, cx), cx)),
                )
            }))
            .children(folder.map(|folder| {
                let tip = campo::tip(&folder);
                let folder = mono(folder, cx)
                    .id("ext-folder")
                    .test_support()
                    .tooltip(tip);
                line(pair("Folder", folder, cx))
            }))
            .when_some(
                match subject {
                    Subject::Listed(entry) => {
                        Some(entry.listing.packages.keys().cloned().collect())
                    }
                    _ => None,
                },
                |el, keys: Vec<String>| {
                    el.child(line(pair(
                        "Platforms",
                        div().text_color(cx.theme().muted_foreground).child(
                            keys.iter()
                                .map(|k| platform_label(k))
                                .collect::<Vec<_>>()
                                .join(", "),
                        ),
                        cx,
                    )))
                },
            )
    }

    /// The name, its one line, and the actions at the right, under them in a narrow page: Update,
    /// Enable or Disable, Uninstall (grey with a red label).
    fn hero(&self, subject: &Subject, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let entries = self.entries();
        let (id, name, description, icon, image) = match subject {
            Subject::Installed(_, ext) => {
                let m = &ext.manifest;
                let image = installed_icon(ext).map(ImageSource::from);
                (
                    &m.id,
                    &m.name,
                    m.description.as_deref(),
                    panel_icon(m),
                    image,
                )
            }
            Subject::Listed(entry) => {
                let l = &entry.listing;
                let image = entry.icon.clone().map(ImageSource::from);
                (&l.id, &l.name, l.description.as_deref(), None, image)
            }
        };
        let update = match subject {
            Subject::Installed(_, ext) => listed_update(ext, entries),
            Subject::Listed(..) => None,
        };
        let actions = match subject {
            Subject::Installed(ix, ext) => {
                let (ix, enabled) = (*ix, ext.enabled);
                let (toggle, remove) = (ext.manifest.id.clone(), ext.manifest.id.clone());
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_end()
                    .children(update.map(|listing| {
                        let label = format!("Update to {}", clamp(&listing.version, NAME_CHARS));
                        let listing = listing.clone();
                        campo::primary(
                            Button::new("ext-update-detail")
                                .icon(Lucide::Download)
                                .label(label),
                            cx,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| this.install_listing(&listing, window, cx),
                        ))
                    }))
                    .child(
                        campo::button(
                            Button::new(("ext-enabled", ix)).label(if enabled {
                                "Disable"
                            } else {
                                "Enable"
                            }),
                            cx,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.set_enabled(&toggle, !enabled, window, cx)
                            },
                        )),
                    )
                    .child(
                        campo::danger(Button::new(("ext-uninstall", ix)).label("Uninstall…"), cx)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_uninstall(&remove, window, cx)
                            })),
                    )
            }
            Subject::Listed(entry) => {
                let action = match entry.listing.package() {
                    Some(_) => {
                        let listing = entry.listing.clone();
                        campo::primary(
                            Button::new("ext-install")
                                .icon(Lucide::Download)
                                .label("Install"),
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            // `install` keeps the selected one's page on screen.
                            this.select(listing.id.clone(), cx);
                            this.install_listing(&listing, window, cx)
                        }))
                        .into_any_element()
                    }
                    None => div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(NO_PACKAGE)
                        .into_any_element(),
                };
                h_flex().gap_2().items_center().justify_end().child(action)
            }
        };
        let words = v_flex()
            .debug_selector(|| "ext-hero-words".into())
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(clamp(name, NAME_CHARS)),
            )
            .children(description.map(|d| {
                (div()
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(theme.muted_foreground))
                .child(clamp(d, DESCRIPTION_CHARS))
            }));
        h_flex()
            .flex_wrap()
            .gap_x_4()
            .gap_y_3()
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(HERO))
                    .gap_4()
                    .child(monogram(id, name, icon, image, 64., cx))
                    .child(words),
            )
            .child(actions.ml_auto())
    }

    /// A crash or failure: the tail of its log, Restart and Copy log.
    fn problem(&self, subject: &Subject, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let Subject::Installed(ix, ext) = subject else {
            return None;
        };
        let (title, text) =
            match row_status(ext.enabled, self.host.read(cx).status(&ext.manifest.id)) {
                RowStatus::Failed(error) => ("Failed", error),
                RowStatus::Crashed(tail) => ("Crashed", tail),
                _ => return None,
            };
        let (id, ix) = (ext.manifest.id.clone(), *ix);
        let text = clamp(&text, DESCRIPTION_CHARS);
        let copied = text.clone();
        let p = Palette::global(cx);
        Some(
            campo::card(cx)
                .id("ext-problem")
                .flex()
                .flex_col()
                .gap_2()
                .px_4()
                .py_3()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(
                            Icon::new(Lucide::CircleX)
                                .with_size(px(14.))
                                .text_color(p.erro),
                        )
                        .child(title),
                )
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(px(8.))
                        .bg(campo::recessed(cx))
                        .text_xs()
                        .font_family(fonts::editor_family(cx))
                        .child(text),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            campo::button(
                                Button::new(("ext-restart", ix))
                                    .icon(Lucide::RotateCw)
                                    .label("Restart"),
                                cx,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.restart(&id, cx))),
                        )
                        .child(
                            campo::button(
                                Button::new(("ext-copy-log", ix))
                                    .icon(Lucide::Copy)
                                    .label("Copy log"),
                                cx,
                            )
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                            }),
                        ),
                ),
        )
    }

    /// "Show <name> in the right bar": whether the bar keeps its panels. The rest are under
    /// More.
    fn rail_toggle(
        &self,
        subject: &Subject,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Subject::Installed(ix, ext) = subject else {
            return None;
        };
        let m = &ext.manifest;
        let keys: Vec<String> = (m.contributes.panels.iter())
            .filter(|p| !p.location.docked())
            .map(|p| format!("{}/{}", m.id.as_str(), p.id))
            .collect();
        if keys.is_empty() {
            return None;
        }
        let shown = keys.iter().all(|k| !self.hidden.contains(k));
        let label = format!("Show {} in the right bar", clamp(&m.name, NAME_CHARS));
        Some(
            Checkbox::new(("ext-rail", *ix))
                .label(label)
                .tooltip("When off, it is under More")
                .checked(shown)
                .on_click(
                    cx.listener(move |_, _: &bool, _, cx| {
                        cx.emit(ToggleRail(keys.clone(), !shown))
                    }),
                ),
        )
    }

    /// Details, Features, Permissions, for an installed extension.
    fn tabs(&self, tab: DetailTab, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        let all = [
            DetailTab::Details,
            DetailTab::Features,
            DetailTab::Permissions,
        ];
        let tabs = [
            ("ext-tab-details", "Details", tab == DetailTab::Details),
            ("ext-tab-features", "Features", tab == DetailTab::Features),
            (
                "ext-tab-permissions",
                "Permissions",
                tab == DetailTab::Permissions,
            ),
        ];
        let pick = move |ix: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.tab = all[ix];
                cx.notify();
            })
            .ok();
        };
        // In a row, the track is as wide as its tabs.
        h_flex().child(campo::segmented(tabs, pick, cx))
    }

    /// An installed extension's README, requirements and the Claude Code plugins to install in
    /// the terminal. A listing has none of these before it installs, and says so.
    fn details(&self, subject: &Subject, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let Subject::Installed(_, ext) = subject else {
            return div()
                .debug_selector(|| "ext-listing-note".into())
                .text_size(fonts::ui(cx, 12.))
                .text_color(theme.muted_foreground)
                .child(
                    "Permissions and features are listed when you install: wai downloads the \
                     package and shows what it asks for before anything runs.",
                );
        };
        let plugins = match ext.enabled {
            true => self.plugin_rows(ext, cx),
            false => Vec::new(),
        };
        let requirements = self.requirement_rows(ext, cx);
        let note = |text: &'static str| {
            div()
                .id("ext-no-readme")
                .aria_label(text)
                .test_support()
                .debug_selector(|| "ext-no-readme".into())
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element()
        };
        let about = match installed_readme(ext) {
            Some(text) if !text.trim().is_empty() => div()
                .debug_selector(|| "ext-readme".into())
                .child(readme_view(ext, text))
                .into_any_element(),
            Some(_) => note("Its README says nothing more."),
            None => note("This extension has no README."),
        };
        v_flex()
            .gap_4()
            .child(v_flex().gap_1().child(heading("About", cx)).child(about))
            .when(!plugins.is_empty(), |el| {
                el.child(
                    v_flex()
                        .gap_1()
                        .child(heading("Claude Code plugins", cx))
                        .children(plugins),
                )
            })
            .when(!requirements.is_empty(), |el| {
                el.child(
                    v_flex()
                        .gap_1()
                        .child(heading("Requirements", cx))
                        .children(requirements),
                )
            })
    }

    /// What the manifest says the extension needs on this Mac, found or missing: a program on
    /// PATH, an app in `/Applications`.
    // ponytail: probed on every render (a few stats); cache if the page ever gets heavy.
    fn requirement_rows(&self, ext: &Installed, cx: &Context<Self>) -> Vec<Div> {
        let theme = cx.theme();
        (ext.manifest.requires.probe().into_iter())
            .map(|r| {
                let (tone, word) = match r.found {
                    Some(_) => (Tone::Success, "Found"),
                    None => (Tone::Danger, "Missing"),
                };
                let kind = if r.app { "App" } else { "Command" };
                let place = r.found.map(|p| clamp(&p.display().to_string(), PATH_CHARS));
                h_flex()
                    .gap_2()
                    .py_1()
                    .items_center()
                    .text_sm()
                    .child(div().flex_none().child(clamp(&r.name, NAME_CHARS)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(place.unwrap_or_else(|| kind.to_string())),
                    )
                    .child(campo::badge(word.to_string(), tone, cx))
            })
            .collect()
    }

    /// Required plugins, then suggested ones. Never installed silently: typed into the
    /// terminal, and the user presses Enter.
    fn plugin_rows(&self, ext: &Installed, cx: &Context<Self>) -> Vec<Div> {
        let theme = cx.theme();
        let m = &ext.manifest;
        let required = (m.requires.claude_plugins.iter()).map(|p| {
            let line = Some(claude_plugins::terminal_line(p));
            (clamp(&p.name, NAME_CHARS), "Required", line)
        });
        let suggested = (m.contributes.claude_plugins.iter())
            .map(|name| (clamp(name, NAME_CHARS), "Suggested", plugin_install(name)));
        (required.chain(suggested).take(PLUGINS_SHOWN).enumerate())
            .map(|(p, (name, kind, command))| {
                let id = ElementId::Name(format!("ext-plugin:{}:{p}", m.id.as_str()).into());
                let row = h_flex()
                    .gap_2()
                    .py_1()
                    .items_center()
                    .text_sm()
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(kind),
                    );
                match command {
                    Some(command) => row.child(
                        campo::button(Button::new(id).label("Install in terminal"), cx).on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(InstallPlugin(command.clone()))),
                        ),
                    ),
                    None => row.child(
                        div()
                            .text_xs()
                            .text_color(aurora::erro(cx))
                            .child("Invalid name"),
                    ),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use wai_ext::index::Package;
    use wai_ext::parse_manifest;

    use std::prelude::v1::test; // not gpui_kit's, which `super::*` brings in

    use super::*;

    #[test]
    fn addresses_are_shortened() {
        for (url, short) in [
            ("https://github.com/acme/wai/", "github.com/acme/wai"),
            ("https://www.example.com", "example.com"),
            ("https://wwwhere.dev/a", "wwwhere.dev/a"),
        ] {
            assert_eq!(short_url(url), short);
        }
    }

    fn manifest(text: &str) -> Manifest {
        parse_manifest(text, Path::new("/x")).unwrap()
    }

    fn installed(version: &str) -> Installed {
        let text = format!("id = \"s\"\nname = \"S\"\nversion = \"{version}\"\n");
        Installed {
            manifest: manifest(&text),
            dir: "/x/s".into(),
            data: "/x/data/s".into(),
            enabled: true,
            granted: vec![],
        }
    }

    fn listed(id: &str, version: &str, platform: Option<&str>) -> Entry {
        let package = Package {
            url: "https://example.com/s.tar.gz".into(),
            sha256: "0".repeat(64),
        };
        let packages = platform.map(|p| (p.to_string(), package)).into_iter();
        Entry {
            listing: Listing {
                id: ExtId::new(id).unwrap(),
                name: id.into(),
                version: version.into(),
                description: None,
                repository: None,
                icon: None,
                packages: packages.collect::<BTreeMap<_, _>>(),
            },
            from: None,
            icon: None,
        }
    }

    #[test]
    fn status_labels() {
        use ExtStatus::*;
        assert_eq!(row_status(false, Some(&Ready)).label(), "Disabled");
        assert_eq!(row_status(true, Some(&Ready)).label(), "Running");
        assert_eq!(row_status(true, Some(&Starting)).label(), "Starting");
        assert_eq!(row_status(true, None).label(), "Enabled");
        let crashed = row_status(true, Some(&Crashed("boom".into())));
        assert_eq!(crashed, RowStatus::Crashed("boom".into()));
        assert_eq!(crashed.label(), "Crashed");
        let failed = row_status(true, Some(&Failed("nope".into())));
        assert_eq!(failed, RowStatus::Failed("nope".into()));
        assert_eq!(failed.label(), "Failed");
    }

    #[test]
    fn links_and_labels() {
        assert_eq!(
            releases_url("https://github.com/o/r/").as_deref(),
            Some("https://github.com/o/r/releases")
        );
        assert_eq!(releases_url("https://github.com/o"), None);
        assert_eq!(releases_url("https://gitlab.com/o/r"), None);
        assert_eq!(platform_label("darwin-arm64"), "macOS arm64");
        assert_eq!(platform_label("darwin-x64"), "macOS x64");
        assert_eq!(platform_label("linux-x64"), "Linux x64");
        assert_eq!(platform_label("windows-x64"), "Windows x64");
        assert_eq!(platform_label("any"), "Any");
        assert!(matches("", &["x"]));
        assert!(matches(" USa ", &["wai-usage", "Usage"]));
        assert!(!matches("zzz", &["Usage", "wai-usage"]));
        assert_eq!(tint("wai-usage"), tint("wai-usage"));
        assert!((0..50).all(|n| tint(&format!("ext-{n}")) < 6));
        assert_ne!(tint("a"), tint("b"));
    }

    #[test]
    fn features_group_by_kind() {
        let m = manifest(
            "id = \"s\"\nname = \"S\"\nversion = \"1\"\npermissions = [\"panels\", \"process\"]\n\
             [process]\ncommand = \"bin/run\"\n\
             [[contributes.commands]]\nid = \"go\"\ntitle = \"Go now\"\nprompt = \"go\"\n\
             [[contributes.panels]]\nid = \"p\"\ntitle = \"Pet\"\n\
             [[contributes.mcp_servers]]\nname = \"playwright\"\ncommand = \"npx\"\n",
        );
        let kinds = features(&m);
        assert_eq!(
            kinds,
            vec![
                ("Panels", vec!["Pet".to_string()]),
                ("Commands", vec!["Go now".to_string()]),
                ("MCP servers", vec!["playwright".to_string()]),
            ]
        );
        assert!(features(&installed("1").manifest).is_empty());
    }

    #[test]
    fn update_needs_another_listed_version() {
        let ext = installed("1.0.0");
        let same = [listed("s", "1.0.0", Some("any"))];
        assert!(listed_update(&ext, &same).is_none());
        let other_id = [listed("t", "2.0.0", Some("any"))];
        assert!(listed_update(&ext, &other_id).is_none());
        let no_package = [listed("s", "2.0.0", None)];
        assert!(listed_update(&ext, &no_package).is_none());
        let newer = [
            listed("t", "1.0.0", Some("any")),
            listed("s", "1.1.0", Some("any")),
        ];
        assert_eq!(
            listed_update(&ext, &newer).map(|l| l.version.as_str()),
            Some("1.1.0")
        );
        assert_eq!(
            listing_for(&ext.manifest.id, &newer).map(|e| e.listing.version.as_str()),
            Some("1.1.0")
        );
    }

    #[test]
    fn readme_body_drops_what_the_hero_shows() {
        let text = "\n# <img src=\"icon.png\" width=\"32\"> S\r\n\nWhat it is\n";
        assert_eq!(readme_body(text, ""), "\nWhat it is\n");
        assert_eq!(readme_body(text, "Another thing"), "\nWhat it is\n");
        assert_eq!(readme_body("Intro\n# Later\n", ""), "Intro\n# Later\n");
        assert_eq!(readme_body("# Only a title", "It"), "");
        // The description, alone in the first paragraph.
        assert_eq!(readme_body(text, "What it is"), "");
        let wrapped = "# S\n\nWhat\nit is.\n\nMore";
        assert_eq!(readme_body(wrapped, "What it is"), "\n\nMore");
        let crlf = "# S\r\n\r\nWhat it is\r\n\r\nMore";
        assert_eq!(readme_body(crlf, "What it is.").trim(), "More");
        let longer = "# S\n\nWhat it is and more\n";
        assert_eq!(readme_body(longer, "What it is"), "\nWhat it is and more\n");
    }

    #[test]
    fn a_picture_is_no_larger_than_its_pixels() {
        assert_eq!(picture_size((400, 200), 1.), (400., 200.));
        assert_eq!(picture_size((400, 200), 2.), (200., 100.));
        // Too tall: its shape stays.
        assert_eq!(picture_size((700, 1440), 2.), (175., 360.));
    }

    #[test]
    fn readme_images_stay_in_the_folder() {
        let dir = Path::new("/x/s");
        let at = |uri| readme_image(dir, uri);
        assert_eq!(at("docs/panel.png"), Some(dir.join("docs/panel.png")));
        assert_eq!(at("./icon.png"), Some(dir.join("icon.png")));
        for uri in [
            "",
            "../y/a.png",
            "docs/../../a.png",
            "/etc/a.png",
            "https://e.com/a.png",
            "data:image/png;base64,AA",
            "file:///a.png",
        ] {
            assert_eq!(at(uri), None, "{uri}");
        }
    }
}
