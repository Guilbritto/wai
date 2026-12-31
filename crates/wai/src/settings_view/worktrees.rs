//! Settings > Worktrees: the project's worktrees and its `[worktree]` settings.

use std::path::PathBuf;

use gpui_kit::Anchor;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::panel::Tone;
use wai_settings::Change;
use wai_settings::worktree::WorktreeConfig;

use super::{FIELD, SettingsEvent, SettingsView, card, group, named, setting};
use crate::appearance::fonts;
use crate::campo::menu::{Menu as _, unchecked};
use crate::worktrees::{
    CLEANUP_OPTIONS, Page, RowFacts, cleanup_label, copy_field, delete_block, parse_copy,
    script_note, status_line,
};
use crate::{aurora, campo, path_field};

/// What the workspace read for the open project.
#[derive(Clone)]
pub struct WorktreesPage {
    /// None until the first read ends.
    pub page: Option<Page>,
    /// The project's `[worktree]` table, or why it cannot be read.
    pub config: Result<WorktreeConfig, String>,
    /// Whether the setup and archive scripts are approved.
    pub approved: (bool, bool),
}

impl Default for WorktreesPage {
    fn default() -> Self {
        Self {
            page: None,
            config: Ok(WorktreeConfig::default()),
            approved: (false, false),
        }
    }
}

/// A gesture on the page the workspace carries out.
#[derive(Debug, Clone, PartialEq)]
pub enum WorktreeAction {
    Reveal(PathBuf),
    Terminal(PathBuf),
    GoToSession(PathBuf),
    Delete(PathBuf),
    Save(Change),
}

/// `.wai/settings.toml` and `[worktree]` are set in mono in the footer note.
const NOTE: [(&str, bool); 5] = [
    ("Saved in ", false),
    (".wai/settings.toml", true),
    (" under ", false),
    ("[worktree]", true),
    (
        ", so everyone on the project gets it. Scripts from the repository run only after you approve the exact command.",
        false,
    ),
];

/// The three text fields: Copy files, Setup script and Archive script.
pub(crate) struct Fields {
    pub(crate) inputs: [Entity<InputState>; 3],
    /// Per input: it holds edits not committed yet (Enter or blur): a reload leaves it alone.
    editing: [bool; 3],
    /// Per input: the text last saved or shown, so an input that holds it again has no edit.
    shown: [String; 3],
    _subs: Vec<Subscription>,
}

impl Fields {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsView>) -> Self {
        let make = |hint: &str, window: &mut Window, cx: &mut Context<SettingsView>| {
            let hint = hint.to_string();
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        };
        let inputs = [
            make("e.g. .env, config/*.json", window, cx),
            make("e.g. pnpm install", window, cx),
            make("e.g. git push", window, cx),
        ];
        let _subs = inputs
            .iter()
            .enumerate()
            .map(|(ix, input)| {
                cx.subscribe(input, move |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Change => {
                        let text = this.wt.inputs[ix].read(cx).value();
                        this.wt.editing[ix] = text.trim() != this.wt.shown[ix];
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur => {
                        this.commit_worktree(ix, cx)
                    }
                    _ => {}
                })
            })
            .collect();
        Self {
            inputs,
            editing: [false; 3],
            shown: Default::default(),
            _subs,
        }
    }
}

/// A 12 px status glyph in its tone's colour. The words beside it say the state.
fn glyph(id: String, icon: Lucide, tone: Tone, cx: &App) -> AnyElement {
    let mark = div().id(id).child(
        Icon::new(icon)
            .with_size(px(12.))
            .text_color(campo::tone_color(tone, cx)),
    );
    // Only the tests read which icon and tone it is.
    #[cfg(test)]
    let mark = (mark.aria_label(format!("{tone:?}"))).aria_description(format!("{icon:?}"));
    mark.test_support().into_any_element()
}

fn emit(view: &WeakEntity<SettingsView>, action: WorktreeAction, cx: &mut App) {
    view.update(cx, |_, cx| cx.emit(SettingsEvent::Worktree(action)))
        .ok();
}

/// A row's menu. Delete is red; an item that is off says why in a tooltip.
fn row_menu_items(
    menu: PopupMenu,
    row: &RowFacts,
    view: &WeakEntity<SettingsView>,
    cx: &App,
) -> PopupMenu {
    let item = |text: &'static str,
                icon: Lucide,
                off: Option<&'static str>,
                action: fn(PathBuf) -> WorktreeAction| {
        let (view, path) = (view.clone(), row.path.clone());
        if let Some(why) = off {
            return PopupMenuItem::element(move |_, _| {
                h_flex()
                    .id("wt-goto-off")
                    .aria_label(text)
                    .aria_description(why)
                    .tooltip(campo::tip(why))
                    .child(text)
                    .test_support()
            })
            .icon(campo::menu::glyph(icon, cx))
            .disabled(true);
        }
        PopupMenuItem::new(text)
            .icon(campo::menu::glyph(icon, cx))
            .on_click(move |_, _, cx| emit(&view, action(path.clone()), cx))
    };
    let delete = match delete_block(row) {
        None => {
            let (view, path) = (view.clone(), row.path.clone());
            campo::danger_item("Delete worktree…", cx)
                .icon(Icon::new(Lucide::Trash).text_color(aurora::erro(cx)))
                .on_click(move |_, _, cx| emit(&view, WorktreeAction::Delete(path.clone()), cx))
        }
        Some(why) => PopupMenuItem::element(move |_, _| {
            h_flex()
                .id("wt-delete-off")
                .aria_label("Delete worktree…")
                .aria_description(why.clone())
                .tooltip(campo::tip(&why))
                .child("Delete worktree…")
                .test_support()
        })
        .icon(campo::menu::glyph(Lucide::Trash, cx))
        .disabled(true),
    };
    (menu.dressed())
        .row(item(
            "Show in Finder",
            Lucide::FolderOpen,
            None,
            WorktreeAction::Reveal,
        ))
        .row(item(
            "Open in terminal",
            Lucide::Terminal,
            None,
            WorktreeAction::Terminal,
        ))
        .row(item(
            "Go to its session",
            Lucide::MessagesSquare,
            (!row.used).then_some("No session uses this worktree"),
            WorktreeAction::GoToSession,
        ))
        .separator()
        .row(delete)
}

