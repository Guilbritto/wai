//! The open projects: a tab each, what a hidden one keeps, which one a session belongs to, and the
//! project on screen: opening it, following a session's folder, watching its files, leaving it.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use wai_project::{FsChange, ProjectWatcher};
use wai_settings::{TabState, load_templates, shown};

use super::{MAX_PANES, Pane, Workspace};
use crate::app::{CloseProject, NextProject, OpenFolder, PrevProject, ReopenProject, ShowProject};
use crate::campo;
use crate::chat::{ChatSession, DraftView};
use crate::editor::{EditorPane, FileEditor};
use crate::git;
use crate::sidebar::{canonical, waits_for_you};
use crate::source_control::SETTLE;

/// How long a project rests on screen before what is costly to start again follows it: the
/// extensions, the MCP check, the merged worktrees.
pub(super) const STILL: Duration = Duration::from_secs(2);

/// What waits on the question about unsaved edits.
#[derive(Clone)]
pub(crate) enum Leave {
    Quit,
    Close,
    /// Closes the tab of this folder.
    Project(PathBuf),
    /// Closes every tab but this folder's.
    Others(PathBuf),
    /// Quit to install the staged update (asked about like a quit).
    Update,
}

/// The open projects.
#[derive(Default)]
pub(crate) struct Tabs {
    /// In their order on the bar.
    pub(crate) list: Vec<Tab>,
    /// The one on screen; `None` once every tab is closed.
    pub(crate) active: Option<usize>,
    /// The closed ones and the place each had, the last one closed at the end: their sessions go
    /// on, and one shown again brings its tab back.
    closed: Vec<(usize, Tab)>,
    /// Each open session's folder and the tab it belongs to, decided when it opens: it stays there
    /// when its worktree goes, or when a folder inside the project opens as another. A session
    /// that moves to another folder is decided again.
    sessions: RefCell<HashMap<EntityId, (PathBuf, PathBuf)>>,
    /// Where the folders of drafts and History belong.
    homes: RefCell<HashMap<PathBuf, Home>>,
    /// What the projects' files already said in this run: showing one again does not repeat it.
    told: HashSet<String>,
}

/// A project's tab, with what it keeps while it is hidden: the one on screen has its panes, its
/// focus and its work area in the `Workspace`.
pub(crate) struct Tab {
    /// The repository's main folder, else the folder itself. Canonical.
    pub(crate) folder: PathBuf,
    /// `Workspace::project`: this folder, or one of its worktrees or subfolders.
    project: PathBuf,
    pub(super) panes: Vec<Pane>,
    pub(super) focused: usize,
    pub(crate) area: Option<usize>,
    /// The files it had open in the last run or when it was closed, and the one showing: they open
    /// again when it shows.
    files: (Vec<PathBuf>, Option<PathBuf>),
}

/// Where a folder belongs.
#[derive(Debug)]
pub(crate) enum Home {
    /// The main folder of its repository.
    Tab(PathBuf),
    /// It is in no repository (its canonical path): the innermost tab around it, else its own.
    Plain(PathBuf),
}

impl Home {
    pub(crate) fn of(folder: &Path) -> Self {
        match git::main_checkout(folder) {
            Some(main) => Home::Tab(main),
            None => Home::Plain(canonical(folder)),
        }
    }
}

impl Tab {
    fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
            project: folder.to_path_buf(),
            panes: vec![Pane::Empty(None)],
            focused: 0,
            area: None,
            files: Default::default(),
        }
    }

    /// Takes the panes `gone` names out; the focus stays on its pane.
    fn drop(&mut self, gone: impl Fn(&Pane) -> bool) {
        while let Some(ix) = self.panes.iter().position(&gone) {
            self.panes.remove(ix);
            if self.focused > ix {
                self.focused -= 1;
            }
        }
        if self.panes.is_empty() {
            self.panes.push(Pane::Empty(None));
        }
        self.focused = self.focused.min(self.panes.len() - 1);
    }

    /// Its open files (`panes`: its own, wherever they are now) and the one showing, with those
    /// that wait to open again.
    fn files(&self, panes: &[Pane], cx: &App) -> (Vec<PathBuf>, Option<PathBuf>) {
        let (mut files, active) = open_files(panes, cx);
        let (waiting, last) = &self.files;
        for file in waiting {
            if !files.contains(file) {
                files.push(file.clone());
            }
        }
        (files, last.clone().or(active))
    }
}

impl Tabs {
    /// `project`'s tab, on screen.
    pub(super) fn new(project: &Path) -> Self {
        let mut tabs = Self::default();
        let folder = git::main_checkout(project).unwrap_or_else(|| project.to_path_buf());
        tabs.active = Some(tabs.open(&folder));
        tabs
    }

    pub(crate) fn shown(&self) -> Option<&Tab> {
        self.list.get(self.active?)
    }

    /// The tab of `folder`, a tab's own.
    pub(crate) fn at(&self, folder: &Path) -> Option<usize> {
        self.list.iter().position(|tab| tab.folder == folder)
    }

    /// `folder`'s tab, made at the end when it has none; a closed one comes back to its place.
    pub(super) fn open(&mut self, folder: &Path) -> usize {
        if let Some(ix) = self.at(folder) {
            return ix;
        }
        let closed = (self.closed.iter()).position(|(_, tab)| tab.folder == folder);
        let (ix, tab) = match closed {
            Some(at) => self.closed.remove(at),
            None => (self.list.len(), Tab::new(folder)),
        };
        let ix = ix.min(self.list.len());
        self.list.insert(ix, tab);
        if let Some(active) = self.active.filter(|active| *active >= ix) {
            self.active = Some(active + 1);
        }
        ix
    }

    /// Every tab but the one on screen, the closed ones too.
    pub(super) fn hidden(&self) -> impl Iterator<Item = &Tab> {
        let active = self.active;
        let open = (self.list.iter().enumerate()).filter(move |(ix, _)| Some(*ix) != active);
        let closed = self.closed.iter().map(|(_, tab)| tab);
        open.map(|(_, tab)| tab).chain(closed)
    }

