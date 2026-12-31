use std::cell::{Cell, Ref, RefCell};
use std::path::PathBuf;

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use wai_terminal::{
    CellColor, CellRun, GridSize, GridSnapshot, TerminalEvent, TerminalModel, WheelMode,
    key_to_bytes, paste_bytes, wheel_bytes,
};

use crate::app::{CopySelection, Paste};
use crate::appearance::colors::{READABLE, contrast};
use crate::appearance::fonts;
use crate::{aurora, campo};

/// Emitted when the shell's title changes.
pub struct TerminalChanged;

/// Emitted when the shell exits.
pub struct TerminalExited;

const EXITED: &str = "[process exited] Click to restart.";

/// The bottom panel: a shell in the project folder, painted from the model's grid snapshots.
/// It redraws only when the shell writes (`Wakeup`), the panel changes size, or the user scrolls
/// (10,000 lines of history) or selects with the mouse.
// ponytail: a drag that leaves the panel stops extending.
pub struct TerminalView {
    /// The next shell; a running one stays.
    pub shell: Option<String>,
    /// Where the next shell starts: the project folder.
    pub cwd: PathBuf,
    /// `None` until the first `activate` and after the shell exits.
    model: Option<TerminalModel>,
    snapshot: RefCell<GridSnapshot>,
    /// Output came since `snapshot`: it is retaken when drawn, so a hidden terminal never walks
    /// its grid.
    stale: Cell<bool>,
    size: GridSize,
    /// The last title the shell set; `None` after it exits or restarts.
    title: Option<String>,
    /// Why no shell runs: it exited or could not start.
    notice: Option<String>,
    focus: FocusHandle,
    /// Where the grid was painted and one cell's size: they map the mouse to cells.
    grid: Bounds<Pixels>,
    cell: Size<Pixels>,
    /// Wheel movement not yet a whole line (trackpads scroll in pixels).
    wheel: Pixels,
    _events: Option<Task<()>>,
}

