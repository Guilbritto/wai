//! An open tool's panel over the sheet and its column beside the chat: a header with its name, its
//! own controls and where it stands, over what the tool shows.

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Form, Tool, own};
use crate::appearance::fonts;
use crate::hover::Part;
use crate::workspace::{FOOTER, TOP_BAR, Workspace};
use crate::{aurora, campo, motion, terminal_view};

/// The panel's width, and widened.
const PANEL: [f32; 2] = [400., 720.];
/// The column's.
pub(crate) const COLUMN: [f32; 2] = [380., 600.];
/// Between the panel and the sheet's edges, and between the sheet and the column.
pub(crate) const GAP: f32 = 8.;
/// What the panel leaves of the window's width: the right bar, the gap and a strip at the left.
pub(crate) const CLEAR: f32 = 76.;
pub(crate) const HEADER: f32 = 50.;
/// The panel slides in from the right by this much.
const SLIDE: f32 = 12.;
const SLIDE_TIME: Duration = Duration::from_millis(200);

impl Workspace {
    fn tool_name(&self, tool: Tool, cx: &App) -> SharedString {
        let own = own().find(|own| own.tool == tool);
        own.map(|own| own.name.into())
            .or_else(|| self.ext_panel(tool, cx).map(|p| p.title.clone().into()))
            .unwrap_or_default()
    }