    pub(crate) fn hidden_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        let active = self.active;
        let open = (self.list.iter_mut().enumerate()).filter(move |(ix, _)| Some(*ix) != active);
        let closed = self.closed.iter_mut().map(|(_, tab)| tab);
        open.map(|(_, tab)| tab).chain(closed)
    }

    /// Reads the folder of the tab that what runs in `folder` belongs to.
    fn with_home<R>(&self, folder: &Path, read: impl FnOnce(&Path) -> R) -> R {
        if !self.homes.borrow().contains_key(folder) {
            let home = Home::of(folder);
            self.homes.borrow_mut().insert(folder.to_path_buf(), home);
        }
        match &self.homes.borrow()[folder] {
            Home::Tab(folder) => read(folder),
            Home::Plain(folder) => {
                let tabs = self
                    .list
                    .iter()
                    .chain(self.closed.iter().map(|(_, tab)| tab));
                let around = tabs.map(|tab| tab.folder.as_path());
                let around = around.filter(|tab| folder.starts_with(tab));
                read((around.max_by_key(|tab| tab.as_os_str().len())).unwrap_or(folder))
            }
        }
    }

    pub(super) fn home(&self, folder: &Path) -> PathBuf {
        self.with_home(folder, Path::to_path_buf)
    }

    /// Reads the folder of the tab `session` belongs to. One whose project is gone from the disk
    /// gets no tab of its own: it stays in the one on screen when it opens.
    fn of<R>(&self, session: &Entity<ChatSession>, cx: &App, read: impl FnOnce(&Path) -> R) -> R {
        let cwd = &session.read(cx).cwd;
        let mut sessions = self.sessions.borrow_mut();
        let (at, tab) = sessions.entry(session.entity_id()).or_default();
        if at != cwd {
            self.homes.borrow_mut().remove(cwd);
            let home = self.home(cwd);
            let gone = !self.known(cwd) && !home.is_dir();
            let shown = self.shown().filter(|_| gone);
            (*at, *tab) = (cwd.clone(), shown.map_or(home, |tab| tab.folder.clone()));
        }
        read(tab)
    }

    /// `session` ended.
    pub(super) fn forget(&self, session: &Entity<ChatSession>) {
        self.sessions.borrow_mut().remove(&session.entity_id());
    }

    /// Whether what runs in `folder` belongs to the tab on screen.
    pub(crate) fn here(&self, folder: &Path) -> bool {
        let shown = self.shown();
        shown.is_some_and(|tab| self.with_home(folder, |home| home == tab.folder))
    }

    /// Whether `folder`'s project has a tab, open or closed.
    fn known(&self, folder: &Path) -> bool {
        self.with_home(folder, |home| {
            let mut closed = self.closed.iter();
            self.at(home).is_some() || closed.any(|(_, tab)| tab.folder == home)
        })
    }

    /// A tab was closed that `reopen_tab` brings back.
    pub(crate) fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Homes read off the UI thread.
    pub(crate) fn learn(&self, homes: HashMap<PathBuf, Home>) {
        self.homes.borrow_mut().extend(homes);
    }
}

/// The files open in `panes`, in order (a tool's output is none), and the one showing.
fn open_files(panes: &[Pane], cx: &App) -> (Vec<PathBuf>, Option<PathBuf>) {
    let Some(pane) = editor_of(panes).map(|pane| pane.read(cx)) else {
        return Default::default();
    };
    let kept = |tab: &Entity<FileEditor>| {
        let tab = tab.read(cx);
        (!tab.scratch).then(|| tab.path.clone())
    };
    let files = pane.tabs.iter().filter_map(kept).collect();
    (files, pane.tabs.get(pane.active).and_then(kept))
}

pub(super) fn editor_of(panes: &[Pane]) -> Option<&Entity<EditorPane>> {
    panes.iter().find_map(|pane| match pane {
        Pane::Editor(pane) => Some(pane),
        _ => None,
    })
}

/// The files open in `panes` with unsaved edits.
pub(super) fn edited<'a>(
    panes: impl IntoIterator<Item = &'a Pane>,
    cx: &App,
) -> Vec<Entity<FileEditor>> {
    let tabs = panes.into_iter().flat_map(|pane| match pane {
        Pane::Editor(pane) => pane.read(cx).tabs.clone(),
        _ => Vec::new(),
    });
    tabs.filter(|tab| tab.read(cx).dirty).collect()
}

/// The title of the dialog that asks before quitting or closing with `n` busy sessions.
pub(crate) fn still_working(n: usize) -> String {
    match n {
        1 => "1 session is still working".into(),
        n => format!("{n} sessions are still working"),
    }
}

/// Whether the batch names `path`, or lost track of what changed.
pub(super) fn touches(batch: &[FsChange], path: &Path) -> bool {
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| p == path),
    })
}

/// Whether the batch names something inside `dir`, or lost track of what changed.
pub(super) fn touches_under(batch: &[FsChange], dir: &Path) -> bool {
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| p.starts_with(dir)),
    })
}

/// Whether the batch changes something Review shows of `dir`: its files, or Git's `HEAD`,
/// `refs/` and `packed-refs`. Git's other files (`index`, `objects/`, locks) change under every
/// Git run, Review's own included.
fn touches_review(batch: &[FsChange], dir: &Path) -> bool {
    let relevant = |path: &Path| {
        let Ok(inside) = path.strip_prefix(dir) else {
            return false;
        };
        let mut parts = inside.components();
        match parts.next() {
            Some(first) if first.as_os_str() == ".git" => match parts.next() {
                Some(next) => matches!(
                    next.as_os_str().to_str(),
                    Some("HEAD" | "refs" | "packed-refs")
                ),
                None => false,
            },
            _ => true,
        }
    };
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| relevant(p)),
    })
}

/// Whether the batch changes something Source Control shows of `dir`: what `touches_review`
/// counts, and Git's `index`, which `git add` from a terminal moves alone.
fn touches_source_control(batch: &[FsChange], dir: &Path) -> bool {
    let index = dir.join(".git").join("index");
    touches_review(batch, dir)
        || batch.iter().any(|change| match change {
            FsChange::Rescan => false,
            FsChange::Changed(paths) => paths.contains(&index),
        })
}