impl TerminalView {
    pub fn new(shell: Option<String>, cwd: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            shell,
            cwd,
            model: None,
            snapshot: RefCell::default(),
            stale: Cell::new(false),
            size: GridSize { cols: 80, rows: 24 },
            title: None,
            notice: None,
            focus: cx.focus_handle(),
            grid: Bounds::default(),
            cell: Size::default(),
            wheel: px(0.),
            _events: None,
        }
    }

    pub(crate) fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    /// Starts the shell unless it runs (first show, or after it exited) and focuses the panel.
    pub fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_started(cx);
        window.focus(&self.focus, cx);
    }

    /// Starts the shell unless it runs.
    pub fn ensure_started(&mut self, cx: &mut Context<Self>) {
        if self.model.is_none() {
            self.start(cx);
        }
    }

    /// Kills the shell (dropping the model does).
    pub fn stop(&mut self) {
        self.model = None;
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    #[cfg(all(test, unix))]
    pub(crate) fn has_shell(&self) -> bool {
        self.model.is_some()
    }

    /// A job other than the shell runs in the terminal.
    pub fn busy(&self) -> bool {
        self.model.as_ref().is_some_and(TerminalModel::busy)
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.set_title(None, cx);
        let spawned = TerminalModel::spawn(
            self.shell.as_deref(),
            &self.cwd,
            self.size,
            &crate::links::env(cx),
        );
        let (model, events) = match spawned {
            Ok(spawned) => spawned,
            Err(e) => {
                self.notice = Some(format!("Could not start the shell: {e}"));
                return cx.notify();
            }
        };
        self.model = Some(model);
        self.notice = None;
        // Drained for as long as it is open: the reader thread blocks on a full channel.
        self._events = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                // One snapshot and one redraw per burst; the last title of the burst wins.
                let mut exited = false;
                let mut title = None;
                for event in
                    std::iter::once(event).chain(std::iter::from_fn(|| events.try_recv().ok()))
                {
                    match event {
                        TerminalEvent::Exited => exited = true,
                        TerminalEvent::Title(t) => title = Some(t),
                        _ => {}
                    }
                }
                if this
                    .update(cx, |t, cx| t.refresh(exited, title, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn refresh(&mut self, exited: bool, title: Option<String>, cx: &mut Context<Self>) {
        // An exited shell's model goes: its last screen is kept now.
        match &self.model {
            Some(model) if exited => self.retake(model),
            Some(_) => self.stale.set(true),
            None => {}
        }
        if exited {
            self.model = None;
            self.notice = Some(EXITED.into());
            self.set_title(None, cx);
            cx.emit(TerminalExited);
        } else if let Some(title) = title {
            // An empty title (a reset) is none.
            self.set_title(Some(title).filter(|t| !t.is_empty()), cx);
        }
        cx.notify();
    }

    /// The grid as the shell left it.
    pub fn grid(&self) -> Ref<'_, GridSnapshot> {
        if let Some(model) = &self.model
            && self.stale.get()
        {
            self.retake(model);
        }
        self.snapshot.borrow()
    }

    fn retake(&self, model: &TerminalModel) {
        self.snapshot.replace(model.snapshot());
        self.stale.set(false);
    }

    /// Where the cursor is, while a shell runs.
    fn cursor(&self) -> Option<(u16, u16)> {
        self.model.as_ref().and(self.grid().cursor)
    }

    /// Why no shell runs, over the bottom of the grid.
    fn notice(&self, cx: &App) -> Option<Div> {
        self.notice.clone().map(|text| {
            div()
                .debug_selector(|| "terminal-notice".into())
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .bg(ground(cx))
                .text_color(cx.theme().muted_foreground)
                .child(text)
        })
    }

    /// The rows a still has to show: to the last one written or the cursor's, as the blank ones
    /// under it would push the rest out of its box, and as if nothing was selected.
    fn written(&self) -> Vec<Vec<CellRun>> {
        let grid = self.grid();
        let mut rows: Vec<Vec<CellRun>> = (grid.rows.iter())
            .map(|row| row.iter().map(unselected).collect())
            .collect();
        let last = rows.iter().rposition(|row| !blank(row)).unwrap_or(0);
        rows.truncate(last.max(grid.cursor.map_or(0, |(_, row)| row.into())) + 1);
        rows
    }

    /// The grid for looking only: the last rows that fit its box, cut at the right. Drawn there,
    /// the view itself would fit the shell to the box and take the pointer and the keys; this
    /// leaves the shell, the focus and the selection as they are.
    pub fn still(&self, cx: &App) -> AnyElement {
        let (look, rows, cursor) = (Look::new(cx), self.written(), self.cursor());
        let ground = look.ground();
        let shown = container_query(move |area, _, _| {
            let fits = cells(area, look.cell);
            let first = rows.len().saturating_sub(fits.rows.into());
            let cursor = cursor.filter(|(_, row)| usize::from(*row) >= first);
            v_flex()
                .relative()
                .w(look.cell.width * f32::from(fits.cols))
                .h_full()
                .overflow_hidden()
                .children(cursor.map(|(col, row)| look.cursor((col, row - first as u16), false)))
                .children(rows[first..].iter().map(|row| {
                    let text = || row.iter().map(|run| run.text.as_str()).collect::<String>();
                    look.row(row)
                        .debug_selector(|| format!("still {}", text().trim_end()))
                }))
        });
        ground
            .rounded(px(campo::RADIUS))
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(shown)
                    .children(self.notice(cx)),
            )
            .into_any_element()
    }

    fn set_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        if self.title != title {
            self.title = title;
            cx.emit(TerminalChanged);
        }
    }

    /// Fits the grid to the panel. Runs on every layout, so it only works on a real change.
    fn fit(&mut self, grid: Bounds<Pixels>, cell: Size<Pixels>, cx: &mut Context<Self>) {
        (self.grid, self.cell) = (grid, cell);
        let size = cells(grid.size, cell);
        if size == self.size {
            return;
        }
        self.size = size;
        if let Some(model) = &self.model {
            model.resize(size);
            self.retake(model);
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let mods = keystroke.modifiers;
        // cmd-* stays with the keybindings.
        let Some(model) = self.model.as_ref().filter(|_| !mods.platform) else {
            return;
        };
        let key_char = keystroke.key_char.as_deref();
        let app_cursor = model.app_cursor();
        if let Some(bytes) =
            key_to_bytes(&keystroke.key, key_char, mods.control, mods.alt, app_cursor)
        {
            self.write(&bytes, cx);
            cx.stop_propagation();
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let (Some(model), Some(text)) = (&self.model, text) {
            let bytes = paste_bytes(&text, model.bracketed_paste());
            self.write(&bytes, cx);
        }
    }

    /// Types `text` at the shell's prompt as the keyboard would, without adding Enter: the user
    /// reads it and confirms.
    pub fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.write(text.as_bytes(), cx);
    }

    /// Sends input to the shell; the view goes back to the bottom, where it shows.
    fn write(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let Some(model) = &self.model else {
            return;
        };
        model.write(bytes);
        // Not by the snapshot's offset: output since it was taken moved the view further up.
        if self.grid().display_offset > 0 {
            model.scroll_to_bottom();
            self.refresh(false, None, cx);
        }
    }

    /// The wheel scrolls through the history, a line per line height moved; in the alternate
    /// screen or a mouse mode it goes to the program.
    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(model) = &self.model else {
            return;
        };
        self.wheel += event.delta.pixel_delta(self.cell.height).y;
        let lines = (self.wheel / self.cell.height).trunc();
        if lines != 0. {
            self.wheel -= self.cell.height * lines;
            match model.wheel_mode() {
                WheelMode::History => {
                    model.scroll(lines as i32);
                    self.refresh(false, None, cx);
                }
                mode => {
                    let (col, row) = self.cell_at(event.position);
                    self.write(&wheel_bytes(mode, lines as i32, col, row), cx);
                }
            }
        }
    }

    /// The grid cell under `at`, clamped to the grid.
    fn cell_at(&self, at: Point<Pixels>) -> (u16, u16) {
        let at = at - self.grid.origin;
        let col = ((at.x / self.cell.width).max(0.) as u16).min(self.size.cols - 1);
        let row = ((at.y / self.cell.height).max(0.) as u16).min(self.size.rows - 1);
        (col, row)
    }

    /// Starts (`start`) or extends the selection to the cell under `at`.
    fn select(&mut self, at: Point<Pixels>, start: bool, cx: &mut Context<Self>) {
        let Some(model) = &self.model else {
            return;
        };
        let (col, row) = self.cell_at(at);
        let right = ((at.x - self.grid.origin.x) / self.cell.width) - col as f32 >= 0.5;
        if start {
            model.select(col, row, right);
        } else {
            model.select_to(col, row, right);
        }
        self.refresh(false, None, cx);
    }

    /// Scrolls `lines` up into the history and selects visible row `row` (screenshots).
    #[cfg(feature = "screenshot")]
    pub fn show_history(&mut self, lines: i32, row: u16, cx: &mut Context<Self>) {
        if let Some(model) = &self.model {
            model.scroll(lines);
            model.select(0, row, false);
            model.select_to(self.size.cols - 1, row, true);
        }
        self.refresh(false, None, cx);
    }

    /// ⌘C (ctrl-shift-c elsewhere): the selection to the clipboard.
    fn copy(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.model.as_ref().and_then(TerminalModel::selected_text) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }
}

