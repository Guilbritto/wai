//! Settings > Worktrees: the project's worktrees and its `[worktree]` settings.

use std::path::PathBuf;

use gpui_kit::*;
use wai_settings::Change;
use wai_settings::worktree::WorktreeConfig;

use super::SettingsView;
use crate::worktrees::Page;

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

impl SettingsView {
    pub(super) fn worktrees_page(&self, _cx: &mut Context<Self>) -> Div {
        div()
    }
}