/// Whether the batch moves a `HEAD`, the repository's own, a worktree's or a submodule's: a branch
/// was switched. Not `logs/HEAD`, which every commit writes, nor a remote's.
pub(super) fn moves_head(batch: &[FsChange]) -> bool {
    let head = |path: &Path| {
        let mut git = path.iter().skip_while(|part| *part != ".git");
        path.ends_with("HEAD")
            && git.next().is_some()
            && git.all(|part| part != "logs" && part != "refs")
    };
    batch.iter().any(|change| match change {
        FsChange::Rescan => true,
        FsChange::Changed(paths) => paths.iter().any(|p| head(p)),
    })
}

/// How often merged worktrees are cleaned up.
const CLEANUP_EVERY: Duration = Duration::from_secs(3600);

impl Workspace {
    /// The folder of `session`'s tab: its repository's main folder, else the innermost open folder
    /// around the one it runs in, else that one.
    pub(crate) fn tab_of(&self, session: &Entity<ChatSession>, cx: &App) -> PathBuf {
        self.tabs.of(session, cx, Path::to_path_buf)
    }

    /// Whether `session` belongs to the tab on screen.
    pub(crate) fn in_tab(&self, session: &Entity<ChatSession>, cx: &App) -> bool {
        let shown = self.tabs.shown();
        shown.is_some_and(|tab| self.tabs.of(session, cx, |home| home == tab.folder))
    }

    /// Whether `draft` belongs to the tab on screen. One for a project that has no tab yet (its
    /// session makes it) shows in all.
    pub(crate) fn draft_in_tab(&self, draft: &Entity<DraftView>, cx: &App) -> bool {
        let folder = &draft.read(cx).folder;
        self.tabs.active.is_some() && (self.tabs.here(folder) || !self.tabs.known(folder))
    }

    /// The sessions that need the user (`waits_for_you`), the longest wait first: all they can
    /// see, those of closed tabs too, and those still starting, whose setup script asks.
    pub(crate) fn waiting(&self, cx: &App) -> Vec<Entity<ChatSession>> {
        let starting = self
            .drafts
            .iter()
            .filter_map(|d| d.read(cx).starting.as_ref());
        let mut waiting: Vec<_> = (self.visible_sessions().chain(starting))
            .filter(|s| waits_for_you(s.read(cx)))
            .cloned()
            .collect();
        waiting.sort_by_key(|s| s.read(cx).since);
        waiting
    }

    /// How many of `waiting` belong to the tab of `folder`.
    pub(crate) fn waiting_in(&self, folder: &Path, cx: &App) -> usize {
        let here = |s: &&Entity<ChatSession>| {
            waits_for_you(s.read(cx)) && self.tabs.of(s, cx, |home| home == folder)
        };
        let starting = |d: &&Entity<DraftView>| {
            let d = d.read(cx);
            let waits = (d.starting.as_ref()).is_some_and(|s| waits_for_you(s.read(cx)));
            waits && self.tabs.with_home(&d.folder, |home| home == folder)
        };
        self.visible_sessions().filter(here).count() + self.drafts.iter().filter(starting).count()
    }