/// The terminal's ground: the recessed fill (C's `paper-4`) in either theme.
pub(crate) fn ground(cx: &App) -> Hsla {
    aurora::noite(cx).blend(aurora::vidro(cx))
}

/// Blocks and Powerline arrows continue the fill beside them: a run of them is a shape, not text.
fn is_shape(text: &str) -> bool {
    text.contains(|c| matches!(c, '\u{2580}'..='\u{259f}' | '\u{e0b0}'..='\u{e0d7}'))
        && !text.contains(char::is_alphanumeric)
}

/// The terminal's colours, read from the theme.
struct Scheme {
    text: Hsla,
    ground: Hsla,
    ansi: [Hsla; 16],
}

impl Scheme {
    fn new(cx: &App) -> Self {
        let (theme, ground) = (cx.theme(), ground(cx));
        let (text, strong, frame) = (aurora::tinta_2(cx), aurora::tinta(cx), aurora::frame(cx));
        // Inks and grounds trade places between dark and light themes: black is the darker of the
        // two and white the lighter. Bright black, the usual dim text, is the faint ink.
        let darker = |a: Hsla, b: Hsla| if a.l < b.l { a } else { b };
        let lighter = |a: Hsla, b: Hsla| if a.l < b.l { b } else { a };
        let ansi = [
            darker(frame, strong),
            theme.red,
            theme.green,
            theme.yellow,
            theme.blue,
            theme.magenta,
            theme.cyan,
            lighter(frame, text),
            aurora::nevoa_2(cx),
            theme.red_light,
            theme.green_light,
            theme.yellow_light,
            theme.blue_light,
            theme.magenta_light,
            theme.cyan_light,
            lighter(aurora::noite(cx), strong),
        ];
        // An imported theme's inks may be translucent: as they look on the ground.
        Self {
            text: ground.blend(text),
            ground,
            ansi: ansi.map(|c| ground.blend(c)),
        }
    }

    fn color(&self, color: CellColor) -> Hsla {
        match color {
            CellColor::Text => self.text,
            CellColor::Ground => self.ground,
            CellColor::Ansi(i) => self.ansi[usize::from(i)],
            CellColor::Rgb(r, g, b) => rgb(u32::from_be_bytes([0, r, g, b])).into(),
        }
    }

    /// `color` as the ink of `text` on `fill`. No single black or blue reads both on the ground
    /// and on a coloured badge, so one of the theme's colours that does not read here moves
    /// towards the theme's black or white until it does. An exact colour is the program's choice.
    fn ink(&self, color: CellColor, fill: Hsla, text: &str) -> Hsla {
        let own = self.color(color);
        let reads = |c: &Hsla| contrast(*c, fill) >= READABLE;
        if matches!(color, CellColor::Rgb(..)) || reads(&own) || is_shape(text) {
            return own;
        }
        // On a mid tone only pure black or white may read.
        let ends = [self.ansi[0], self.ansi[15], black(), white()];
        let end = ends.into_iter().find(reads).unwrap_or(own);
        (1..20)
            .map(|step| own.blend(end.alpha(step as f32 / 20.)))
            .find(reads)
            .unwrap_or(end)
    }

    /// A run's text and background; `None` is the ground. An inverted run swaps what would show,
    /// so a selection is as visible as the text under it.
    fn paint(&self, run: &CellRun) -> (Hsla, Option<Hsla>) {
        let fill = self.color(run.bg);
        let ink = self.ink(run.fg, fill, &run.text);
        let (ink, under) = match run.inverse {
            true => (self.ink(run.bg, ink, &run.text), Some(ink)),
            false => (ink, (run.bg != CellColor::Ground).then_some(fill)),
        };
        match run.dim {
            true => (faint(ink, under.unwrap_or(self.ground)), under),
            false => (ink, under),
        }
    }
}

/// Dim text: `ink` up to 45% of the way to the `fill` under it, while it still reads.
fn faint(ink: Hsla, fill: Hsla) -> Hsla {
    (1..=9)
        .rev()
        .map(|step| ink.blend(fill.alpha(step as f32 / 20.)))
        .find(|c| contrast(*c, fill) >= READABLE)
        .unwrap_or(ink)
}

/// The whole cells that fit in `area`.
fn cells(area: Size<Pixels>, cell: Size<Pixels>) -> GridSize {
    GridSize {
        cols: (area.width / cell.width).floor().max(2.) as u16,
        rows: (area.height / cell.height).floor().max(1.) as u16,
    }
}

/// The run as it shows when nothing is selected.
fn unselected(run: &CellRun) -> CellRun {
    CellRun {
        inverse: run.inverse != run.selected,
        selected: false,
        ..run.clone()
    }
}

/// Nothing shows on the row.
fn blank(row: &[CellRun]) -> bool {
    row.iter().all(|run| {
        run.text.trim().is_empty() && run.bg == CellColor::Ground && !run.inverse && !run.underline
    })
}

/// What a grid is drawn with: the theme's colours, the terminal's font and one cell's size.
struct Look {
    scheme: Scheme,
    font: Font,
    font_size: Pixels,
    cell: Size<Pixels>,
}

