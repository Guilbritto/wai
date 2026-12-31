//! The list left of the sheet: the open sessions with their status, their groups and rows, and the
//! history of the agents.

use gpui_kit::*;
pub use wai_settings::canonical;

use crate::aurora;
use crate::chat::model::ScriptKind;
use crate::chat::{ChatItem, ChatModel, ChatSession, DraftView, TurnState};
use crate::lifecycle::Lifecycle;

mod ask;
mod card;
mod glyphs;
mod groups;
mod history;
mod keys;
mod list;
mod menus;
mod rows;

pub(crate) use ask::{AskId, asks, give};
pub(crate) use card::{RowHover, WAITS as CARD_WAITS};
pub(crate) use glyphs::{Spinning, disc_glyph, glyph_box, status_glyph};
pub(crate) use history::{clock_age, short_age};
pub(crate) use keys::HeldMenu;
pub(crate) use list::{
    Bucket, Child, LastFolder, LineCache, SEARCH, SessionList, child_rows, place, waits_for_you,
};
#[cfg(test)]
pub(crate) use list::{LINE_PLANS, ROW_DRAWS};
pub(crate) use menus::snooze_menu;
pub(crate) use rows::{KeyedMenu, SubagentLine, row};

/// The groups' swatches, in the order new groups take them.
pub(crate) const GROUP_COLORS: [fn(&App) -> Hsla; 6] = [
    aurora::tile_indigo,
    aurora::tile_teal,
    aurora::tile_purple,
    aurora::tile_pink,
    aurora::ambar,
    aurora::ok,
];

/// What a session row says on its second line: one status, the highest that holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Detail {
    Doing(String),
    Edit {
        who: Option<String>,
        file: String,
    },
    Approval {
        who: Option<String>,
        title: String,
    },
    Question {
        who: Option<String>,
        text: String,
    },
    Finished(usize),
    /// A new worktree's setup script waits for the user's yes.
    Setup,
    PlanWritten,
    MarkedDone,
    Until(String),
    /// Where the session's pull request stands (`pr::row`).
    Pr(String),
    Idle,
    Exited,
    Draft,
    /// It waits, and its question is under the row.
    Asked(String),
}

/// The row's status: Done and Snoozed first, then approval, question, error, working, plan
/// written, finished (with `files` changed) and idle.
pub(crate) fn detail(m: &ChatModel, files: usize) -> Detail {
    match m.lifecycle {
        Lifecycle::Done => return Detail::MarkedDone,
        Lifecycle::Snoozed { until, .. } => {
            return Detail::Until(crate::lifecycle::row_until(until, now()));
        }
        Lifecycle::Active => {}
    }
    match &m.state {
        TurnState::Working => Detail::Doing(m.activity().unwrap_or_else(|| "Thinking…".into())),
        TurnState::NeedsYou => {
            let who = |id: &Option<String>| {
                let sub = m.subagents.iter().find(|s| Some(&s.id) == id.as_ref());
                sub.map(|s| s.title.clone())
            };
            let unprefixed = |text: &str, who: &Option<String>| match who {
                Some(name) => text
                    .strip_prefix(&format!("{name}: "))
                    .unwrap_or(text)
                    .to_string(),
                None => text.to_string(),
            };
            let permission = m.waiting.iter().find_map(|i| match i {
                ChatItem::Permission { request, .. } => Some(request),
                _ => None,
            });
            let question = m.waiting.iter().find_map(|i| match i {
                ChatItem::Question { request, .. } => Some(request),
                _ => None,
            });
            let setup = m
                .waiting
                .iter()
                .any(|i| matches!(i, ChatItem::ScriptAsk(a) if a.kind == ScriptKind::Setup));
            match (permission, question) {
                _ if setup => Detail::Setup,
                (Some(request), _) => {
                    let who = who(&request.subagent);
                    let files = m.items.iter().rev().find_map(|item| match item {
                        ChatItem::Tool(t) if t.id == request.tool_call_id => {
                            let paths: std::collections::HashSet<_> =
                                t.diffs.iter().map(|d| &d.path).collect();
                            Some(paths.len())
                        }
                        _ => None,
                    });
                    match &request.diff {
                        _ if files > Some(1) => Detail::Edit {
                            file: format!("{} files", files.unwrap_or_default()),
                            who,
                        },
                        Some(diff) => Detail::Edit {
                            file: (diff.path.file_name())
                                .map_or_else(String::new, |f| f.to_string_lossy().into_owned()),
                            who,
                        },
                        None => Detail::Approval {
                            title: unprefixed(&request.title, &who),
                            who,
                        },
                    }
                }
                (None, Some(request)) => {
                    let who = who(&request.subagent);
                    Detail::Question {
                        text: unprefixed(&request.message, &who),
                        who,
                    }
                }
                _ => Detail::Doing(m.activity().unwrap_or_default()),
            }
        }
        TurnState::Error(_) => Detail::Exited,
        TurnState::Idle if m.plan_written => Detail::PlanWritten,
        TurnState::Idle if m.done => Detail::Finished(files),
        TurnState::Idle => Detail::Idle,
    }
}