    /// The projects wai knows, the newest first, without duplicates: the one on screen, those of
    /// the open sessions, the other tabs, the closed ones, then History's by date. Reads nothing
    /// from the disk, so a folder of History may be gone.
    pub(crate) fn recent_projects(&self, cx: &App) -> Vec<PathBuf> {
        let folder = |tab: &Tab| tab.folder.clone();
        let sessions = self.visible_sessions().map(|s| self.tab_of(s, cx));
        let mut sessions: Vec<_> = sessions.collect();
        sessions.reverse();
        let mut history: Vec<_> = (self.history.iter())
            .map(|(cwd, row)| {
                let at = row.updated_at.as_deref();
                let at = at.and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok());
                (at, cwd)
            })
            .collect();
        history.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let mut seen = HashSet::new();
        (self.tabs.shown().map(folder).into_iter())
            .chain(sessions)
            .chain(self.tabs.list.iter().map(folder))
            .chain(self.tabs.closed.iter().rev().map(|(_, tab)| folder(tab)))
            .chain(history.into_iter().map(|(_, cwd)| self.tabs.home(cwd)))
            .filter(|folder| seen.insert(folder.clone()))
            .collect()
    }

    /// Goes to the session that has waited the longest, then to the next at each call, around.
    pub(crate) fn show_next_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.waiting(cx);
        // Behind Home, Room or Settings the user does not see it.
        let pane = &self.panes[self.focused_pane];
        let starting = pane.draft().and_then(|d| d.read(cx).starting.as_ref());
        let focused = pane.session().or(starting).filter(|_| self.stage_shown(cx));
        let at = focused.and_then(|s| waiting.iter().position(|w| w == s));
        let next = at.map_or(0, |ix| (ix + 1) % waiting.len());
        if let Some(session) = waiting.into_iter().nth(next) {
            self.uncover(window, cx);
            let of = |d: &&Entity<DraftView>| d.read(cx).starting.as_ref() == Some(&session);
            let Some(draft) = self.drafts.iter().find(of).cloned() else {
                return self.show(session, false, window, cx);
            };
            if !self.draft_in_tab(&draft, cx) {
                let folder = draft.read(cx).folder.clone();
                self.open_tab(&folder, window, cx);
            }
            self.show_draft(draft, window, cx);
        }
    }

    /// Shows `folder`'s tab as it was left, a new one at the end when it has none. The tab of a
    /// worktree or a subfolder is its repository's, and the window works in it there.
    pub(crate) fn open_tab(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let folder = canonical(folder);
        let main = git::main_checkout(&folder).unwrap_or_else(|| folder.clone());
        let ix = self.tabs.open(&main);
        self.switch_tab(ix, window, cx);
        if folder != main && folder != self.project {
            self.work_in(folder, window, cx);
        }
    }

    /// Open folder…: `open_tab`, and the window works in `project` whatever the tab was left in.
    pub fn set_project(&mut self, project: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(&project, window, cx);
        let project = canonical(&project);
        if project != self.project {
            self.work_in(project, window, cx);
            self.save_state(cx);
        }
    }

    /// Goes to `session`'s tab, opening it when it is closed.
    pub(super) fn go_to(
        &mut self,
        session: &Entity<ChatSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ix = self.tabs.open(&self.tab_of(session, cx));
        self.switch_tab(ix, window, cx);
    }

    /// Shows tab `ix` as it was left. What the user sees changes now; what reads the disk or
    /// starts a process comes after it (`arrive`).
    pub(crate) fn switch_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.active == Some(ix) || ix >= self.tabs.list.len() {
            return;
        }
        self.park(cx);
        let tab = &mut self.tabs.list[ix];
        (self.panes, self.focused_pane) = (std::mem::take(&mut tab.panes), tab.focused);
        self.shown_area = tab.area.take();
        let (project, folder) = (tab.project.clone(), tab.folder.clone());
        self.tabs.active = Some(ix);
        // A page its agent opened meanwhile.
        self.with_pages(cx);
        self.focus_pane(self.focused_pane, window, cx);
        let session = self.panes[self.focused_pane].session();
        let session = session.map(|s| canonical(&s.read(cx).cwd));
        let project = session.into_iter().chain([project]).find(|p| p.is_dir());
        self.work_in(project.unwrap_or(folder), window, cx);
        self.open_kept(window, cx);
        self.sync_open_file(cx);
        // What was typed there finds nothing here.
        self.sessions_filter.update(cx, |filter, cx| {
            if !filter.value().is_empty() {
                filter.set_value("", window, cx);
            }
        });
        self.save_state(cx);
    }

    /// The tab on screen takes its panes back, and none is on screen.
    fn park(&mut self, cx: &App) {
        // Two tabs can have watched one folder (a work area of both): the next one's files are
        // looked at again all the same.
        self.watch = None;
        let area = self.shown_area;
        self.hide_area(cx);
        let Some(ix) = self.tabs.active.take() else {
            return;
        };
        let tab = &mut self.tabs.list[ix];
        tab.project = self.project.clone();
        tab.panes = std::mem::replace(&mut self.panes, vec![Pane::Empty(None)]);
        tab.focused = std::mem::take(&mut self.focused_pane);
        tab.area = area;
    }

    /// Closes tab `ix`, after asking about its unsaved files. Its sessions go on: one of them
    /// shown again, or `reopen_tab`, brings it back.
    pub(crate) fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.list.get(ix) {
            self.leave(Leave::Project(tab.folder.clone()), window, cx);
        }
    }

    /// `close_tab`, its files saved or discarded. The tab after it shows, else the one before.
    fn drop_tab(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.at(folder) else {
            return;
        };
        let shown = self.tabs.active == Some(ix);
        if shown {
            self.park(cx);
        }
        self.shut_tab(ix, cx);
        if self.tabs.list.is_empty() {
            self.arriving = None;
            window.set_window_title("wai");
            self.sync_open_file(cx);
            self.focus_pane(0, window, cx);
            // Home takes the sheet, and the keys.
            self.regain_focus(window, cx);
        } else if shown {
            self.switch_tab(ix.min(self.tabs.list.len() - 1), window, cx);
        }
        let folder = folder.to_path_buf();
        let back = shown.then(|| folder.clone());
        self.say_closed(vec![folder], back, window, cx);
    }

    /// "Close the others", their files saved or discarded: `folder`'s tab shows, alone.
    fn drop_others(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.at(folder) else {
            return;
        };
        let shown = self.tabs.shown().map(|tab| tab.folder.clone());
        self.switch_tab(ix, window, cx);
        let mut gone = Vec::new();
        // The last one first: each place is the one it had, and ⌘⇧T begins with the first.
        for ix in (0..self.tabs.list.len()).rev() {
            if self.tabs.list[ix].folder != folder {
                gone.push(self.tabs.list[ix].folder.clone());
                self.shut_tab(ix, cx);
            }
        }
        if !gone.is_empty() {
            self.say_closed(gone, shown, window, cx);
        }
    }

    /// Takes tab `ix`, which is not on screen, out of the bar.
    fn shut_tab(&mut self, ix: usize, cx: &App) {
        let mut tab = self.tabs.list.remove(ix);
        tab.files = tab.files(&tab.panes, cx);
        tab.drop(|pane| matches!(pane, Pane::Editor(_)));
        self.tabs.closed.push((ix, tab));
        if let Some(active) = self.tabs.active.filter(|active| *active > ix) {
            self.tabs.active = Some(active - 1);
        }
    }

    /// Says that the tabs of `gone` closed, in that order. Undo brings them back in their places
    /// and shows `back`, the one that was on screen.
    fn say_closed(
        &mut self,
        gone: Vec<PathBuf>,
        back: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_state(cx);
        cx.notify();
        let open = self.visible_sessions();
        let open = open.filter(|s| gone.contains(&self.tab_of(s, cx))).count();
        let (title, whose) = match gone.as_slice() {
            [folder] => (format!("Closed {}", folder_name(folder)), "Its"),
            _ => (format!("Closed {} projects", gone.len()), "Their"),
        };
        let mut notice = campo::toast::done(title, cx);
        if open > 0 {
            notice = notice.message(match open {
                1 => format!("{whose} session stays open."),
                n => format!("{whose} {n} sessions stay open."),
            });
        }
        let this = cx.entity().downgrade();
        let notice = notice.below(move |_, _, cx| {
            let (this, gone, back) = (this.clone(), gone.clone(), back.clone());
            let notice = cx.entity();
            Button::new("undo")
                .label("Undo")
                .on_click(move |_, window, cx| {
                    notice.update(cx, |n, cx| n.dismiss(window, cx));
                    this.update(cx, |this, cx| {
                        for folder in gone.iter().rev() {
                            this.tabs.open(folder);
                        }
                        if let Some(ix) = back.as_ref().and_then(|back| this.tabs.at(back)) {
                            this.switch_tab(ix, window, cx);
                        }
                        this.save_state(cx);
                        cx.notify();
                    })
                    .ok();
                })
        });
        window.push_notification(notice.autohide(true), cx);
    }

    /// Brings back the last tab closed, as it was, in its place.
    pub(crate) fn reopen_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, tab)) = self.tabs.closed.last() {
            let ix = self.tabs.open(&tab.folder.clone());
            self.switch_tab(ix, window, cx);
        }
    }

    /// Moves tab `from` to place `to`.
    pub(crate) fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let len = self.tabs.list.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let shown = self.tabs.shown().map(|tab| tab.folder.clone());
        let tab = self.tabs.list.remove(from);
        self.tabs.list.insert(to, tab);
        self.tabs.active = shown.and_then(|folder| self.tabs.at(&folder));
        self.save_state(cx);
        cx.notify();
    }

    /// Shows the tab `by` places from the one on screen, around; from none, the first or the last.
    pub(crate) fn step_tab(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let from = match self.tabs.active {
            Some(ix) => ix as isize,
            None if by > 0 => -1,
            None => 0,
        };
        if let Some(ix) = (from + by).checked_rem_euclid(self.tabs.list.len() as isize) {
            self.switch_tab(ix as usize, window, cx);
        }
    }

    pub(super) fn next_project(
        &mut self,
        _: &NextProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_stage(window, cx);
        self.step_tab(1, window, cx);
    }

    pub(super) fn prev_project(
        &mut self,
        _: &PrevProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_stage(window, cx);
        self.step_tab(-1, window, cx);
    }

    pub(super) fn show_project(
        &mut self,
        project: &ShowProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if project.0 < self.tabs.list.len() {
            self.clear_stage(window, cx);
            self.switch_tab(project.0, window, cx);
        }
    }

    /// ⌘⇧W: closes the project on screen, or what covers it.
    pub(super) fn close_project(
        &mut self,
        _: &CloseProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.clear_stage(window, cx) {
            return cx.notify();
        }
        if let Some(ix) = self.tabs.active {
            self.close_tab(ix, window, cx);
        }
    }

    pub(super) fn reopen_project(
        &mut self,
        _: &ReopenProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_stage(window, cx);
        self.reopen_tab(window, cx);
    }

    /// With every tab closed, what needs a project opens the last one's again.
    pub(crate) fn need_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.active.is_none() {
            let project = self.project.clone();
            self.open_tab(&project, window, cx);
        }
    }

    /// The folder a new session starts in: what the window works in, else (its worktree was
    /// removed) the tab's.
    pub(crate) fn start_folder(&self) -> PathBuf {
        let tab = self.tabs.shown().filter(|_| !self.project.is_dir());
        tab.map_or(&self.project, |tab| &tab.folder).clone()
    }

    /// A session started in no pane, or in a hidden one: its project gets a tab, not shown. One
    /// closed while the session started stays closed.
    pub(crate) fn give_tab(&mut self, session: &Entity<ChatSession>, cx: &mut Context<Self>) {
        let holds = |pane: &Pane| pane.session() == Some(session);
        let closed = (self.tabs.closed.iter()).any(|(_, tab)| tab.panes.iter().any(holds));
        if !closed && !self.is_hidden(session) {
            self.tabs.open(&self.tab_of(session, cx));
            cx.notify();
        }
    }

    /// `to()` takes the panes that `is` names, in any tab; the index of the one on screen.
    pub(crate) fn fill_pane(
        &mut self,
        is: impl Fn(&Pane) -> bool,
        to: impl Fn() -> Pane,
    ) -> Option<usize> {
        let hidden = self.tabs.hidden_mut().flat_map(|tab| &mut tab.panes);
        for pane in hidden.filter(|pane| is(pane)) {
            *pane = to();
        }
        let ix = self.panes.iter().position(is)?;
        self.panes[ix] = to();
        Some(ix)
    }

    /// Takes the panes `gone` names out of the hidden tabs.
    pub(super) fn drop_hidden(&mut self, gone: impl Fn(&Pane) -> bool) {
        for tab in self.tabs.hidden_mut() {
            if tab.panes.iter().any(&gone) {
                tab.drop(&gone);
            }
        }
    }

    /// The panes of tab `ix`, on screen or hidden.
    fn panes_in(&self, ix: usize) -> &[Pane] {
        match self.tabs.active == Some(ix) {
            true => &self.panes,
            false => &self.tabs.list[ix].panes,
        }
    }

    /// Draft `draft`, sent from another project's tab, goes on in its own.
    pub(crate) fn take_draft_home(
        &mut self,
        draft: &Entity<DraftView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = draft.read(cx).folder.clone();
        let pane = self.panes.iter().position(|p| p.draft() == Some(draft));
        let Some(pane) = pane.filter(|_| !self.tabs.here(&folder)) else {
            return;
        };
        self.drop_pane(pane, window, cx);
        let ix = self.tabs.open(&self.tabs.home(&folder));
        self.switch_tab(ix, window, cx);
        let pane = self.session_pane();
        self.panes[pane] = Pane::Draft(draft.clone());
        self.focus_pane(pane, window, cx);
    }

    /// The last run's tabs (none: a state from before them), in their order, the launch's at the
    /// end when it is new; a folder that is gone gets none.
    pub(super) fn restore_tabs(&mut self, saved: &wai_settings::AppState) {
        let launch = self.tabs.shown().map(|tab| tab.folder.clone());
        let own = |project: &PathBuf| match Home::of(project) {
            Home::Tab(folder) | Home::Plain(folder) => folder,
        };
        let folders = saved.projects.clone();
        let folders = folders.unwrap_or_else(|| saved.project.iter().map(own).collect());
        let mut before = std::mem::take(&mut self.tabs.list);
        for folder in folders.iter().filter(|folder| folder.is_dir()) {
            match before.iter().position(|tab| tab.folder == *folder) {
                Some(ix) => self.tabs.list.push(before.remove(ix)),
                None => _ = self.tabs.open(folder),
            }
        }
        self.tabs.list.append(&mut before);
        self.tabs.active = launch.as_ref().and_then(|folder| self.tabs.at(folder));
        // With its tab there: one inside another's folder is its own.
        let last = saved.project.as_ref().map(|p| self.tabs.home(p));
        let last = last.or(launch);
        let states = saved
            .other_tabs
            .iter()
            .map(|(folder, tab)| (folder.clone(), tab.clone()));
        let last = last.map(|folder| {
            let state = TabState {
                open_files: saved.open_files.clone(),
                active_file: saved.active_file.clone(),
                shown_area: saved.shown_area,
            };
            (folder, state)
        });
        for (folder, state) in states.chain(last).collect::<Vec<_>>() {
            if let Some(ix) = self.tabs.at(&folder) {
                let tab = &mut self.tabs.list[ix];
                tab.files = (state.open_files, state.active_file);
                tab.area = state.shown_area.filter(|&ix| ix < self.work_areas.len());
            }
        }
    }

    /// Puts the last run's sessions in the panes they had (`saved`), in their tabs: the first one
    /// saved for a pane takes it, panes left empty close. A hidden tab's work area lays out its own.
    pub(super) fn restore_panes(&mut self, saved: &[(usize, Entity<ChatSession>)], cx: &App) {
        for ix in 0..self.tabs.list.len() {
            let folder = &self.tabs.list[ix].folder;
            let mut mine: Vec<_> = (saved.iter())
                .filter(|(pane, session)| *pane < MAX_PANES && self.tab_of(session, cx) == *folder)
                .collect();
            mine.sort_by_key(|(pane, _)| *pane);
            mine.dedup_by_key(|(pane, _)| *pane);
            let mut panes: Vec<_> = mine
                .into_iter()
                .map(|(_, s)| Pane::Session(s.clone()))
                .collect();
            let shown = self.tabs.active == Some(ix);
            if let Some(area) = self.tabs.list[ix].area.filter(|_| !shown) {
                let area = &self.work_areas[area];
                let open = |id: &String| self.sessions.iter().find(|s| s.read(cx).id == *id);
                let open: Vec<_> = area.panes.iter().filter_map(open).cloned().collect();
                let focused = area.panes.get(area.focused);
                let at = open.iter().position(|s| Some(&s.read(cx).id) == focused);
                panes = open.into_iter().map(Pane::Session).collect();
                self.tabs.list[ix].focused = at.unwrap_or(0);
            }
            if panes.is_empty() {
                continue;
            }
            match shown {
                true => self.panes = panes,
                false => self.tabs.list[ix].panes = panes,
            }
        }
    }

    /// The project the next launch opens: the one the window works in, unless a session of
    /// another tab's has the focus here (in a work area of both).
    pub(super) fn saved_project(&self) -> PathBuf {
        let tab = (self.tabs.shown()).filter(|_| !self.tabs.here(&self.project));
        tab.map_or(&self.project, |tab| &tab.folder).clone()
    }

    /// What `save_state` keeps of the tabs: their folders, the hidden ones' files and work areas.
    pub(super) fn saved_tabs(&self, cx: &App) -> (Vec<PathBuf>, BTreeMap<PathBuf, TabState>) {
        let folders = self
            .tabs
            .list
            .iter()
            .map(|tab| tab.folder.clone())
            .collect();
        let hidden = (self.tabs.list.iter().enumerate())
            .filter(|(ix, _)| self.tabs.active != Some(*ix))
            .map(|(_, tab)| {
                let (open_files, active_file) = tab.files(&tab.panes, cx);
                let state = TabState {
                    open_files,
                    active_file,
                    shown_area: tab.area,
                };
                (tab.folder.clone(), state)
            })
            .filter(|(_, state)| *state != TabState::default());
        (folders, hidden.collect())
    }

    /// The pane `session` has in its own tab.
    pub(super) fn saved_pane(&self, session: &Entity<ChatSession>, cx: &App) -> Option<usize> {
        let ix = self.tabs.at(&self.tab_of(session, cx))?;
        (self.panes_in(ix).iter()).position(|pane| pane.session() == Some(session))
    }

    /// The hidden tab that had `file` open in the last run, else the innermost one around it;
    /// `None`: it goes to the one on screen.
    pub(super) fn tab_for(&self, file: &Path) -> Option<usize> {
        let had = |tab: &&Tab| tab.files.0.iter().any(|open| open == file);
        let around = (self.tabs.list.iter()).filter(|tab| file.starts_with(&tab.folder));
        let around = around.max_by_key(|tab| tab.folder.as_os_str().len());
        let tab = self.tabs.list.iter().find(had).or(around)?;
        self.hidden_at(&tab.folder)
    }

    /// Where the tab of `folder` is hidden now; `None` when it is on screen or closed.
    pub(super) fn hidden_at(&self, folder: &Path) -> Option<usize> {
        self.tabs
            .at(folder)
            .filter(|ix| self.tabs.active != Some(*ix))
    }

    /// Tells the tree which file of the tab on screen is open.
    pub(super) fn sync_open_file(&self, cx: &mut Context<Self>) {
        let open = editor_of(&self.panes).and_then(|pane| {
            let pane = pane.read(cx);
            Some(pane.tabs.get(pane.active)?.read(cx).path.clone())
        });
        (self.files).update(cx, |files, cx| files.set_active(open, cx));
    }

    /// The files the tab on screen had when it was closed, or in the last run, still to open.
    pub(super) fn kept_files(&self) -> Option<(PathBuf, Vec<PathBuf>)> {
        let tab = self.tabs.shown()?;
        (!tab.files.0.is_empty()).then(|| (tab.folder.clone(), tab.files.0.clone()))
    }

    /// Those of `folder`'s tab were read: they stop waiting, and the one that showed is given.
    /// `None` when another tab took its place meanwhile (they wait there), or they opened already.
    pub(super) fn take_kept(&mut self, folder: &Path) -> Option<Option<PathBuf>> {
        let ix = self.tabs.active?;
        let tab = &mut self.tabs.list[ix];
        if tab.folder != folder || tab.files.0.is_empty() {
            return None;
        }
        Some(std::mem::take(&mut tab.files).1)
    }

    /// The files of the tab on screen and the one showing, those still to open too.
    pub(super) fn shown_files(&self, cx: &App) -> (Vec<PathBuf>, Option<PathBuf>) {
        match self.tabs.shown() {
            Some(tab) => tab.files(&self.panes, cx),
            None => open_files(&self.panes, cx),
        }
    }

    /// The window works in `project`: the tab's folder, or the one the session in focus runs in.
    /// The title, Files, Search and the next shell follow at once, the rest after it (`arrive`).
    fn work_in(&mut self, project: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(&title(&project));
        self.project = project;
        self.project_branch = None;
        // The next shell starts there; a running one stays where it is.
        for tab in &self.terminals {
            tab.view.update(cx, |t, _| t.cwd = self.project.clone());
        }
        let root = self.project.clone();
        self.search
            .update(cx, |search, cx| search.set_root(root.clone(), cx));
        self.files.update(cx, |files, cx| files.set_root(root, cx));
        self.arrive(true, window, cx);
        cx.notify();
    }

    /// Follows the launch's project: once the window is open, like the agent (tests that need it
    /// call it).
    pub fn watch_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clean_merged(window, cx);
        self.arrive(false, window, cx);
    }

    /// The folder to watch: the tab's, whose open files change while a session works in one of its
    /// worktrees; a worktree outside it is watched alone.
    fn watched(&self) -> PathBuf {
        let tab = self.tabs.shown().map(|tab| &tab.folder);
        let tab = tab.filter(|folder| self.project.starts_with(folder));
        tab.unwrap_or(&self.project).clone()
    }

    /// What a new project needs from the disk, read off the UI thread; `moved`: not the launch's,
    /// which came with its settings. Another move drops it. A project that stays `STILL` long gets
    /// the rest (`settled`).
    fn arrive(&mut self, moved: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (project, root) = (self.project.clone(), self.watched());
        let watched = (self.watch.as_ref()).is_some_and(|(at, ..)| *at == root);
        if !watched {
            self.watch = None;
        }
        let read = cx.background_spawn(async move {
            let watch = (!watched).then(|| (ProjectWatcher::start(&root), root));
            (watch, git::head(&project).and_then(|h| h.branch))
        });
        self.arriving = Some(cx.spawn_in(window, async move |this, cx| {
            let (watch, branch) = read.await;
            let arrived = this.update_in(cx, |this, window, cx| {
                this.project_branch = branch;
                if let Some((started, root)) = watch {
                    this.watch_files(root, started, window, cx);
                }
                (this.files).update(cx, |files, cx| files.apply(vec![FsChange::Rescan], cx));
                if moved {
                    this.load_project(window, cx);
                }
                cx.notify();
            });
            if arrived.is_err() || !moved {
                return;
            }
            cx.background_executor().timer(STILL).await;
            this.update_in(cx, |this, window, cx| this.settled(window, cx))
                .ok();
        }));
    }

    /// The watcher of `root` started: its changes reach the open files and the tree in batches (at
    /// most one per 100 ms), each wake-up drained before one update. First what changed while
    /// nothing watched them.
    fn watch_files(
        &mut self,
        root: PathBuf,
        started: anyhow::Result<(ProjectWatcher, smol::channel::Receiver<FsChange>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for tab in editor_of(&self.panes).map_or(Vec::new(), |pane| pane.read(cx).tabs.clone()) {
            tab.update(cx, |tab, cx| tab.disk_event(window, cx));
        }
        if let Some(review) = self.review() {
            review.update(cx, |review, cx| review.refresh(cx));
        }
        let (watcher, changes) = match started {
            Ok(started) => started,
            Err(e) => return eprintln!("wai: cannot watch {}: {e}", root.display()),
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(change) = changes.recv().await {
                let mut batch = vec![change];
                while let Ok(more) = changes.try_recv() {
                    batch.push(more);
                }
                let applied = this.update_in(cx, |this, window, cx| {
                    this.disk_changed(&batch, window, cx);
                    // The tree shows the project alone, not what other worktrees do.
                    if touches_under(&batch, &this.project) {
                        this.files.update(cx, |files, cx| files.apply(batch, cx))
                    }
                });
                if applied.is_err() {
                    break;
                }
            }
        });
        self.watch = Some((root, watcher, task));
    }

    /// The project's templates, settings and suggested extensions.
    fn load_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (templates, notices) = load_templates(&self.user_dir, Some(&self.project));
        self.templates = templates;
        for notice in notices {
            if self.tabs.told.insert(notice.clone()) {
                window.push_notification(campo::toast::warn(notice, cx).autohide(false), cx);
            }
        }
        self.load_notices.extend(self.tabs.told.iter().cloned());
        self.reload_settings(window, cx);
        self.tabs.told.extend(self.load_notices.iter().cloned());
        let tab = self.tabs.shown().map_or(&self.project, |tab| &tab.folder);
        if self
            .tabs
            .told
            .insert(format!("suggested {}", tab.display()))
        {
            self.suggest_extensions(window, cx);
        }
    }

    /// The project stayed on screen: the extensions start again in it, unless they run there
    /// already.
    fn settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.clone();
        self.ext_host
            .update(cx, |host, cx| host.set_project(project, cx));
        self.clean_merged(window, cx);
        self.auto_check_mcp(cx);
    }

    /// Hands a watcher batch to the open files it touches, and the project's settings file to
    /// `reload_settings`.
    pub(crate) fn disk_changed(
        &mut self,
        batch: &[FsChange],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if touches(batch, &self.project.join(".wai").join("settings.toml")) {
            self.reload_settings(window, cx);
            self.reload_worktree_config(cx);
        }
        if moves_head(batch) {
            self.reread_branches(cx);
        }
        let touched = |path: &Path| touches(batch, path);
        for pane in &self.panes {
            if let Pane::Editor(pane) = pane {
                for tab in pane.read(cx).tabs.clone() {
                    if touched(&tab.read(cx).path) {
                        tab.update(cx, |tab, cx| tab.disk_event(window, cx));
                    }
                }
            }
        }
        if self.tool_shown(crate::tools::Tool::Review, cx)
            && let Some(review) = self.review()
        {
            let dir = review.read(cx).session().map(|s| s.read(cx).cwd.clone());
            if dir.is_some_and(|dir| touches_review(batch, &dir)) {
                review.update(cx, |review, cx| review.refresh(cx));
            }
        }
        for sc in self.shown_source_controls(cx) {
            let root = sc.read(cx).root.clone();
            if touches_source_control(batch, &root) {
                sc.update(cx, |sc, cx| sc.refresh(cx));
            }
        }
    }

    /// A branch was switched outside the sessions (a terminal, another app): the message boxes name
    /// the new one. A rebase moves `HEAD` many times, so this waits for the last.
    fn reread_branches(&mut self, cx: &mut Context<Self>) {
        self.branch_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, cx| {
                for session in &this.sessions {
                    session.update(cx, |s, cx| s.reread_branch(cx));
                }
                for draft in &this.drafts {
                    draft.update(cx, |d, cx| d.branch_moved(cx));
                }
            })
            .ok();
        }));
    }

    /// The window works where the session in focus does. Run where the user moves the focus, not in
    /// `focus_pane`.
    pub(crate) fn follow_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.panes[self.focused_pane].session() else {
            return;
        };
        let cwd = canonical(&session.read(cx).cwd);
        if cwd != self.project && cwd.is_dir() {
            self.work_in(cwd, window, cx);
            self.save_state(cx);
        }
    }

    /// The files with unsaved edits, in every tab.
    pub(super) fn dirty_tabs(&self, cx: &App) -> Vec<Entity<FileEditor>> {
        let hidden = self.tabs.hidden().flat_map(|tab| &tab.panes);
        edited(self.panes.iter().chain(hidden), cx)
    }

    /// Quits, closes the window (R28, R29) or closes tabs: at once when no file has unsaved
    /// edits (in those tabs, for tabs), else after asking "Save all / Discard / Cancel". Save all
    /// stops, and everything stays, at the first save that fails.
    pub(crate) fn leave(&mut self, then: Leave, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = match &then {
            Leave::Project(folder) => {
                (self.tabs.at(folder)).map_or_else(Vec::new, |ix| edited(self.panes_in(ix), cx))
            }
            Leave::Others(folder) => {
                let others = (self.tabs.list.iter().enumerate())
                    .filter(|(_, tab)| tab.folder != *folder)
                    .flat_map(|(ix, _)| self.panes_in(ix));
                edited(others, cx)
            }
            _ => self.dirty_tabs(cx),
        };
        if dirty.is_empty() {
            return self.proceed(then, window, cx);
        }
        let title = match dirty.len() {
            1 => format!("Save changes to {}?", dirty[0].read(cx).name()),
            n => format!("Save changes to {n} files?"),
        };
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let answer = |save: bool| {
                let (this, then, dirty) = (this.clone(), then.clone(), dirty.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    let saved =
                        |tab: &Entity<FileEditor>| tab.update(cx, |t, cx| t.save(window, cx));
                    if save && !dirty.iter().all(saved) {
                        return;
                    }
                    if !save {
                        dirty
                            .iter()
                            .for_each(|tab| tab.update(cx, |t, _| t.discard()));
                    }
                    this.update(cx, |this, cx| this.proceed(then.clone(), window, cx))
                        .ok();
                }
            };
            let actions = [
                campo::primary(
                    Button::new("save-all")
                        .label("Save all")
                        .on_click(answer(true)),
                    cx,
                ),
                campo::button(
                    Button::new("discard")
                        .label("Discard")
                        .on_click(answer(false)),
                    cx,
                ),
                campo::button(
                    Button::new("cancel")
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                    cx,
                ),
            ];
            let body = "Your changes are lost if you don't save them.";
            campo::alert(dialog, Lucide::Save, title.clone(), body, cx)
                .footer(campo::alert_actions(actions, cx))
        });
    }

    fn proceed(&mut self, then: Leave, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.busy_sessions(cx);
        match then {
            Leave::Project(folder) => self.drop_tab(&folder, window, cx),
            Leave::Others(folder) => self.drop_others(&folder, window, cx),
            Leave::Quit if busy == 0 => cx.quit(),
            Leave::Close if busy == 0 => window.remove_window(),
            Leave::Quit => self.confirm(
                still_working(busy),
                "Quitting ends their turns. End them anyway?",
                "Quit anyway",
                |_, _, cx| cx.quit(),
                window,
                cx,
            ),
            Leave::Close => self.confirm(
                still_working(busy),
                "Closing the window ends their turns. End them anyway?",
                "Close anyway",
                |_, window, _| window.remove_window(),
                window,
                cx,
            ),
            Leave::Update if busy == 0 => self.install_update(window, cx),
            Leave::Update => self.confirm(
                still_working(busy),
                "Restarting ends their turns. End them anyway?",
                "Restart anyway",
                |this, window, cx| this.install_update(window, cx),
                window,
                cx,
            ),
        }
    }

    /// Now and every hour: with `remove_merged_after_days` set, removes the project's clean,
    /// unused worktrees whose pull request merged that long ago, off the UI thread, and says
    /// which went.
    fn clean_merged(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cleanup_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok((project, gh, used)) = this.update(cx, |this, cx| {
                    let used: Vec<PathBuf> = (this.sessions.iter())
                        .filter_map(|s| s.read(cx).head.as_ref().map(|h| h.root.clone()))
                        .collect();
                    (this.project.clone(), this.gh.clone(), used)
                }) else {
                    return;
                };
                let removed = cx
                    .background_spawn(async move {
                        let main = crate::git::head(&project).map_or(project.clone(), |h| h.folder);
                        let days = wai_settings::worktree::read(&main)
                            .ok()
                            .and_then(|c| c.remove_merged_after_days);
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_secs() as i64);
                        crate::worktrees::cleanup_merged(&project, gh.as_deref(), days, &used, now)
                    })
                    .await;
                let said = this.update_in(cx, |this, window, cx| {
                    if removed.is_empty() {
                        return;
                    }
                    let gone: Vec<PathBuf> = (this.worktree_records.keys())
                        .filter(|p| !p.exists())
                        .cloned()
                        .collect();
                    for path in gone {
                        this.drop_record(&path, cx);
                    }
                    let names = removed.join(", ");
                    let toast = campo::toast::warn("Removed merged worktrees", cx).message(names);
                    window.push_notification(toast, cx);
                    this.read_worktrees(cx);
                });
                if said.is_err() {
                    return;
                }
                cx.background_executor().timer(CLEANUP_EVERY).await;
            }
        }));
    }

    pub(crate) fn open_folder(
        &mut self,
        _: &OpenFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = picked.await else {
                return;
            };
            let Some(project) = paths.pop() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.uncover(window, cx);
                this.set_project(project, window, cx)
            })
            .ok();
        })
        .detach();
    }
}

pub(crate) fn folder_name(project: &Path) -> String {
    project
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| shown(project))
}

pub(super) fn title(project: &Path) -> String {
    format!("{} - wai", folder_name(project))
}