impl Look {
    fn new(cx: &App) -> Self {
        let (family, font_size) = fonts::terminal(cx);
        let font = Font {
            features: fonts::mono_features(cx),
            ..font(family)
        };
        let text_system = cx.text_system();
        let cell_width = text_system
            .advance(text_system.resolve_font(&font), font_size, 'm')
            .map_or(px(8.), |advance| advance.width);
        Self {
            scheme: Scheme::new(cx),
            font,
            font_size,
            cell: size(cell_width, (font_size * 1.4).round()),
        }
    }

    /// The ground, its margins and the text's style: what the grid goes in.
    fn ground(&self) -> Div {
        div()
            .size_full()
            .p_2()
            .bg(self.scheme.ground)
            .text_color(self.scheme.text)
            .font_family(self.font.family.clone())
            .text_size(self.font_size)
            .line_height(self.cell.height)
            .whitespace_nowrap()
            .overflow_hidden()
    }

    fn row(&self, row: &[CellRun]) -> Div {
        let mut text = String::new();
        let runs: Vec<TextRun> = row
            .iter()
            .map(|run| {
                text.push_str(&run.text);
                let (color, background_color) = self.scheme.paint(run);
                TextRun {
                    len: run.text.len(),
                    font: Font {
                        weight: if run.bold {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        },
                        style: if run.italic {
                            FontStyle::Italic
                        } else {
                            FontStyle::Normal
                        },
                        ..self.font.clone()
                    },
                    color,
                    background_color,
                    underline: run.underline.then(|| UnderlineStyle {
                        thickness: px(1.),
                        ..Default::default()
                    }),
                    strikethrough: None,
                }
            })
            .collect();
        div()
            .h(self.cell.height)
            .child(StyledText::new(text).with_runs(runs))
    }

    /// A block while focused, an outline otherwise; drawn first so the glyph stays on top.
    fn cursor(&self, (col, row): (u16, u16), focused: bool) -> Div {
        let cell = div()
            .absolute()
            .left(self.cell.width * col as f32)
            .top(self.cell.height * row as f32)
            .w(self.cell.width)
            .h(self.cell.height);
        let ink = self.scheme.text.opacity(0.5);
        if focused {
            cell.bg(ink)
        } else {
            cell.border_1().border_color(ink)
        }
    }
}

impl EventEmitter<TerminalChanged> for TerminalView {}
impl EventEmitter<TerminalExited> for TerminalView {}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::new(cx);
        let focused = self.focus.is_focused(window);
        let cursor = self.cursor().map(|at| look.cursor(at, focused));
        let rows: Vec<Div> = (self.grid().rows.iter()).map(|row| look.row(row)).collect();
        let notice = self.notice(cx);
        let view = cx.entity();
        let cell = look.cell;
        let fit = canvas(
            move |bounds, _, cx| view.update(cx, |t, cx| t.fit(bounds, cell, cx)),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        look.ground()
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, event: &MouseDownEvent, window, cx| {
                    t.activate(window, cx);
                    t.select(event.position, true, cx);
                }),
            )
            .on_mouse_move(cx.listener(|t, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    t.select(event.position, false, cx);
                }
            }))
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .child(fit)
                    .children(cursor)
                    .children(rows)
                    .children(notice),
            )
    }
}

#[cfg(all(test, unix))]
mod tests {
    use gpui_kit::component::v_flex;
    use gpui_kit::test::TestEventExt as _;
    use gpui_kit::{
        AppContext as _, Bounds, ClipboardItem, Context, Entity, FocusHandle,
        InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels,
        Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext, VisualTestContext, Window,
        div, point, px,
    };
    use wai_settings::{Settings, ThemeChoice, ThemeSettings};

    use std::{cell::Cell, path::Path, rc::Rc};

    use super::CellColor::{self, Ansi, Ground, Rgb, Text};
    use super::{
        CellRun, EXITED, Look, READABLE, Scheme, TerminalChanged, TerminalView, WheelMode, blank,
        contrast,
    };
    use crate::aurora::hex;
    use crate::workspace::tests::{open, wait_until};
    use crate::{app, appearance};

    /// The scheme of the theme `name` (`dir/themes` holds the imported ones).
    fn scheme(
        name: &str,
        mode: ThemeChoice,
        dir: Option<&Path>,
        cx: &mut TestAppContext,
    ) -> Scheme {
        let settings = Settings {
            theme: ThemeSettings {
                mode,
                light: Some(name.into()),
                dark: Some(name.into()),
                ..Default::default()
            },
            ..Default::default()
        };
        cx.update(|cx| {
            app::init(&settings, cx);
            appearance::apply(&settings, dir, &[], None, cx);
            Scheme::new(cx)
        })
    }

    fn run(text: &str, fg: CellColor, bg: CellColor, inverse: bool) -> CellRun {
        CellRun {
            text: text.into(),
            fg,
            bg,
            inverse,
            selected: false,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
        }
    }

    const TITANIUM: [(&str, ThemeChoice); 2] = [
        ("wai Titanium", ThemeChoice::Dark),
        ("wai Titanium Light", ThemeChoice::Light),
    ];

