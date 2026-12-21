//! Settings > Worktrees: the project's worktrees and its `[worktree]` settings.

use std::path::PathBuf;

use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use wai_ext::panel::Tone;
use wai_settings::Change;
use wai_settings::worktree::WorktreeConfig;

use super::{SettingsView, card, named, setting, titled};
use crate::appearance::fonts;
use crate::worktrees::{Page, RowFacts, status_line};
use crate::{campo, path_field};

/// What the workspace read for the open project.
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

impl SettingsView {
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
        let off = |label: &'static str, hint: &'static str, cx: &App| {
            let left = named(label, Some(hint.into()), "", cx)
                .id(format!("wt-setting-{label}"))
                .aria_label(label)
                .test_support();
            setting(left, div())
        };
        let titled = |title: &'static str, body: Div, cx: &App| {
            div()
                .id(format!("wt-card-{title}"))
                .aria_label(title)
                .child(titled(title, body, None, cx))
                .test_support()
        };
        let created = card(
            [
                off(
                    "Copy files",
                    "Untracked files the new worktree needs, such as secrets.",
                    cx,
                ),
                off("Setup script", "Runs in the new worktree, once.", cx),
            ],
            cx,
        );
        let archived = card(
            [
                off(
                    "Archive script",
                    "Runs in the worktree when its session is archived.",
                    cx,
                ),
                off(
                    "Remove the worktree",
                    "Only when it has no uncommitted changes.",
                    cx,
                ),
            ],
            cx,
        );
        let clean = card(
            [off(
                "Remove worktrees whose pull request merged",
                "Never while a session still uses it.",
                cx,
            )],
            cx,
        );
        let note = h_flex()
            .id("wt-note")
            .aria_label(NOTE.map(|(t, _)| t).concat())
            .flex_wrap()
            .px_4()
            .text_size(fonts::ui(cx, 12.))
            .text_color(muted)
            .children(NOTE.map(|(text, code)| {
                match code {
                    true => div()
                        .font_family(fonts::editor_family(cx))
                        .child(text)
                        .into_any_element(),
                    false => div().child(text).into_any_element(),
                }
            }))
            .test_support();
        v_flex()
            .gap(px(22.))
            .children(list)
            .child(titled("When a Worktree Is Created", created, cx))
            .child(titled("When Its Session Is Archived", archived, cx))
            .child(titled("Clean Up", clean, cx))
            .child(note)
    }

    fn worktree_row(&self, row: &RowFacts, default: &str, now: i64, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let name = &row.name;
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
            false => {
                let line = status_line(row, default, now);
                v_flex()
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
                            .child(
                                Icon::new(line.icon)
                                    .with_size(px(12.))
                                    .text_color(campo::tone_color(line.tone, cx)),
                            )
                            .child(line.text)
                            .test_support(),
                    )
            }
        };
        let delete = row
            .merged
            .is_some()
            .then(|| campo::danger(Button::new(format!("wt-delete-{name}")).label("Delete"), cx));
        let body = (body.id(format!("wt-row-{name}")).aria_label(name.clone())).test_support();
        setting(body, h_flex().gap_2().children(delete))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use wai_settings::Settings;

    use super::{Page, RowFacts, WorktreesPage};
    use crate::settings_view::{Section, SettingsView};
    use crate::workspace::tests::open;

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
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Worktrees, None, window, cx)
        });
        let view = workspace
            .read_with(cx, |w, _| w.settings_view())
            .expect("the settings modal");
        view.update(cx, |v, cx| {
            v.data.worktrees = WorktreesPage {
                page,
                ..Default::default()
            };
            cx.notify();
        });
        cx.run_until_parked();
        (cx, view)
    }

    pub(super) fn find(
        id: &str,
        cx: &mut VisualTestContext,
    ) -> Option<gpui_kit::test::ElementSnapshot> {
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
            "When a Worktree Is Created",
            "When Its Session Is Archived",
            "Clean Up",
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
        main.path = home.join("code/wai");
        let (cx, _view) = show(Some(listed(vec![main])), cx);
        assert_eq!(find("wt-branch-wai", cx).unwrap().label(), Some("main"));
        assert_eq!(find("wt-path-wai", cx).unwrap().label(), Some("~/code/wai"));
        assert_eq!(
            find("wt-tag-wai", cx).unwrap().label(),
            Some("Main checkout")
        );
    }

    #[gpui_kit::test]
    fn wt_rows_show_their_status_line(cx: &mut TestAppContext) {
        let mut dirty = facts("dirty", false);
        dirty.uncommitted = 3;
        let mut ahead = facts("ahead", false);
        ahead.ahead = 2;
        let rows = vec![
            facts("wai", true),
            dirty.clone(),
            ahead.clone(),
            facts("same", false),
        ];
        let want: Vec<_> = rows[1..]
            .iter()
            .map(|r| {
                (
                    r.name.clone(),
                    crate::worktrees::status_line(r, "main", 0).text,
                )
            })
            .collect();
        let (cx, _view) = show(Some(listed(rows)), cx);
        for (name, text) in want {
            let shown = find(&format!("wt-status-{name}"), cx).unwrap();
            assert_eq!(shown.label(), Some(text.as_str()), "{name}");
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
        assert!(find("wt-delete-open", cx).is_none());
        assert!(find("wt-delete-wai", cx).is_none());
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
}