    /// Files' two sides, in its title's place.
    fn files_sides(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ring = cx.theme().ring;
        let side = |id: &'static str, label: &'static str, searching: bool| {
            let on = self.tools.searching == searching;
            campo::side(div().id(id), on, cx)
                .px_3()
                .cursor_pointer()
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(on)
                .tab_index(0)
                .focus_visible(move |el| el.border_color(ring))
                .child(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.tools.searching = searching;
                    if searching {
                        window.focus(&this.search.read(cx).query_focus(cx), cx);
                    }
                    cx.notify();
                }))
                .test_support()
        };
        h_flex()
            .flex_none()
            // Its words start where a title does.
            .ml(px(-6.))
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(campo::RADIUS + 1.))
            .bg(aurora::vidro(cx))
            .child(side("tab-files-side", "Files", false))
            .child(side("tab-search", "Search", true))
    }

    /// The panel's or the column's first row: the tool's name and controls, then Beside or Over,
    /// Widen and Close.
    fn tool_header(&self, tool: Tool, form: Form, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name = self.tool_name(tool, cx);
        let button = |id: &'static str, icon: Lucide, label: String| {
            campo::bar_button(id, icon, label, 30., false, cx).test_support()
        };
        let title = match tool {
            Tool::Files => self.files_sides(cx).into_any_element(),
            _ => div()
                .id("tool-title")
                .aria_label(name.clone())
                .min_w_0()
                .truncate()
                .text_size(fonts::ui(cx, 15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx))
                .child(name.clone())
                .test_support()
                .into_any_element(),
        };
        let collapse = (tool == Tool::Files).then(|| {
            let (id, searching) = match self.tools.searching {
                true => ("search-collapse", true),
                false => ("files-collapse", false),
            };
            button(id, Lucide::ChevronsDownUp, "Collapse all".into()).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| match searching {
                    true => this.search.update(cx, |s, cx| s.collapse_all(cx)),
                    false => this.files.update(cx, |f, cx| f.collapse_all(cx)),
                },
            ))
        });
        let (to, label) = match form {
            Form::Over => (Form::Beside, "Show beside the chat"),
            Form::Beside => (Form::Over, "Show over the chat"),
        };
        let place = (form == Form::Beside || self.fits_beside(tool, cx)).then(|| {
            button("tool-place", Lucide::PanelRight, label.into()).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| this.move_tool(tool, to, window, cx),
            ))
        });
        let widen = (!self.wide_panel(tool, cx) && tool != Tool::Browser).then(|| {
            let (icon, label) = match self.tool_wide {
                true => (Lucide::Minimize2, "Make narrower"),
                false => (Lucide::Maximize2, "Make wider"),
            };
            button("tool-widen", icon, label.into())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.widen_tools(cx)))
        });
        let keys = own().find(|own| own.tool == tool).map(|own| own.keys);
        let close = match keys {
            Some(keys) => format!("Close {} ({keys})", name.to_lowercase()),
            None => format!("Close {name}"),
        };
        h_flex()
            .flex_none()
            .h(px(HEADER))
            .pl(px(18.))
            .pr(px(10.))
            .gap(px(2.))
            .child(h_flex().flex_1().min_w_0().pr_2().child(title))
            .children(collapse)
            .children(place)
            .children(widen)
            .child(button("tool-close", Lucide::X, close).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| this.close_tool(tool, window, cx),
            )))
    }

    /// What `tool` shows under its header.
    fn tool_body(&self, tool: Tool, cx: &Context<Self>) -> Option<AnyElement> {
        Some(match tool {
            Tool::Summary => self.render_agents(cx).into_any_element(),
            Tool::Files if self.tools.searching => self.search.clone().into_any_element(),
            Tool::Files => self.files.clone().into_any_element(),
            Tool::Review => self.tools.review.clone()?.into_any_element(),
            Tool::Terminal => self
                .render_terminal_panel(Form::Over, cx)
                .into_any_element(),
            Tool::Browser => self
                .tools_session(cx)
                .and_then(|id| self.browsers.get(&id).cloned())?
                .into_any_element(),
            Tool::Ext(_) => self.ext_panel(tool, cx)?.view.clone().into_any_element(),
        })
    }

    /// `el` as `tool`'s panel or column: the header over the body. Where nothing in it takes Esc,
    /// the key closes the panel; the column is there to stay, and gives the focus to the pane.
    fn tool_frame(
        &self,
        el: Div,
        tool: Tool,
        form: Form,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = match form {
            Form::Over => "tool-panel",
            Form::Beside => "tool-column",
        };
        el.id(id)
            .debug_selector(move || id.into())
            .track_focus(&self.tools.focus[form as usize])
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key != "escape" || e.keystroke.modifiers.modified() {
                    return;
                }
                cx.stop_propagation();
                match form {
                    Form::Over => this.close_tool(tool, window, cx),
                    Form::Beside => this.regain_focus(window, cx),
                }
            }))
            .flex()
            .flex_col()
            .size_full()
            .child(self.tool_header(tool, form, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    // Clear of the round corners: gpui clips what it holds to a rectangle.
                    .pb(px(aurora::SHEET_RADIUS))
                    // An extension's own inset is 8 px: its content starts where the title does.
                    .when(matches!(tool, Tool::Ext(_)), |el| el.px(px(10.)))
                    // Its tabs, its grid and what is under it are one ground, down to the corners.
                    .when(tool == Tool::Terminal, |el| {
                        el.bg(terminal_view::ground(cx))
                            .rounded_b(px(aurora::SHEET_RADIUS))
                    })
                    .overflow_hidden()
                    .children(self.tool_body(tool, cx)),
            )
            .test_support()
    }

    /// The open tool's panel, floating over the sheet's right side, or over all of it for an
    /// extension's wide panel.
    pub(crate) fn render_tool_panel(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let tool = self.tool_over(cx)?;
        let wide = self.wide_panel(tool, cx);
        let room = window.viewport_size().width - px(CLEAR) - self.column_width(cx);
        let place = move |el: Div, off: f32| {
            el.right(px(GAP - off))
                .when(wide, |el| el.left(px(GAP + off)))
        };
        let width = match tool {
            Tool::Browser => crate::workspace::BROWSER_MIN,
            _ => PANEL[self.tool_wide as usize],
        };
        let panel = place(div().absolute(), 0.)
            .top(px(GAP))
            .bottom(px(GAP))
            .when(!wide, |el| el.w(px(width).min(room)))
            .occlude()
            .child(self.tool_frame(aurora::float(cx), tool, Form::Over, cx));
        Some(match motion::reduced() {
            true => panel.into_any_element(),
            // One id for every tool: another one in the panel's place does not slide in.
            false => panel
                .with_animation(
                    "tool-panel-in",
                    Animation::new(SLIDE_TIME).with_easing(ease_out_quint()),
                    move |el, t| place(el.opacity(t), SLIDE * (1. - t)),
                )
                .into_any_element(),
        })
    }

    /// The open tool's column, a sheet of its own.
    pub(crate) fn render_tool_column(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let tool = self.tool_column(cx)?;
        let frame = self.tool_frame(div(), tool, Form::Beside, cx);
        Some(aurora::sheet(frame, cx).into_any_element())
    }

    /// The column's width with its gap: as the user dragged it, else as it opens. None: 0.
    pub(crate) fn column_width(&self, cx: &App) -> Pixels {
        if self.tool_column(cx).is_none() {
            return px(0.);
        }
        let wide = self.tool_wide as usize;
        let sizes = self.tools.stage[wide].read(cx).sizes();
        match sizes.get(1) {
            Some(&width) if width > px(0.) => width,
            _ => px(COLUMN[wide] + GAP),
        }
    }

    /// What a peek shows when nothing is open yet: what a click does.
    fn empty_peek(&self, words: &'static str, cx: &App) -> AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .px(px(24.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::nevoa(cx))
            .child(words)
            .into_any_element()
    }

    /// The read-only body of a peek: never creates a shell, a page or Review, and never resizes
    /// one (uses `TerminalView::still` and `BrowserPane::still`).
    fn peek_body(&self, tool: Tool, cx: &Context<Self>) -> AnyElement {
        match tool {
            Tool::Summary => self.render_agents(cx).into_any_element(),
            Tool::Files if self.tools.searching => self.search.clone().into_any_element(),
            Tool::Files => self.files.clone().into_any_element(),
            Tool::Review => match self.review().cloned() {
                Some(review) => review.into_any_element(),
                None => self.empty_peek("Click to open Review here", cx),
            },
            Tool::Terminal => match self.terminal() {
                Some(terminal) => terminal.read(cx).still(cx),
                None => self.empty_peek("Click to open a terminal here", cx),
            },
            Tool::Browser => match self.tools_session(cx).and_then(|id| self.browsers.get(&id)) {
                Some(browser) => browser.read(cx).still(cx),
                None if self.tools_session(cx).is_none() => {
                    self.empty_peek("Start a session to open a browser here", cx)
                }
                None => self.empty_peek("Click to open a browser here", cx),
            },
            Tool::Ext(_) => match self.ext_panel(tool, cx) {
                Some(panel) => panel.view.clone().into_any_element(),
                None => self.empty_peek("Click to open this panel", cx),
            },
        }
    }

    /// A peek card floating over the sheet while the pointer rests on a right-bar icon. It never
    /// takes the focus; clicking it pins the tool.
    pub(crate) fn render_tool_peek(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let tool = *self.tools.peek.read(cx).shown()?;
        let name = self.tool_name(tool, cx);
        let size = window.viewport_size();
        let room = size.width - px(CLEAR) - self.column_width(cx);
        let keys = own().find(|own| own.tool == tool).map(|own| own.keys);
        let pin = match keys {
            Some(keys) => format!("Click to pin ({keys})"),
            None => "Click to pin".into(),
        };
        let hint = match self.tool_waits(tool, cx) {
            Some(waits) => format!("{waits}. {pin}"),
            None => pin,
        };
        // With its own inset the content starts where the title does.
        let inset = match tool {
            Tool::Terminal => 12.,
            Tool::Ext(_) => 10.,
            Tool::Browser => 6.,
            _ => 0.,
        };
        let max_h = (size.height - px(TOP_BAR + FOOTER + 2. * GAP)).max(px(120.));
        let header = h_flex()
            .flex_none()
            .h(px(40.))
            .pl(px(18.))
            .pr(px(14.))
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx))
                    .child(name),
            )
            .child(
                div()
                    .id("peek-hint")
                    .aria_label(hint.clone())
                    .test_support()
                    .flex_none()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(aurora::nevoa(cx))
                    .child(hint),
            );
        let card = aurora::float(cx)
            .id("tool-peek")
            .debug_selector(|| "tool-peek".into())
            .flex()
            .flex_col()
            .size_full()
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.hover_tool(tool, Part::Card, *over, cx)
            }))
            // Before what is in it: a button or a field there does not take the press.
            .capture_any_mouse_down(cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                if e.button == MouseButton::Left {
                    this.close_peek(cx);
                    this.open_tool(tool, window, cx);
                }
            }))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .px(px(inset))
                    .pb(px(aurora::SHEET_RADIUS))
                    .child(self.peek_body(tool, cx)),
            )
            .test_support();
        Some(
            div()
                .absolute()
                .right(px(GAP))
                .top(px(GAP))
                .w(px(PANEL[0]).min(room))
                .h(px(480.).min(max_h))
                .occlude()
                .child(card)
                .into_any_element(),
        )
    }
}