    /// The 16 on the ground, and on each other as badges do (black on green, white on red), also
    /// inverted; a selection stands out from the ground.
    #[gpui_kit::test]
    fn theme_text_reads_on_its_background(cx: &mut TestAppContext) {
        let aurora = [
            ("wai Aurora", ThemeChoice::Dark),
            ("wai Aurora Light", ThemeChoice::Light),
        ];
        for (name, mode) in TITANIUM.into_iter().chain(aurora) {
            let s = scheme(name, mode, None, cx);
            let ansi = || (0..16).map(Ansi);
            for fg in ansi().chain([Text]) {
                for bg in ansi().chain([Ground, Rgb(0x80, 0x80, 0x80)]) {
                    for inverse in [false, true] {
                        let (text, fill) = s.paint(&run("x", fg, bg, inverse));
                        let ratio = contrast(text, fill.unwrap_or(s.ground));
                        assert!(ratio >= READABLE, "{name}: {fg:?} on {bg:?}: {ratio}");
                    }
                }
                let (_, selection) = s.paint(&run(" ", fg, Ground, true));
                assert!(contrast(selection.unwrap(), s.ground) >= READABLE);
            }
        }
    }

    /// Dim text is fainter than plain text, on the ground and inverted, and still reads.
    #[gpui_kit::test]
    fn dim_text_is_fainter_and_reads(cx: &mut TestAppContext) {
        for (name, mode) in TITANIUM {
            let s = scheme(name, mode, None, cx);
            for (fg, inverse) in [
                (Text, false),
                (Text, true),
                (Ansi(1), false),
                (Ansi(4), false),
            ] {
                let plain = run("x", fg, Ground, inverse);
                let dim = CellRun {
                    dim: true,
                    ..plain.clone()
                };
                let ((ink, under), (faint, same)) = (s.paint(&plain), s.paint(&dim));
                assert_eq!(under, same);
                let ground = under.unwrap_or(s.ground);
                let (full, less) = (contrast(ink, ground), contrast(faint, ground));
                assert!(
                    less >= READABLE && less < full,
                    "{name}: {fg:?}: {less} of {full}"
                );
            }
        }
    }

    /// Black, bright black, white, bright white: dark to light in both themes, as painted too.
    #[gpui_kit::test]
    fn greys_go_from_dark_to_light(cx: &mut TestAppContext) {
        for (name, mode) in TITANIUM {
            let s = scheme(name, mode, None, cx);
            let greys = [0, 8, 7, 15].map(Ansi);
            let painted = greys.map(|c| s.paint(&run("x", c, Ground, false)).0.l);
            for l in [greys.map(|c| s.color(c).l), painted] {
                assert!(l.windows(2).all(|w| w[0] < w[1]), "{name}: {l:?}");
            }
        }
    }

    #[gpui_kit::test]
    fn runs_paint_what_they_mean(cx: &mut TestAppContext) {
        for (name, mode) in TITANIUM {
            let s = scheme(name, mode, None, cx);
            let paint = |text, fg, bg, inverse| s.paint(&run(text, fg, bg, inverse));
            assert_eq!(paint("x", Text, Ground, false), (s.text, None));
            assert_eq!(paint("x", Text, Ground, true), (s.ground, Some(s.text)));
            // An exact colour is painted as asked, never taken for a default it equals.
            let (fg, bg) = (Rgb(0xee, 0xee, 0xef), Rgb(0x1e, 0x1e, 0x1f));
            assert_eq!(
                hex(s.color(fg)) >> 8,
                u32::from_be_bytes([0, 0xee, 0xee, 0xef])
            );
            assert_eq!(paint("x", fg, Ground, false), (s.color(fg), None));
            assert_eq!(paint("x", fg, bg, false), (s.color(fg), Some(s.color(bg))));
            // A Powerline arrow keeps the colour of the segment it ends.
            let arrow = paint("\u{e0b0}", Ansi(4), Ansi(2), false);
            assert_eq!(arrow, (s.color(Ansi(4)), Some(s.color(Ansi(2)))));
        }
    }

