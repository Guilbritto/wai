mod keys;
pub use keys::{WheelMode, key_to_bytes, paste_bytes, wheel_bytes};

use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    pub cols: u16,
    pub rows: u16,
}

/// What a run's colour means; the view paints it from the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellColor {
    /// The default text colour.
    Text,
    /// The default background: the terminal's own ground.
    Ground,
    /// An ANSI colour: 0 to 7 from black to white, 8 to 15 their bright forms.
    Ansi(u8),
    /// The exact colour a program asked for: truecolor, or the 256-colour cube and greys.
    Rgb(u8, u8, u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellRun {
    pub text: String,
    pub fg: CellColor,
    pub bg: CellColor,
    /// `fg` and `bg` show swapped: reverse video or the selection (one over the other cancels).
    pub inverse: bool,
    /// In the selection, which `inverse` counts already.
    pub selected: bool,
    pub bold: bool,
    /// Fainter than its colour (SGR 2).
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GridSnapshot {
    pub rows: Vec<Vec<CellRun>>,
    /// `(col, row)` of the visible cursor.
    pub cursor: Option<(u16, u16)>,
    /// How many lines the view is scrolled up into the history.
    pub display_offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    Wakeup,
    Title(String),
    Exited,
}

type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

fn send_bytes(w: &SharedWriter, bytes: &[u8]) {
    if let Ok(mut w) = w.lock() {
        let _ = w.write_all(bytes).and_then(|_| w.flush());
    }
}

/// Runs under the term lock, so it must never block: replies go to a writer
/// thread through an unbounded channel and events are queued for the reader
/// thread to forward after the lock is released.
#[derive(Clone)]
struct Listener {
    replies: std::sync::mpsc::Sender<String>,
    events: Arc<Mutex<Vec<TerminalEvent>>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let ev = match event {
            // Replies to cursor-position / device-attribute queries.
            Event::PtyWrite(text) => {
                let _ = self.replies.send(text);
                return;
            }
            Event::Title(t) => TerminalEvent::Title(t),
            Event::ResetTitle => TerminalEvent::Title(String::new()),
            Event::ChildExit(_) | Event::Exit => TerminalEvent::Exited,
            _ => return,
        };
        if let Ok(mut q) = self.events.lock() {
            q.push(ev);
        }
    }
}

pub struct TerminalModel {
    term: Arc<FairMutex<Term<Listener>>>,
    writer: SharedWriter,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

/// Lines kept above the screen.
const SCROLLBACK: usize = 10_000;

fn indexed(i: u8) -> CellColor {
    match i {
        0..=15 => CellColor::Ansi(i),
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            CellColor::Rgb(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        232..=255 => {
            let v = 8 + 10 * (i - 232);
            CellColor::Rgb(v, v, v)
        }
    }
}

fn resolve(color: Color) -> CellColor {
    match color {
        Color::Spec(c) => CellColor::Rgb(c.r, c.g, c.b),
        Color::Indexed(i) => indexed(i),
        Color::Named(NamedColor::Background) => CellColor::Ground,
        Color::Named(n) => match n as usize {
            i @ 0..=15 => CellColor::Ansi(i as u8),
            _ => CellColor::Text,
        },
    }
}

impl TerminalModel {
    pub fn spawn(
        shell: Option<&str>,
        cwd: &Path,
        size: GridSize,
        env: &[(String, String)],
    ) -> anyhow::Result<(TerminalModel, async_channel::Receiver<TerminalEvent>)> {
        let pair = native_pty_system().openpty(pty_size(size))?;
        let shell = shell
            .map(str::to_owned)
            .or_else(|| std::env::var("SHELL").ok())
            .unwrap_or_else(default_shell);
        let mut cmd = CommandBuilder::new(shell);
        // cmd.exe refuses a `\\?\` cwd ("UNC paths are not supported").
        cmd.cwd(dunce::simplified(cwd));
        cmd.env("TERM", "xterm-256color");
        for (name, value) in env {
            cmd.env(name, value);
        }
        let child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader()?;
        let writer: SharedWriter = Arc::new(Mutex::new(pair.master.take_writer()?));
        let (tx, rx) = async_channel::bounded(1);
        let (replies_tx, replies_rx) = std::sync::mpsc::channel::<String>();
        let events = Arc::new(Mutex::new(Vec::new()));
        let config = Config {
            scrolling_history: SCROLLBACK,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(
            config,
            &TermSize::new(size.cols as usize, size.rows as usize),
            Listener {
                replies: replies_tx,
                events: events.clone(),
            },
        )));
        let reply_writer = writer.clone();
        std::thread::spawn(move || {
            while let Ok(text) = replies_rx.recv() {
                send_bytes(&reply_writer, text.as_bytes());
            }
        });

        let thread_term = term.clone();
        std::thread::spawn(move || {
            let mut parser: Processor = Processor::new();
            let mut buf = [0u8; 16 * 1024];
            let mut exited = false;
            // Blocks on read; no polling.
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                parser.advance(&mut *thread_term.lock(), &buf[..n]);
                // Term lock is released here; blocking sends are safe now.
                let queued = std::mem::take(&mut *events.lock().unwrap());
                for ev in queued {
                    exited |= ev == TerminalEvent::Exited;
                    let _ = tx.send_blocking(ev);
                }
                // A full channel already holds a pending Wakeup: coalesce.
                let _ = tx.try_send(TerminalEvent::Wakeup);
            }
            if !exited {
                let _ = tx.send_blocking(TerminalEvent::Exited);
            }
        });

        Ok((
            TerminalModel {
                term,
                writer,
                master: Mutex::new(pair.master),
                child: Mutex::new(child),
            },
            rx,
        ))
    }

    pub fn write(&self, bytes: &[u8]) {
        send_bytes(&self.writer, bytes);
    }

    pub fn resize(&self, size: GridSize) {
        self.term
            .lock()
            .resize(TermSize::new(size.cols as usize, size.rows as usize));
        if let Ok(m) = self.master.lock() {
            let _ = m.resize(pty_size(size));
        }
    }

    /// A job other than the shell owns the pty's foreground. Always `false` off unix.
    pub fn busy(&self) -> bool {
        #[cfg(unix)]
        {
            let leader = self
                .master
                .lock()
                .ok()
                .and_then(|m| m.process_group_leader());
            let shell = self.child.lock().ok().and_then(|c| c.process_id());
            if let (Some(leader), Some(shell)) = (leader, shell) {
                return u32::try_from(leader).is_ok_and(|leader| leader != shell);
            }
        }
        false
    }

    /// Moves the view `lines` up into the history (down when negative), as far as it goes.
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    /// Back to the bottom, where the shell writes.
    pub fn scroll_to_bottom(&self) {
        self.term.lock().scroll_display(Scroll::Bottom);
    }

    /// Starts a selection at visible cell `(col, row)`; `right`: the pointer is on the cell's
    /// right half. A selection that never grows selects nothing.
    pub fn select(&self, col: u16, row: u16, right: bool) {
        let mut term = self.term.lock();
        let point = viewport_to_point(term.grid().display_offset(), cell(col, row));
        term.selection = Some(Selection::new(SelectionType::Simple, point, side(right)));
    }

    /// Moves the selection's end to visible cell `(col, row)`.
    pub fn select_to(&self, col: u16, row: u16, right: bool) {
        let mut term = self.term.lock();
        let point = viewport_to_point(term.grid().display_offset(), cell(col, row));
        if let Some(selection) = &mut term.selection {
            selection.update(point, side(right));
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.lock().selection_to_string()
    }

    pub fn app_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }

    /// What the wheel does now (alacritty's rule): mouse reports when the program asked for the
    /// mouse, arrows in the alternate screen, else wai's history.
    pub fn wheel_mode(&self) -> WheelMode {
        let mode = *self.term.lock().mode();
        if mode.intersects(TermMode::MOUSE_MODE) {
            WheelMode::Mouse {
                sgr: mode.contains(TermMode::SGR_MOUSE),
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            WheelMode::Arrows {
                app_cursor: mode.contains(TermMode::APP_CURSOR),
            }
        } else {
            WheelMode::History
        }
    }

    pub fn bracketed_paste(&self) -> bool {
        self.term.lock().mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn snapshot(&self) -> GridSnapshot {
        let term = self.term.lock();
        let grid = term.grid();
        let offset = grid.display_offset();
        let selection = term.selection.as_ref().and_then(|s| s.to_range(&term));
        let mut rows = Vec::with_capacity(grid.screen_lines());
        for r in 0..grid.screen_lines() {
            let line = Line(r as i32 - offset as i32);
            let mut runs: Vec<CellRun> = Vec::new();
            for c in 0..grid.columns() {
                let cell = &grid[line][Column(c)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                let (fg, bg) = (resolve(cell.fg), resolve(cell.bg));
                // Selected cells show inverted.
                let selected = selection.is_some_and(|s| s.contains(Point::new(line, Column(c))));
                let inverse = cell.flags.contains(Flags::INVERSE) != selected;
                let bold = cell.flags.contains(Flags::BOLD);
                let dim = cell.flags.contains(Flags::DIM);
                let italic = cell.flags.contains(Flags::ITALIC);
                let underline = cell.flags.intersects(Flags::ALL_UNDERLINES);
                match runs.last_mut() {
                    Some(l)
                        if l.fg == fg
                            && l.bg == bg
                            && l.inverse == inverse
                            && l.selected == selected
                            && l.bold == bold
                            && l.dim == dim
                            && l.italic == italic
                            && l.underline == underline =>
                    {
                        push_cell(&mut l.text, cell);
                    }
                    _ => {
                        let mut text = String::new();
                        push_cell(&mut text, cell);
                        runs.push(CellRun {
                            text,
                            fg,
                            bg,
                            inverse,
                            selected,
                            bold,
                            dim,
                            italic,
                            underline,
                        });
                    }
                }
            }
            rows.push(runs);
        }
        // Scrolled up, the cursor may be below the view.
        let p = grid.cursor.point;
        let row = p.line.0 + offset as i32;
        let shown = (0..grid.screen_lines() as i32).contains(&row);
        let cursor = (term.mode().contains(TermMode::SHOW_CURSOR) && shown)
            .then_some((p.column.0 as u16, row as u16));
        GridSnapshot {
            rows,
            cursor,
            display_offset: offset,
        }
    }
}

/// Kills the shell; closing the PTY (ConPTY on Windows) then ends the console programs it ran.
/// No job object on Windows, on purpose: an app the user started from the shell keeps running.
impl Drop for TerminalModel {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }
}

fn push_cell(text: &mut String, cell: &alacritty_terminal::term::cell::Cell) {
    text.push(cell.c);
    if let Some(z) = cell.zerowidth() {
        text.extend(z);
    }
}

fn cell(col: u16, row: u16) -> Point<usize> {
    Point::new(row as usize, Column(col as usize))
}

fn side(right: bool) -> Side {
    if right { Side::Right } else { Side::Left }
}

fn pty_size(s: GridSize) -> PtySize {
    PtySize {
        rows: s.rows,
        cols: s.cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn default_shell() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC").unwrap_or_else(|_| "powershell.exe".into())
    } else {
        "/bin/sh".into()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn spawn() -> (
        TerminalModel,
        async_channel::Receiver<TerminalEvent>,
        tempfile::TempDir,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let (m, rx) = TerminalModel::spawn(
            Some("/bin/sh"),
            dir.path(),
            GridSize { cols: 80, rows: 24 },
            &[],
        )
        .unwrap();
        (m, rx, dir)
    }

    fn wait_for(
        m: &TerminalModel,
        rx: &async_channel::Receiver<TerminalEvent>,
        pred: impl Fn(&GridSnapshot) -> bool,
    ) -> GridSnapshot {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snap = m.snapshot();
            if pred(&snap) {
                return snap;
            }
            assert!(Instant::now() < deadline, "timed out; grid: {snap:?}");
            let _ = rx.recv_blocking_timeout(deadline);
        }
    }

    #[test]
    fn wheel_mode_follows_the_screen() {
        let (m, _rx, _dir) = spawn();
        assert_eq!(m.wheel_mode(), WheelMode::History);
        // Waits on the mode itself: the echoed command line shows before the shell runs it.
        let deadline = Instant::now() + Duration::from_secs(10);
        let until = |mode| {
            while m.wheel_mode() != mode {
                assert!(Instant::now() < deadline, "never became {mode:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        m.write(b"printf '\\033[?1049h'\r");
        until(WheelMode::Arrows { app_cursor: false });
        m.write(b"printf '\\033[?1049l'\r");
        until(WheelMode::History);
        m.write(b"printf '\\033[?1000h\\033[?1006h'\r");
        until(WheelMode::Mouse { sgr: true });
        m.write(b"printf '\\033[?1000l'\r");
        until(WheelMode::History);
    }

    #[test]
    fn busy_follows_the_foreground_job() {
        let (m, _rx, _dir) = spawn();
        assert!(!m.busy());
        m.write(b"sleep 5\r");
        let poll = |want: bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while m.busy() != want {
                assert!(Instant::now() < deadline, "busy never became {want}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        poll(true);
        m.write(b"\x03");
        poll(false);
    }

    trait RecvDeadline {
        fn recv_blocking_timeout(&self, deadline: Instant) -> Option<TerminalEvent>;
    }
    impl RecvDeadline for async_channel::Receiver<TerminalEvent> {
        fn recv_blocking_timeout(&self, deadline: Instant) -> Option<TerminalEvent> {
            // Tests only: short sleep-and-try keeps the deadline honest.
            while Instant::now() < deadline {
                if let Ok(e) = self.try_recv() {
                    return Some(e);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None
        }
    }

    fn text(row: &[CellRun]) -> String {
        row.iter().map(|r| r.text.as_str()).collect()
    }

    #[test]
    fn title_does_not_block_snapshot() {
        let (m, rx, _d) = spawn();
        m.write(b"printf 'a\\033]0;wai-title\\007b'; printf 'again'\r");
        // Events are deliberately not drained; snapshot must still return.
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let m = std::sync::Arc::new(m);
        let m2 = m.clone();
        std::thread::spawn(move || {
            for _ in 0..50 {
                m2.snapshot();
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("snapshot blocked under term lock");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match rx.recv_blocking_timeout(deadline) {
                Some(TerminalEvent::Title(t)) => {
                    assert_eq!(t, "wai-title");
                    break;
                }
                Some(_) => {}
                None => panic!("no Title event"),
            }
        }
    }

    #[test]
    fn echo_reaches_grid() {
        let (m, rx, _d) = spawn();
        m.write(b"printf 'wai-%s' ok\r");
        wait_for(&m, &rx, |s| {
            s.rows.iter().any(|r| text(r).contains("wai-ok"))
        });
    }

    /// 10,000 lines of history: scrolling to the top shows where it starts, not line 1.
    #[test]
    fn scrollback_keeps_10000_lines() {
        let (m, rx, _d) = spawn();
        m.write(b"seq 1 12000\r");
        wait_for(&m, &rx, |s| {
            s.rows.iter().any(|r| text(r).trim() == "12000")
        });

        m.scroll(20_000);

        let snap = m.snapshot();
        assert_eq!(snap.display_offset, 10_000);
        let top: usize = text(&snap.rows[0]).trim().parse().expect("a number");
        assert!(top > 1, "the oldest lines are gone, top is {top}");
    }

    #[test]
    fn runs_merge_equal_styles() {
        let (m, rx, _d) = spawn();
        m.write(b"printf '\\033[31mRR\\033[0mxx'\r");
        let snap = wait_for(&m, &rx, |s| {
            s.rows.iter().any(|r| r.iter().any(|c| c.text == "RR"))
        });
        let row = snap
            .rows
            .iter()
            .find(|r| r.iter().any(|c| c.text == "RR"))
            .unwrap();
        let i = row.iter().position(|c| c.text == "RR").unwrap();
        assert_ne!(row[i].fg, row[i + 1].fg);
        assert_eq!(row[i].fg, CellColor::Ansi(1), "ANSI red");
        assert!(row[i + 1].text.starts_with("xx"));
    }

    #[test]
    fn colors_keep_their_meaning() {
        use CellColor::{Ansi, Ground, Rgb, Text};
        for (color, want) in [
            (Color::Named(NamedColor::Foreground), Text),
            (Color::Named(NamedColor::Background), Ground),
            (Color::Named(NamedColor::BrightWhite), Ansi(15)),
            // The 256 colors: the 16, the cube, the greys.
            (Color::Indexed(15), Ansi(15)),
            (Color::Indexed(16), Rgb(0, 0, 0)),
            (Color::Indexed(110), Rgb(0x87, 0xaf, 0xd7)),
            (Color::Indexed(231), Rgb(0xff, 0xff, 0xff)),
            (Color::Indexed(232), Rgb(0x08, 0x08, 0x08)),
            (Color::Indexed(255), Rgb(0xee, 0xee, 0xee)),
        ] {
            assert_eq!(resolve(color), want, "{color:?}");
        }
    }

    /// Reverse video, dim and the selection only mark a run: its colors stay what the program
    /// asked for. An exact color is never taken for a default, whatever its value.
    #[test]
    fn inverse_and_selection_keep_the_colors() {
        use CellColor::{Ansi, Ground, Rgb, Text};
        let (m, rx, _d) = spawn();
        m.write(b"printf 'pre\\033[7mINV\\033[0;2;31mDIM\\033[0;38;2;238;238;239;48;2;30;30;31mRGB\\033[0m'\r");
        // The row with the three words, and how each shows.
        let shown = |s: &GridSnapshot| {
            s.rows.iter().enumerate().find_map(|(row, runs)| {
                let [inv, dim, rgb] = ["INV", "DIM", "RGB"].map(|word| {
                    let run = runs.iter().find(|r| r.text == word)?;
                    assert_eq!(run.dim, word == "DIM");
                    Some((run.fg, run.bg, run.inverse, run.selected))
                });
                Some((row as u16, [inv?, dim?, rgb?]))
            })
        };
        let (row, plain) = shown(&wait_for(&m, &rx, |s| shown(s).is_some())).unwrap();
        let (fg, bg) = (Rgb(0xee, 0xee, 0xef), Rgb(0x1e, 0x1e, 0x1f));
        assert_eq!(
            plain,
            [
                (Text, Ground, true, false),
                (Ansi(1), Ground, false, false),
                (fg, bg, false, false)
            ]
        );

        // Selected text beside reverse video is a run of its own.
        m.select(0, row, false);
        m.select_to(2, row, true);
        assert_eq!(shown(&m.snapshot()), Some((row, plain)));

        m.select_to(79, row, true);
        let (_, selected) = shown(&m.snapshot()).unwrap();
        let inverted = plain.map(|(fg, bg, inverse, _)| (fg, bg, !inverse, true));
        assert_eq!(selected, inverted);
    }
}