impl SettingsView {
    /// The fields show the project file's `[worktree]` table, but for the one being edited.
    pub(super) fn sync_worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let config = self.data.worktrees.config.clone().unwrap_or_default();
        let texts = [
            copy_field(&config.copy),
            config.setup.unwrap_or_default(),
            config.on_archive.unwrap_or_default(),
        ];
        for (ix, text) in texts.into_iter().enumerate() {
            let input = self.wt.inputs[ix].clone();
            if !input.focus_handle(cx).is_focused(window) {
                self.wt.editing[ix] = false;
                self.wt.shown[ix] = text.clone();
                input.update(cx, |i, cx| i.set_value(text, window, cx));
            }
        }
    }

    /// Enter or blur: the text becomes a `[worktree]` change, if it was edited.
    fn commit_worktree(&mut self, ix: usize, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.wt.editing[ix]) {
            return;
        }
        let text = self.wt.inputs[ix].read(cx).value().trim().to_string();
        self.wt.shown[ix] = text.clone();
        let script = (!text.is_empty()).then(|| text.clone());
        let change = match ix {
            0 => Change::WorktreeCopy(parse_copy(&text)),
            1 => Change::WorktreeSetup(script),
            _ => Change::WorktreeOnArchive(script),
        };
        cx.emit(SettingsEvent::Worktree(WorktreeAction::Save(change)));
    }

    /// An input of a settings card, with its id and label for the tests.
    fn wt_input(&self, ix: usize, label: &'static str, cx: &App) -> AnyElement {
        div()
            .id(format!("wt-input-{label}"))
            .aria_label(label)
            .w(px(280.))
            .font_family(fonts::editor_family(cx))
            .child(campo::field(
                Input::new(&self.wt.inputs[ix]).small(),
                false,
                cx,
            ))
            .test_support()
            .into_any_element()
    }

    /// A script's note: whether wai runs the command without asking, or, with none set, when one
    /// would run.
    fn wt_note(&self, ix: usize, label: &'static str, approved: bool, cx: &App) -> AnyElement {
        let config = self.data.worktrees.config.as_ref().ok();
        let command = config.and_then(|c| match ix {
            1 => c.setup.as_deref(),
            _ => c.on_archive.as_deref(),
        });
        let (icon, text) = match (script_note(command, approved), ix) {
            (Some(n), _) => (
                Some(glyph(format!("wt-glyph-{label}"), n.icon, n.tone, cx)),
                n.text,
            ),
            (None, 1) => (None, "Runs in the new worktree before the session starts."),
            (None, _) => (
                None,
                "Runs in the worktree when its last session is archived.",
            ),
        };
        h_flex()
            .id(format!("wt-note-{label}"))
            .aria_label(text)
            .gap_1()
            .items_center()
            .text_size(fonts::ui(cx, 12.))
            .text_color(cx.theme().muted_foreground)
            .children(icon)
            .child(div().min_w_0().child(text))
            .test_support()
            .into_any_element()
    }

    /// The Clean up popup: the saved days in a field like the selects', the options in its menu.
    fn wt_cleanup(&self, cx: &mut Context<Self>) -> AnyElement {
        let days =
            (self.data.worktrees.config.as_ref().ok()).and_then(|c| c.remove_merged_after_days);
        let label = cleanup_label(days);
        let view = cx.entity().downgrade();
        let button = campo::field(
            Button::new("wt-cleanup-button")
                .small()
                .outline()
                .label(label.clone())
                .dropdown_caret(true),
            false,
            cx,
        )
        .px(px(8.))
        .w(px(FIELD))
        .dropdown_menu(move |menu, _, _| {
            CLEANUP_OPTIONS
                .iter()
                .fold(menu.dressed(), |menu, (text, value)| {
                    let (view, value) = (view.clone(), *value);
                    let item = PopupMenuItem::new(*text);
                    let item = match value == days {
                        true => item.checked(true),
                        false => unchecked(item),
                    };
                    menu.row(item.on_click(move |_, _, cx| {
                        let save = WorktreeAction::Save(Change::WorktreeRemoveMerged(value));
                        emit(&view, save, cx)
                    }))
                })
        });
        div()
            .id("wt-cleanup")
            .aria_label(label)
            .child(button)
            .test_support()
            .into_any_element()
    }

    /// The line under the page's title.
    pub(super) fn worktrees_lead(&self) -> String {
        match &self.data.worktrees.page {
            Some(Page::Listed { name, .. }) => format!(
                "Each session can work in its own worktree of {name}, so two agents never edit the same checkout."
            ),
            _ => super::Section::Worktrees.description().to_string(),
        }
    }

    pub(super) fn worktrees_page(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let (default, rows) = match &self.data.worktrees.page {
            Some(Page::NotGit) => {
                return v_flex().child(
                    div()
                        .id("wt-not-git")
                        .aria_label("This project is not a Git repository.")
                        .text_color(muted)
                        .child("This project is not a Git repository.")
                        .test_support(),
                );
            }
            Some(Page::Listed { default, rows, .. }) => (default.as_str(), rows.as_slice()),
            None => ("", [].as_slice()),
        };
        let list = (!rows.is_empty()).then(|| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let heading = h_flex()
                .gap_2()
                .items_baseline()
                .pl_4()
                .child(
                    div()
                        .text_size(fonts::ui(cx, 14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Worktrees"),
                )
                .child(
                    div()
                        .id("wt-count")
                        .aria_label(rows.len().to_string())
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(muted)
                        .child(rows.len().to_string())
                        .test_support(),
                );
            let rows: Vec<_> = rows
                .iter()
                .map(|r| self.worktree_row(r, default, now, cx))
                .collect();
            v_flex().gap_2().child(heading).child(card(rows, cx))
        });
        let off = |label: &'static str, hint: &'static str, control: AnyElement, cx: &App| {
            let left = named(label, Some(hint.into()), "", cx)
                .id(format!("wt-setting-{label}"))
                .aria_label(label)
                .test_support();
            setting(left, control)
        };
        // A script's row: its note where the other rows have their hint.
        let script = |ix: usize, label: &'static str, approved: bool, cx: &App| {
            let left = named(label, None, "", cx)
                .child(self.wt_note(ix, label, approved, cx))
                .id(format!("wt-setting-{label}"))
                .aria_label(label)
                .test_support();
            setting(left, self.wt_input(ix, label, cx))
        };
        let config = self.data.worktrees.config.clone().unwrap_or_default();
        let (setup_ok, archive_ok) = self.data.worktrees.approved;
        let remove_on_archive = cx.entity().downgrade();
        let switch = div()
            .child(
                Switch::new("wt-remove-switch")
                    .checked(config.remove_on_archive)
                    .on_click(move |on: &bool, _, cx| {
                        let save = WorktreeAction::Save(Change::WorktreeRemoveOnArchive(*on));
                        emit(&remove_on_archive, save, cx)
                    }),
            )
            .into_any_element();
        let block = |title: &'static str, body: Div, cx: &App| {
            div()
                .id(format!("wt-card-{title}"))
                .aria_label(title)
                .child(group(title, "", body, cx))
                .test_support()
        };
        let created = card(
            [
                off(
                    "Copy files",
                    "Untracked files the new worktree needs, such as secrets.",
                    self.wt_input(0, "Copy files", cx),
                    cx,
                ),
                script(1, "Setup script", setup_ok, cx),
            ],
            cx,
        );
        let archived = card(
            [
                script(2, "Archive script", archive_ok, cx),
                off(
                    "Remove the worktree",
                    "Only when it has no uncommitted changes.",
                    switch,
                    cx,
                ),
            ],
            cx,
        );
        let clean = card(
            [off(
                "Remove worktrees whose pull request merged",
                "Never while a session still uses it.",
                self.wt_cleanup(cx),
                cx,
            )],
            cx,
        );
        let (mut text, mut code) = (String::new(), Vec::new());
        for (part, mono) in NOTE {
            if mono {
                code.push(text.len()..text.len() + part.len());
            }
            text.push_str(part);
        }
        // One text, so it wraps between words.
        let note = div()
            .id("wt-note")
            .aria_label(text.clone())
            .px_4()
            .text_size(fonts::ui(cx, 12.))
            .text_color(muted)
            .child(campo::code_text(
                text,
                code,
                fonts::editor_family(cx),
                Default::default(),
            ))
            .test_support();
        v_flex()
            .gap(px(22.))
            .children(list)
            .child(block("When a worktree is created", created, cx))
            .child(block("When its session is archived", archived, cx))
            .child(block("Clean up", clean, cx))
            .child(note)
    }

    fn worktree_row(&self, row: &RowFacts, default: &str, now: i64, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let name = &row.name;
        let line = status_line(row, default, now);
        let path = path_field::shorten(&row.path.to_string_lossy(), dirs::home_dir().as_deref());
        let body = match row.main {
            true => v_flex()
                .gap(px(2.))
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .id(format!("wt-branch-{name}"))
                                .aria_label(row.branch.clone().unwrap_or_else(|| name.clone()))
                                .text_size(fonts::ui(cx, 13.))
                                .child(row.branch.clone().unwrap_or_else(|| name.clone()))
                                .test_support(),
                        )
                        .child(
                            div()
                                .id(format!("wt-tag-{name}"))
                                .aria_label("Main checkout")
                                .child(campo::tag(None, "Main checkout", Tone::Neutral, cx))
                                .test_support(),
                        ),
                )
                .child(
                    div()
                        .id(format!("wt-path-{name}"))
                        .aria_label(path.clone())
                        .font_family(fonts::editor_family(cx))
                        .text_size(fonts::editor(cx, 12.))
                        .text_color(muted)
                        .child(path)
                        .test_support(),
                ),
            false => v_flex()
                .gap(px(2.))
                .child(div().text_size(fonts::ui(cx, 13.)).child(name.clone()))
                .child(
                    h_flex()
                        .id(format!("wt-status-{name}"))
                        .aria_label(line.text.clone())
                        .gap_1()
                        .items_center()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(muted)
                        .child(glyph(format!("wt-glyph-{name}"), line.icon, line.tone, cx))
                        .child(line.text.clone())
                        .test_support(),
                ),
        };
        // Only where the status line reads "Merged in…"; off where the menu's Delete worktree… is off.
        let delete = (line.icon == Lucide::GitMerge).then(|| {
            let (view, path) = (cx.entity().downgrade(), row.path.clone());
            let why = delete_block(row);
            let button = campo::danger(
                Button::new(format!("wt-delete-{name}"))
                    .label("Delete")
                    .disabled(why.is_some()),
                cx,
            )
            .on_click(move |_, _, cx| emit(&view, WorktreeAction::Delete(path.clone()), cx));
            div()
                .id(format!("wt-delete-why-{name}"))
                .when_some(why, |el, tip| {
                    el.aria_description(tip.clone()).tooltip(campo::tip(&tip))
                })
                .child(button)
                .test_support()
        });
        let label = format!("Actions for {name}");
        let (view, row_menu) = (cx.entity().downgrade(), row.clone());
        let actions = campo::icon(
            Button::new(format!("wt-actions-button-{name}"))
                .icon(Lucide::Ellipsis)
                .tooltip(label.clone())
                .accessibility_label(label.clone()),
        )
        // Its right edge under the button's, as the row's end is the card's.
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
            row_menu_items(menu, &row_menu, &view, cx)
        });
        let actions = div()
            .id(format!("wt-actions-{name}"))
            .aria_label(label)
            .child(actions)
            .test_support();
        let body = (body.id(format!("wt-row-{name}")).aria_label(name.clone())).test_support();
        setting(body, h_flex().gap_2().children(delete).child(actions))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui_kit::test::{ElementSnapshot, TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
    use wai_settings::Settings;

    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use wai_settings::Change;
    use wai_settings::worktree::WorktreeConfig;

    use super::{Page, RowFacts, WorktreeAction, WorktreesPage};
    use crate::settings_view::{Section, SettingsView};
    use crate::workspace::tests::{click, open};

    pub(super) fn facts(name: &str, main: bool) -> RowFacts {
        RowFacts {
            path: format!("/work/{name}").into(),
            name: name.into(),
            branch: Some(format!("feat/{name}")),
            main,
            uncommitted: 0,
            ahead: 0,
            merged: None,
            used: false,
        }
    }

    pub(super) fn listed(rows: Vec<RowFacts>) -> Page {
        Page::Listed {
            name: "wai".into(),
            default: "main".into(),
            rows,
        }
    }

    /// The Worktrees page showing `page`.
    pub(super) fn show(
        page: Option<Page>,
        cx: &mut TestAppContext,
    ) -> (&mut VisualTestContext, Entity<SettingsView>) {
        show_with(page, WorktreeConfig::default(), (false, false), cx)
    }

    /// The page with the project's `[worktree]` table and whether its scripts are approved.
    pub(super) fn show_with(
        page: Option<Page>,
        config: WorktreeConfig,
        approved: (bool, bool),
        cx: &mut TestAppContext,
    ) -> (&mut VisualTestContext, Entity<SettingsView>) {
        let (workspace, cx) = open(cx, Settings::default());
        // Saves write `<project>/.wai/settings.toml`: never the shared temp folder's.
        let project = tempfile::tempdir().unwrap();
        workspace.update_in(cx, |w, window, cx| {
            w.project = project.path().into();
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        std::mem::forget(project);
        let view = workspace
            .read_with(cx, |w, _| w.settings_view())
            .expect("the settings modal");
        view.update(cx, |v, cx| {
            v.data.worktrees = WorktreesPage {
                page,
                config: Ok(config),
                approved,
            };
            v.stale = true;
            cx.notify();
        });
        cx.run_until_parked();
        (cx, view)
    }

    pub(crate) fn find(id: &str, cx: &mut VisualTestContext) -> Option<ElementSnapshot> {
        let id = gpui_kit::ElementId::Name(id.to_string().into());
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id)
        })
    }

    fn y(id: &str, cx: &mut VisualTestContext) -> f32 {
        let at = find(id, cx)
            .unwrap_or_else(|| panic!("no {id}"))
            .bounds()
            .origin
            .y;
        f32::from(at)
    }

    #[gpui_kit::test]
    fn wt_page_shows_header_intro_cards_and_note(cx: &mut TestAppContext) {
        let (cx, _view) = show(Some(listed(vec![facts("wai", true)])), cx);
        assert_eq!(
            find("settings-title", cx).unwrap().label(),
            Some("Worktrees")
        );
        assert_eq!(
            find("settings-lead", cx).unwrap().label(),
            Some(
                "Each session can work in its own worktree of wai, so two agents never edit the same checkout."
            )
        );
        let cards = [
            "When a worktree is created",
            "When its session is archived",
            "Clean up",
        ];
        let ys = cards.map(|c| y(&format!("wt-card-{c}"), cx));
        assert!(ys[0] < ys[1] && ys[1] < ys[2]);
        assert_eq!(
            find("wt-note", cx).unwrap().label(),
            Some(
                "Saved in .wai/settings.toml under [worktree], so everyone on the project gets it. Scripts from the repository run only after you approve the exact command."
            )
        );
        for row in [
            "Copy files",
            "Setup script",
            "Archive script",
            "Remove the worktree",
            "Remove worktrees whose pull request merged",
        ] {
            assert!(find(&format!("wt-setting-{row}"), cx).is_some(), "{row}");
        }
    }

    #[gpui_kit::test]
    fn wt_rows_list_main_first_with_count(cx: &mut TestAppContext) {
        let rows = vec![facts("wai", true), facts("one", false), facts("two", false)];
        let (cx, _view) = show(Some(listed(rows)), cx);
        assert_eq!(find("wt-count", cx).unwrap().label(), Some("3"));
        let ys = ["wai", "one", "two"].map(|n| y(&format!("wt-row-{n}"), cx));
        assert!(ys[0] < ys[1] && ys[1] < ys[2]);
        assert!(y("wt-count", cx) < ys[0]);
    }

    #[gpui_kit::test]
    fn wt_main_row_shows_branch_tag_and_home_path(cx: &mut TestAppContext) {
        let home = dirs::home_dir().unwrap();
        let mut main = facts("wai", true);
        main.branch = Some("main".into());
        main.path = home.join("code").join("wai");
        let (cx, _view) = show(Some(listed(vec![main])), cx);
        assert_eq!(find("wt-branch-wai", cx).unwrap().label(), Some("main"));
        let shown = format!("~{0}code{0}wai", std::path::MAIN_SEPARATOR);
        assert_eq!(
            find("wt-path-wai", cx).unwrap().label(),
            Some(shown.as_str())
        );
        assert_eq!(
            find("wt-tag-wai", cx).unwrap().label(),
            Some("Main checkout")
        );
    }

    #[gpui_kit::test]
    fn wt_rows_show_their_status_line(cx: &mut TestAppContext) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let mut dirty = facts("dirty", false);
        dirty.uncommitted = 3;
        let mut ahead = facts("ahead", false);
        ahead.ahead = 2;
        let mut merged = facts("merged", false);
        merged.merged = Some((7, now - 3 * 86_400));
        let rows = vec![
            facts("wai", true),
            dirty,
            ahead,
            facts("same", false),
            merged,
        ];
        let (cx, _view) = show(Some(listed(rows)), cx);
        for (name, words, icon, tone) in [
            ("dirty", "3 uncommitted files", "CircleAlert", "Warning"),
            (
                "ahead",
                "2 commits ahead of main",
                "GitCommitHorizontal",
                "Neutral",
            ),
            (
                "same",
                "No commits ahead of main",
                "GitCommitHorizontal",
                "Neutral",
            ),
            ("merged", "Merged in #7, 3 days ago", "GitMerge", "Success"),
        ] {
            let shown = find(&format!("wt-status-{name}"), cx).unwrap();
            assert_eq!(shown.label(), Some(words), "{name}");
            let glyph = find(&format!("wt-glyph-{name}"), cx).unwrap();
            assert_eq!(glyph.description(), Some(icon), "{name} icon");
            assert_eq!(glyph.label(), Some(tone), "{name} tone");
        }
        assert!(find("wt-status-wai", cx).is_none());
    }

    #[gpui_kit::test]
    fn wt_merged_row_has_a_delete_button(cx: &mut TestAppContext) {
        let mut merged = facts("done", false);
        merged.merged = Some((7, 0));
        let rows = vec![facts("wai", true), merged, facts("open", false)];
        let (cx, _view) = show(Some(listed(rows)), cx);
        let button = find("wt-delete-done", cx).expect("Delete on the merged row");
        assert_eq!(button.label(), Some("Delete"));
        assert_ne!(button.disabled(), Some(true));
        assert!(find("wt-delete-open", cx).is_none());
        assert!(find("wt-delete-wai", cx).is_none());
        // Before the actions button (its red comes from `campo::danger`).
        let actions = find("wt-actions-done", cx).unwrap();
        assert!(button.bounds().origin.x < actions.bounds().origin.x);
        assert_eq!(
            find("wt-glyph-done", cx).unwrap().description(),
            Some("GitMerge")
        );
    }

    #[gpui_kit::test]
    fn wt_merged_used_row_has_a_disabled_delete(cx: &mut TestAppContext) {
        let mut used = facts("used", false);
        used.merged = Some((7, 0));
        used.used = true;
        let (cx, view) = show(Some(listed(vec![facts("wai", true), used])), cx);
        let seen = actions(&view, cx);
        let button = find("wt-delete-used", cx).expect("Delete on the merged row");
        assert_eq!(button.disabled(), Some(true));
        assert_eq!(
            find("wt-delete-why-used", cx).unwrap().description(),
            Some("Archive its session first")
        );
        cx.simulate_click(button.bounds().center(), gpui_kit::Modifiers::none());
        cx.run_until_parked();
        assert!(seen.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn wt_merged_dirty_row_has_no_delete(cx: &mut TestAppContext) {
        let mut dirty = facts("dirty", false);
        dirty.merged = Some((7, 0));
        dirty.uncommitted = 2;
        let (cx, _view) = show(Some(listed(vec![facts("wai", true), dirty])), cx);
        assert_eq!(
            find("wt-status-dirty", cx).unwrap().label(),
            Some("2 uncommitted files")
        );
        assert!(find("wt-delete-dirty", cx).is_none());
    }

    #[gpui_kit::test]
    fn wt_page_outside_git_says_so(cx: &mut TestAppContext) {
        let (cx, _view) = show(Some(Page::NotGit), cx);
        assert_eq!(
            find("settings-title", cx).unwrap().label(),
            Some("Worktrees")
        );
        assert_eq!(
            find("wt-not-git", cx).unwrap().label(),
            Some("This project is not a Git repository.")
        );
        assert!(find("wt-count", cx).is_none());
    }

    /// The page's `Worktree` events from now on.
    fn actions(
        view: &Entity<SettingsView>,
        cx: &mut VisualTestContext,
    ) -> Rc<RefCell<Vec<WorktreeAction>>> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        cx.update(|_, cx| {
            cx.subscribe(
                view,
                move |_, event: &crate::settings_view::SettingsEvent, _| {
                    if let crate::settings_view::SettingsEvent::Worktree(a) = event {
                        sink.borrow_mut().push(a.clone());
                    }
                },
            )
            .detach()
        });
        seen
    }

    /// Opens `name`'s menu: its items top to bottom, with whether each is off.
    pub(crate) fn menu(name: &str, cx: &mut VisualTestContext) -> Vec<(String, bool)> {
        click(format!("wt-actions-{name}"), cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            let mut items = window.find_all_by_role(gpui_kit::Role::MenuItem);
            // A red item's words are on the element it draws.
            let red = window.try_find("danger-item");
            let words = |item: &ElementSnapshot| {
                let red = red.as_ref().filter(|r| r.path().starts_with(item.path()));
                let words = item.label().or(red.and_then(|r| r.label()));
                words.map(str::to_string)
            };
            items.sort_by(|a, b| {
                a.bounds()
                    .origin
                    .y
                    .partial_cmp(&b.bounds().origin.y)
                    .unwrap()
            });
            items
                .iter()
                .filter_map(|i| Some((words(i)?, i.disabled() == Some(true))))
                .collect()
        })
    }

    /// Clicks the open menu's item labelled `label`.
    pub(crate) fn pick(label: &str, cx: &mut VisualTestContext) {
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            let items = window.find_all_by_role(gpui_kit::Role::MenuItem);
            let inside = |l: &ElementSnapshot| items.iter().any(|i| l.path().starts_with(i.path()));
            window
                .find_all_by_label(label)
                .into_iter()
                .find(inside)
                .expect("a menu item")
                .bounds()
                .center()
        });
        cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        cx.simulate_click(at, gpui_kit::Modifiers::none());
        cx.run_until_parked();
    }

    fn rows(
        rows: Vec<RowFacts>,
        cx: &mut TestAppContext,
    ) -> (&mut VisualTestContext, Entity<SettingsView>) {
        show(Some(listed(rows)), cx)
    }

    /// The open menu's item labelled `label`: its top edge.
    fn item_y(label: &str, cx: &mut VisualTestContext) -> f32 {
        cx.update(|window, cx| {
            window.render_frame(cx);
            // An off item is an element row without the menu-item role.
            let item = window
                .find_all_by_label(label)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("no menu item {label}"));
            f32::from(item.bounds().origin.y)
        })
    }

    #[gpui_kit::test]
    fn wt_row_menu_lists_the_actions(cx: &mut TestAppContext) {
        let (cx, _view) = rows(vec![facts("wai", true), facts("one", false)], cx);
        let button = find("wt-actions-one", cx).unwrap();
        assert_eq!(button.label(), Some("Actions for one"));
        let items = menu("one", cx);
        // An unused worktree: Go to its session is listed but off, Delete is on.
        assert_eq!(
            items,
            [
                ("Show in Finder".to_string(), false),
                ("Open in terminal".to_string(), false),
                ("Delete worktree…".to_string(), false),
            ]
        );
        assert_eq!(
            find("wt-goto-off", cx).unwrap().label(),
            Some("Go to its session")
        );
        assert!(find("wt-delete-off", cx).is_none());
        // A separator sits before Delete: a wider step than between the first items.
        let [show, open, go, delete] = [
            "Show in Finder",
            "Open in terminal",
            "Go to its session",
            "Delete worktree…",
        ]
        .map(|l| item_y(l, cx));
        assert!(show < open && open < go && go < delete, "order");
        assert!(delete - go > open - show, "{show} {open} {go} {delete}");
    }

    /// Delete is the red item, and it still asks for the deletion.
    #[gpui_kit::test]
    fn wt_delete_is_the_red_item(cx: &mut TestAppContext) {
        let (cx, view) = rows(vec![facts("wai", true), facts("one", false)], cx);
        let seen = actions(&view, cx);
        menu("one", cx);
        let red = find("danger-item", cx).expect("a red item");
        assert_eq!(red.label(), Some("Delete worktree…"));
        pick("Delete worktree…", cx);
        assert_eq!(
            *seen.borrow(),
            [WorktreeAction::Delete(PathBuf::from("/work/one"))]
        );
    }

    #[gpui_kit::test]
    fn wt_show_in_finder_reveals_the_folder(cx: &mut TestAppContext) {
        let (cx, view) = rows(vec![facts("wai", true), facts("one", false)], cx);
        let seen = actions(&view, cx);
        menu("one", cx);
        pick("Show in Finder", cx);
        assert_eq!(
            *seen.borrow(),
            [WorktreeAction::Reveal(PathBuf::from("/work/one"))]
        );
    }

    #[gpui_kit::test]
    fn wt_go_to_its_session_disabled_when_unused(cx: &mut TestAppContext) {
        let mut used = facts("used", false);
        used.used = true;
        let (cx, view) = rows(vec![facts("wai", true), facts("idle", false), used], cx);
        let seen = actions(&view, cx);
        menu("idle", cx);
        let off = find("wt-goto-off", cx).expect("Go to its session is off");
        assert_eq!(off.description(), Some("No session uses this worktree"));
        cx.simulate_click(off.bounds().center(), gpui_kit::Modifiers::none());
        cx.run_until_parked();
        assert!(seen.borrow().is_empty());
        cx.simulate_keystrokes("escape");
        menu("used", cx);
        assert!(find("wt-goto-off", cx).is_none());
        pick("Go to its session", cx);
        assert_eq!(
            *seen.borrow(),
            [WorktreeAction::GoToSession(PathBuf::from("/work/used"))]
        );
    }

    /// Opens `name`'s menu and checks Delete is off with `tip`, and does nothing when clicked.
    fn delete_off(name: &str, tip: &str, rows: Vec<RowFacts>, cx: &mut TestAppContext) {
        let (cx, view) = show(Some(listed(rows)), cx);
        let seen = actions(&view, cx);
        menu(name, cx);
        let item = find("wt-delete-off", cx).expect("Delete worktree… is off");
        assert_eq!(item.description(), Some(tip));
        let at = item.bounds().center();
        cx.simulate_click(at, gpui_kit::Modifiers::none());
        cx.run_until_parked();
        assert!(seen.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn wt_delete_disabled_with_uncommitted_files(cx: &mut TestAppContext) {
        let mut dirty = facts("dirty", false);
        dirty.uncommitted = 2;
        delete_off(
            "dirty",
            "Commit or discard its 2 files first",
            vec![facts("wai", true), dirty],
            cx,
        );
    }

    #[gpui_kit::test]
    fn wt_delete_disabled_on_the_main_checkout(cx: &mut TestAppContext) {
        delete_off(
            "wai",
            "Git does not allow removing the main worktree.",
            vec![facts("wai", true)],
            cx,
        );
    }

    #[gpui_kit::test]
    fn wt_delete_disabled_while_a_session_uses_it(cx: &mut TestAppContext) {
        let mut used = facts("used", false);
        used.used = true;
        delete_off(
            "used",
            "Archive its session first",
            vec![facts("wai", true), used],
            cx,
        );
    }

    fn config() -> WorktreeConfig {
        WorktreeConfig {
            copy: vec![".env".into(), "config/*.json".into()],
            setup: Some("pnpm install".into()),
            on_archive: Some("git push".into()),
            remove_on_archive: true,
            remove_merged_after_days: Some(14),
        }
    }

    /// The text of the page's three inputs.
    fn texts(view: &Entity<SettingsView>, cx: &mut VisualTestContext) -> Vec<String> {
        view.read_with(cx, |v, cx| {
            v.wt.inputs
                .iter()
                .map(|i| i.read(cx).value().to_string())
                .collect()
        })
    }

    #[gpui_kit::test]
    fn wt_fields_show_the_config(cx: &mut TestAppContext) {
        let (cx, view) = show_with(Some(listed(vec![])), config(), (true, false), cx);
        assert_eq!(
            texts(&view, cx),
            [".env, config/*.json", "pnpm install", "git push"]
        );
        for label in ["Copy files", "Setup script", "Archive script"] {
            assert!(find(&format!("wt-input-{label}"), cx).is_some(), "{label}");
        }
    }

    /// An empty field's example says it is one.
    #[gpui_kit::test]
    fn wt_empty_fields_give_an_example(cx: &mut TestAppContext) {
        let (cx, _view) = show(Some(listed(vec![])), cx);
        for (label, example) in [
            ("Copy files", "e.g. .env, config/*.json"),
            ("Setup script", "e.g. pnpm install"),
            ("Archive script", "e.g. git push"),
        ] {
            let field = find(&format!("wt-input-{label}"), cx).unwrap();
            let shown = cx.update(|window, _| {
                let inputs = window.find_all_by_role(gpui_kit::Role::TextInput);
                let mut inside = inputs.iter().filter(|i| i.path().starts_with(field.path()));
                inside.find_map(|i| i.placeholder().map(str::to_string))
            });
            assert_eq!(shown.as_deref(), Some(example), "{label}");
        }
    }

    /// The Clean up popup has the selects' room, whatever its words.
    #[gpui_kit::test]
    fn wt_cleanup_is_as_wide_as_a_select(cx: &mut TestAppContext) {
        for config in [WorktreeConfig::default(), config()] {
            let (cx, _view) = show_with(Some(listed(vec![])), config, (false, false), cx);
            let popup = find("wt-cleanup-button", cx).unwrap().bounds();
            assert_eq!(popup.size, size(px(super::FIELD), px(crate::campo::H)));
        }
    }

    #[gpui_kit::test]
    fn wt_script_fields_show_their_note(cx: &mut TestAppContext) {
        let (cx, _view) = show_with(Some(listed(vec![])), config(), (true, false), cx);
        let note = |label: &str, cx: &mut VisualTestContext| {
            find(&format!("wt-note-{label}"), cx).map(|n| n.label().unwrap_or_default().to_string())
        };
        assert_eq!(note("Setup script", cx).as_deref(), Some("Approved by you"));
        assert_eq!(
            note("Archive script", cx).as_deref(),
            Some("Not approved yet. wai asks before the first run")
        );
        let glyph = |label: &str, cx: &mut VisualTestContext| {
            find(&format!("wt-glyph-{label}"), cx).map(|g| {
                (
                    g.description().unwrap().to_string(),
                    g.label().unwrap().to_string(),
                )
            })
        };
        assert_eq!(
            glyph("Setup script", cx),
            Some(("CircleCheck".into(), "Success".into()))
        );
        assert_eq!(
            glyph("Archive script", cx),
            Some(("CircleAlert".into(), "Warning".into()))
        );
        let (cx, _view) = show(Some(listed(vec![])), cx);
        assert_eq!(
            note("Setup script", cx).as_deref(),
            Some("Runs in the new worktree before the session starts.")
        );
        assert_eq!(
            note("Archive script", cx).as_deref(),
            Some("Runs in the worktree when its last session is archived.")
        );
        assert!(glyph("Setup script", cx).is_none() && glyph("Archive script", cx).is_none());
    }

    #[gpui_kit::test]
    fn wt_switch_and_popup_show_the_config(cx: &mut TestAppContext) {
        let (cx, _view) = show_with(Some(listed(vec![])), config(), (false, false), cx);
        assert_eq!(find("wt-remove-switch", cx).unwrap().checked(), Some(true));
        assert_eq!(
            find("wt-cleanup", cx).unwrap().label(),
            Some("After 14 days")
        );
        let (cx, _view) = show(Some(listed(vec![])), cx);
        assert_eq!(find("wt-remove-switch", cx).unwrap().checked(), Some(false));
        assert_eq!(find("wt-cleanup", cx).unwrap().label(), Some("Never"));
        click("wt-cleanup", cx);
        let labels = cx.update(|window, cx| {
            window.render_frame(cx);
            let mut items = window.find_all_by_role(gpui_kit::Role::MenuItem);
            items.sort_by(|a, b| {
                a.bounds()
                    .origin
                    .y
                    .partial_cmp(&b.bounds().origin.y)
                    .unwrap()
            });
            items
                .iter()
                .filter_map(|i| i.label().map(str::to_string))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            labels,
            [
                "Never",
                "Right away",
                "After 1 day",
                "After 7 days",
                "After 30 days"
            ]
        );
    }

    /// Types `text` into input `ix`, replacing what it held.
    pub(crate) fn type_into(
        view: &Entity<SettingsView>,
        ix: usize,
        text: &str,
        cx: &mut VisualTestContext,
    ) {
        let input = view.read_with(cx, |v, _| v.wt.inputs[ix].clone());
        input.update_in(cx, |i, window, cx| {
            i.focus(window, cx);
            i.set_value("", window, cx);
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        if !text.is_empty() {
            cx.simulate_input(text);
        } else {
            cx.simulate_keystrokes("a backspace");
        }
    }

    #[gpui_kit::test]
    fn wt_fields_emit_their_change(cx: &mut TestAppContext) {
        let (cx, view) = show(Some(listed(vec![])), cx);
        cx.update(|window, _| window.activate_window());
        let seen = actions(&view, cx);
        let save = |c| WorktreeAction::Save(c);
        type_into(&view, 0, " .env , config/*.json,, ", cx);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            seen.borrow().last(),
            Some(&save(Change::WorktreeCopy(vec![
                ".env".into(),
                "config/*.json".into()
            ])))
        );
        type_into(&view, 1, "pnpm install", cx);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            seen.borrow().last(),
            Some(&save(Change::WorktreeSetup(Some("pnpm install".into()))))
        );
        // Blur commits too: leaving the field ends the edit.
        type_into(&view, 2, "git push", cx);
        cx.simulate_keystrokes("tab");
        assert_eq!(
            seen.borrow().last(),
            Some(&save(Change::WorktreeOnArchive(Some("git push".into()))))
        );
        type_into(&view, 1, "", cx);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            seen.borrow().last(),
            Some(&save(Change::WorktreeSetup(None)))
        );
        click("wt-remove-switch", cx);
        assert_eq!(
            seen.borrow().last(),
            Some(&save(Change::WorktreeRemoveOnArchive(true)))
        );
        click("wt-cleanup", cx);
        pick("After 7 days", cx);
        assert_eq!(
            seen.borrow().last(),
            Some(&save(Change::WorktreeRemoveMerged(Some(7))))
        );
        assert_eq!(seen.borrow().len(), 6, "each gesture saves once");
    }
}