    /// A Zed theme's `terminal.ansi.*`: each of the 12 hues lands on its own number.
    #[gpui_kit::test]
    fn imported_theme_sets_the_ansi_colors(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("themes")).unwrap();
        let mut style = serde_json::json!({"background": "#ffffff", "text": "#000000"});
        let hues = ["red", "green", "yellow", "blue", "magenta", "cyan"];
        for (n, hue) in (1..).zip(hues) {
            style[format!("terminal.ansi.{hue}")] = format!("#0000{n}0").into();
            style[format!("terminal.ansi.bright_{hue}")] = format!("#{n}00000").into();
        }
        let theme = serde_json::json!({"name": "Mine", "appearance": "light", "style": style});
        let set = serde_json::json!({"name": "s", "themes": [theme]}).to_string();
        std::fs::write(dir.path().join("themes/mine.json"), set).unwrap();
        let s = scheme("Mine", ThemeChoice::Light, Some(dir.path()), cx);
        for n in 1..=6 {
            for (ansi, want) in [(n, Rgb(0, 0, n << 4)), (n + 8, Rgb(n << 4, 0, 0))] {
                let (text, _) = s.paint(&run("x", Ansi(ansi), Ground, false));
                assert_eq!(hex(text), hex(s.color(want)), "{ansi}");
            }
        }
    }

    /// The visible row holding `text`, and where in it.
    fn find(
        terminal: &Entity<TerminalView>,
        text: &str,
        cx: &mut VisualTestContext,
    ) -> Option<(usize, usize)> {
        terminal.read_with(cx, |t, _| {
            t.grid().rows.iter().enumerate().find_map(|(row, runs)| {
                let line: String = runs.iter().map(|run| run.text.as_str()).collect();
                line.find(text).map(|col| (row, col))
            })
        })
    }

    #[gpui_kit::test]
    fn wheel_scrolls_back_through_history(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        cx.simulate_input("seq 1 200");
        cx.simulate_keystrokes("enter");
        // Not "200": the typed command shows it at once.
        wait_until(cx, "the output", |cx| find(&terminal, "199", cx).is_some());

        let bounds = cx.debug_bounds("shell").expect("terminal drawn");
        cx.simulate_event(ScrollEvent {
            position: bounds.center(),
            delta: ScrollDelta::Lines(point(0., 3.)),
            ..Default::default()
        });
        assert_eq!(terminal.read_with(cx, |t, _| t.grid().display_offset), 3);

        // Typing goes back to the bottom.
        cx.simulate_input("x");
        assert_eq!(terminal.read_with(cx, |t, _| t.grid().display_offset), 0);
    }

    /// Scrolls one line up over the grid.
    fn wheel_up(cx: &mut VisualTestContext) {
        let bounds = cx.debug_bounds("shell").expect("terminal drawn");
        cx.simulate_event(ScrollEvent {
            position: bounds.center(),
            delta: ScrollDelta::Lines(point(0., 1.)),
            ..Default::default()
        });
    }

    #[gpui_kit::test]
    fn wheel_in_the_alternate_screen_sends_arrows(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        cx.simulate_input("printf '\\033[?1049h'; cat");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the alternate screen", |cx| {
            terminal.read_with(cx, |t, _| {
                t.model.as_ref().unwrap().wheel_mode() != WheelMode::History
            })
        });
        wheel_up(cx);
        wait_until(cx, "the arrow echoed", |cx| {
            find(&terminal, "^[[A", cx).is_some()
        });
    }

    #[gpui_kit::test]
    fn wheel_in_mouse_mode_sends_reports(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        cx.simulate_input("printf '\\033[?1000h\\033[?1006h'; cat");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the mouse mode", |cx| {
            terminal.read_with(cx, |t, _| {
                t.model.as_ref().unwrap().wheel_mode() != WheelMode::History
            })
        });
        wheel_up(cx);
        wait_until(cx, "the report echoed", |cx| {
            find(&terminal, "^[[<64;", cx).is_some()
        });
    }

    /// R41: output that comes while scrolled up moves the view with it, ahead of the snapshot
    /// until the next redraw; typing still lands at the bottom.
    #[gpui_kit::test]
    fn typing_returns_to_the_bottom_past_new_output(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        cx.simulate_input("seq 1 200");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the output", |cx| find(&terminal, "199", cx).is_some());
        let bounds = cx.debug_bounds("shell").expect("terminal drawn");
        cx.simulate_event(ScrollEvent {
            position: bounds.center(),
            delta: ScrollDelta::Lines(point(0., 3.)),
            ..Default::default()
        });
        assert_eq!(terminal.read_with(cx, |t, _| t.grid().display_offset), 3);

        // More output, straight to the shell; the view's tasks do not run meanwhile.
        let offset = |cx: &mut VisualTestContext| {
            terminal.read_with(cx, |t, _| {
                t.model.as_ref().unwrap().snapshot().display_offset
            })
        };
        terminal.read_with(cx, |t, _| t.model.as_ref().unwrap().write(b"seq 1 50\r"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while offset(cx) < 50 {
            assert!(std::time::Instant::now() < deadline, "no new output");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        cx.simulate_input("x");
        assert_eq!(terminal.read_with(cx, |t, _| t.grid().display_offset), 0);
    }

    #[gpui_kit::test]
    fn drag_selects_and_copy_takes_the_selection(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        cx.simulate_input("printf wai-%s sel");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the output", |cx| {
            find(&terminal, "wai-sel", cx).is_some()
        });
        let (row, col) = find(&terminal, "wai-sel", cx).unwrap();
        // The panel's slide moves the grid until it ends.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(200));
        cx.run_until_parked();
        cx.update(gpui_kit::test::TestWindowExt::render_frame);

        // From the left half of `w` to the right half of `l`.
        let (grid, cell) = terminal.read_with(cx, |t, _| (t.grid, t.cell));
        let at = |col: f32| {
            point(
                grid.origin.x + cell.width * col,
                grid.origin.y + cell.height * (row as f32 + 0.5),
            )
        };
        let (from, to) = (at(col as f32 + 0.2), at(col as f32 + 6.8));
        cx.update(|window, cx| {
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(to, Some(MouseButton::Left), cx);
            window.pointer_up(to, MouseButton::Left, cx);
        });
        let copy = if cfg!(target_os = "macos") {
            "cmd-c"
        } else {
            "ctrl-shift-c"
        };
        cx.simulate_keystrokes(copy);

        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("wai-sel"));
    }

    #[gpui_kit::test]
    fn terminal_view_shows_shell_output(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());

        cx.simulate_keystrokes("ctrl-`");
        cx.simulate_input("printf wai-%s ok");
        cx.simulate_keystrokes("enter");

        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        wait_until(cx, "the shell output", |cx| {
            terminal.read_with(cx, |t, _| {
                t.grid().rows.iter().any(|row| {
                    let text: String = row.iter().map(|run| run.text.as_str()).collect();
                    text.contains("wai-ok")
                })
            })
        });
    }

    #[gpui_kit::test]
    fn paste_writes_clipboard_to_shell(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));

        cx.write_to_clipboard(ClipboardItem::new_string("printf wai-%s pasted".into()));
        let paste = if cfg!(target_os = "macos") {
            "cmd-v"
        } else {
            "ctrl-shift-v"
        };
        cx.simulate_keystrokes(paste);
        cx.simulate_keystrokes("enter");

        wait_until(cx, "the pasted command's output", |cx| {
            terminal.read_with(cx, |t, _| {
                t.grid().rows.iter().any(|row| {
                    let text: String = row.iter().map(|run| run.text.as_str()).collect();
                    text.contains("wai-pasted")
                })
            })
        });
    }

    #[gpui_kit::test]
    fn title_is_kept_and_announced(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        let changes = Rc::new(Cell::new(0));
        let seen = changes.clone();
        cx.update(|_, cx| {
            cx.subscribe(&terminal, move |_, _: &TerminalChanged, _| {
                seen.set(seen.get() + 1)
            })
            .detach()
        });
        cx.simulate_input(r"printf '\033]0;hello\007'");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the title", |cx| {
            terminal.read_with(cx, |t, _| t.title() == Some("hello"))
        });
        assert_eq!(changes.get(), 1);
    }

    /// A shell that exits starts again on the next show, in the project open by then.
    #[gpui_kit::test]
    fn exited_shell_restarts_in_current_project(cx: &mut TestAppContext) {
        cx.executor().allow_parking(); // the shell is a real process
        let (workspace, cx) = open(cx, Settings::default());
        cx.simulate_keystrokes("ctrl-`");
        let terminal = workspace.read_with(cx, |w, _| w.terminal().cloned().expect("first toggle"));
        let project = std::env::temp_dir().join(format!("wai-cwd-{}", std::process::id()));
        std::fs::create_dir_all(&project).unwrap();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.set_project(project.clone(), window, cx))
        });
        // Switching tabs moves focus to the new tab's pane.
        cx.simulate_keystrokes("ctrl-` ctrl-`");

        cx.simulate_input("exit");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the exit notice", |cx| {
            terminal.read_with(cx, |t, _| t.notice.as_deref() == Some(EXITED))
        });
        assert!(terminal.read_with(cx, |t, _| t.model.is_none()));

        cx.simulate_keystrokes("ctrl-` ctrl-`");
        terminal.read_with(cx, |t, _| {
            assert!(t.model.is_some() && t.notice.is_none(), "a new shell runs");
        });
        cx.simulate_input("touch wai-cwd");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "a file in the new project", |_| {
            project.join("wai-cwd").exists()
        });
        std::fs::remove_dir_all(&project).ok();
    }

    /// What a peek draws: the still in a box 400 px wide and `rows` high, the focus elsewhere;
    /// the view itself above it if `live`.
    struct Peek {
        terminal: Entity<TerminalView>,
        rows: f32,
        live: bool,
        focus: FocusHandle,
    }

    impl Render for Peek {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let height = Look::new(cx).cell.height * self.rows + window.rem_size();
            let live = self.live.then(|| {
                div()
                    .debug_selector(|| "live".into())
                    .h(px(300.))
                    .child(self.terminal.clone())
            });
            v_flex()
                .child(div().size_4().track_focus(&self.focus))
                .children(live)
                .child(
                    div()
                        .debug_selector(|| "peek".into())
                        .w(px(400.))
                        .h(height)
                        .child(self.terminal.read(cx).still(cx)),
                )
        }
    }

    /// A `Peek` alone in a window, its shell running `command`.
    fn peek<'a>(
        rows: f32,
        live: bool,
        command: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Peek>,
        Entity<TerminalView>,
        &'a mut VisualTestContext,
    ) {
        cx.executor().allow_parking(); // the shell is a real process
        cx.update(|cx| app::init(&Settings::default(), cx));
        let (window, peek) = cx
            .update(|cx| {
                gpui_kit::open_window(Default::default(), cx, |window, cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    let terminal = cx.new(|cx| {
                        TerminalView::new(Some("/bin/sh".into()), std::env::temp_dir(), cx)
                    });
                    terminal.update(cx, |t, cx| t.ensure_started(cx));
                    cx.new(|_| Peek {
                        terminal,
                        rows,
                        live,
                        focus,
                    })
                })
            })
            .expect("open window");
        let cx = Box::leak(Box::new(VisualTestContext::from_window(window, cx)));
        let terminal = peek.read_with(cx, |p, _| p.terminal.clone());
        write(&terminal, command, cx);
        (peek, terminal, cx)
    }

    /// Where the grid of the view in the box `name` goes: inside the ground's margins, half a rem
    /// each, which the layout rounds to half pixels.
    fn grid_in(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        let margin = cx.update(|window, _| window.rem_size().round() / 2.);
        cx.debug_bounds(name).expect("drawn").inset(margin)
    }

    /// Types `line` straight to the shell.
    fn write(terminal: &Entity<TerminalView>, line: &str, cx: &mut VisualTestContext) {
        let line = format!("{line}\r");
        terminal.read_with(cx, |t, _| t.model.as_ref().unwrap().write(line.as_bytes()));
    }

    /// The columns and rows of the shell's grid.
    fn grid_size(terminal: &Entity<TerminalView>, cx: &mut VisualTestContext) -> (usize, usize) {
        terminal.read_with(cx, |t, _| {
            let grid = t.grid();
            let cols = grid.rows[0].iter().map(|run| run.text.chars().count());
            (cols.sum(), grid.rows.len())
        })
    }

    #[gpui_kit::test]
    fn a_still_shows_the_last_rows_and_follows_the_shell(cx: &mut TestAppContext) {
        // `cat` waits at the end, so no prompt comes.
        let (_, terminal, cx) = peek(5., false, "echo first; cat", cx);
        // The box has 5 rows of the grid's 24: the blank ones under the text do not count.
        wait_until(cx, "the first rows", |cx| {
            cx.debug_bounds("still first").is_some()
        });

        write(&terminal, "\u{4}seq 1 200; cat", cx);
        wait_until(cx, "the last rows", |cx| {
            cx.debug_bounds("still 200").is_some()
        });
        let grid = grid_in("peek", cx);
        let row = |text, cx: &mut VisualTestContext| cx.debug_bounds(text);
        // Four numbers and the cursor's row, whole.
        assert_eq!(row("still 196", cx), None);
        assert_eq!(row("still 197", cx).unwrap().origin, grid.origin);
        let last = row("still 200", cx).unwrap();
        assert_eq!(last.bottom() + last.size.height, grid.bottom());

        // Nothing else in the window redraws it.
        write(&terminal, "more", cx);
        wait_until(cx, "the new row", |cx| row("still more", cx).is_some());
        assert_eq!(grid_size(&terminal, cx), (80, 24));
    }

    #[gpui_kit::test]
    fn a_still_beside_the_live_view_leaves_it_alone(cx: &mut TestAppContext) {
        let (peek, terminal, cx) = peek(5., true, "cat", cx);
        cx.run_until_parked();
        let live = grid_in("live", cx);
        let fitted = terminal.read_with(cx, |t, _| {
            assert_eq!(t.grid, live, "the mouse is mapped by the live view's place");
            t.size
        });
        let size = (fitted.cols.into(), fitted.rows.into());
        assert!(size.0 > 80, "the window is wider than the peek: {size:?}");
        assert_eq!(grid_size(&terminal, cx), size);

        // The strip closes and the still stays.
        peek.update(cx, |p, cx| {
            p.live = false;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("live"), None);
        assert_eq!(grid_size(&terminal, cx), size);
    }

    #[gpui_kit::test]
    fn a_still_takes_no_input_and_no_focus(cx: &mut TestAppContext) {
        // The program asks for the mouse: over the live view the wheel writes to it.
        let command = "printf '\\033[?1000h\\033[?1006h'; cat";
        let (peek, terminal, cx) = peek(5., true, command, cx);
        wait_until(cx, "the mouse mode", |cx| {
            terminal.read_with(cx, |t, _| {
                t.model.as_ref().unwrap().wheel_mode() != WheelMode::History
            })
        });
        let box_ = cx.debug_bounds("peek").unwrap();
        let (from, to) = (box_.origin + point(px(12.), px(12.)), box_.center());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.simulate_event(ScrollEvent {
            position: to,
            delta: ScrollDelta::Lines(point(0., 3.)),
            ..Default::default()
        });
        cx.simulate_keystrokes("x enter");
        cx.update(|window, cx| assert!(peek.read(cx).focus.is_focused(window)));
        terminal.read_with(cx, |t, _| {
            assert_eq!(t.model.as_ref().unwrap().selected_text(), None);
        });

        // What the shell got since is this line alone: once as typed, once from `cat`.
        write(&terminal, "end", cx);
        wait_until(cx, "the line echoed", |cx| {
            let rows = terminal.read_with(cx, |t, _| t.grid().rows.clone());
            let text = |row: &Vec<CellRun>| row.iter().map(|r| r.text.as_str()).collect::<String>();
            rows.iter().filter(|row| text(row).trim() == "end").count() == 2
        });
        assert_eq!(find(&terminal, "^[", cx), None);
    }

    #[gpui_kit::test]
    fn an_exited_shell_says_so_in_a_still(cx: &mut TestAppContext) {
        // `exit` would write a line of its own in some shells.
        let (_, terminal, cx) = peek(5., false, "seq 1 200; exec true", cx);
        wait_until(cx, "the exit notice", |cx| {
            terminal.read_with(cx, |t, _| t.notice.as_deref() == Some(EXITED))
        });
        let grid = grid_in("peek", cx);
        let notice = cx.debug_bounds("terminal-notice").unwrap();
        assert_eq!(notice.bottom(), grid.bottom());
        // It covers the cursor's row, not the last thing written.
        let last = cx.debug_bounds("still 200").expect("the last screen stays");
        assert_eq!(last.bottom(), notice.top());
    }

    /// Selected text looks as it did before, beside reverse video too.
    #[gpui_kit::test]
    fn a_still_leaves_the_selection_out(cx: &mut TestAppContext) {
        let (_, terminal, cx) = peek(5., false, "printf 'a\\033[7mb\\033[0mc'; cat", cx);
        wait_until(cx, "the row", |cx| cx.debug_bounds("still abc").is_some());
        terminal.read_with(cx, |t, _| {
            let (before, model) = (t.written(), t.model.as_ref().unwrap());
            model.select(0, 0, false);
            model.select_to(79, 23, true);
            t.stale.set(true);
            assert!(t.grid().rows.iter().flatten().all(|run| run.selected));
            assert_eq!(t.written(), before);
        });
    }

    #[test]
    fn a_blank_row_shows_nothing() {
        let plain = run("  ", Text, Ground, false);
        assert!(blank(std::slice::from_ref(&plain)));
        for seen in [
            run(" x", Text, Ground, false),
            run("  ", Text, Ansi(1), false),
            run("  ", Text, Ground, true),
            CellRun {
                underline: true,
                ..plain.clone()
            },
        ] {
            assert!(!blank(&[plain.clone(), seen.clone()]), "{seen:?}");
        }
    }
}