/// The row's second line: an Active or Done session with a pull request reads where it stands
/// (and a session snoozed until its checks finish); Working, Needs You and a timed snooze keep
/// `status`.
pub(crate) fn pr_line(status: &Detail, pr: Option<&wai_settings::PullRequest>) -> Detail {
    match (status, pr) {
        (
            Detail::Idle | Detail::Finished(_) | Detail::PlanWritten | Detail::MarkedDone,
            Some(pr),
        ) => Detail::Pr(crate::pr::row(pr).subtitle),
        (Detail::Until(_), Some(pr)) if pr.until_checks => Detail::Pr(crate::pr::row(pr).subtitle),
        _ => status.clone(),
    }
}

/// A row's status in plain words.
pub(crate) fn words(detail: &Detail) -> String {
    let lead = |who: &Option<String>, wants: String| match who {
        Some(name) => format!("{name} {wants}"),
        None => {
            let mut chars = wants.chars();
            chars
                .next()
                .map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
        }
    };
    match detail {
        Detail::Doing(text) => text.clone(),
        Detail::Edit { who, file } => lead(who, format!("wants to edit {file}")),
        Detail::Approval { who, title } => lead(who, format!("wants approval: {title}")),
        Detail::Question { who, text } => lead(who, format!("asks: {text}")),
        Detail::Finished(0) => "Finished".into(),
        Detail::Finished(1) => "Finished, 1 file changed".into(),
        Detail::Finished(n) => format!("Finished, {n} files changed"),
        Detail::Setup => "Waiting to run setup".into(),
        Detail::PlanWritten => "Plan written".into(),
        Detail::MarkedDone => "Marked as done".into(),
        Detail::Until(text) | Detail::Pr(text) | Detail::Asked(text) => text.clone(),
        Detail::Idle => "Idle".into(),
        Detail::Exited => "Agent exited, restart to continue".into(),
        Detail::Draft => "Not started".into(),
    }
}

/// A subagent row's height.
const SUB_ROW_HEIGHT: f32 = 24.;

/// "1 needs you", "3 need you".
pub(crate) fn needs_words(n: usize) -> String {
    match n {
        1 => "1 needs you".into(),
        n => format!("{n} need you"),
    }
}

pub(crate) fn session_title(s: &ChatSession) -> &str {
    s.model.shown_title().unwrap_or("New session")
}

pub(crate) fn draft_title(draft: &Entity<DraftView>, cx: &App) -> String {
    let starting = draft.read(cx).starting.as_ref().map(|chat| chat.read(cx));
    let title = starting.and_then(|s| s.model.shown_title());
    title.unwrap_or("New session").to_string()
}

/// The wall clock the row menu and the Snooze presets read; a test pins it.
pub(crate) fn now() -> chrono::DateTime<chrono::Local> {
    #[cfg(test)]
    if let Some(at) = tests::CLOCK.with(|c| c.get()) {
        return at;
    }
    chrono::Local::now()
}

#[cfg(test)]
pub(crate) mod tests;
