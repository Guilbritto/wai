//! Project work items. A pending review may be restored, a running turn is never relaunched.
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, TimeZone};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use super::super::model::{HandoffArtifact, Outcome, Post, Receipt, Target};
use super::super::runs::{Run, when_label};
use super::super::view::first_line;
use super::super::{Bots, Page};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::bots) struct WorkItem {
    pub id: u64,
    pub bot: usize,
    pub title: String,
    pub criterion: String,
    pub created: i64,
    pub origin: String,
    pub due: Option<i64>,
    pub done: Option<Outcome>,
    pub events: Vec<(i64, String)>,
    pub messages: Vec<Post>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<HandoffArtifact>,
}

impl WorkItem {
    pub(in crate::bots) fn from_run(id: u64, run: &Run, receipt: &Receipt) -> Self {
        let mut item = Self {
            id,
            bot: run.bot,
            title: run.title.clone(),
            origin: run.title.clone(),
            created: run.started,
            events: vec![(
                run.started,
                format!(
                    "Criado pela execução #{} da automação {}",
                    run.id, run.title
                ),
            )],
            ..Self::default()
        };
        item.reply(receipt);
        item
    }

    pub fn waiting(&self, now: i64) -> bool {
        self.due.is_some_and(|due| due > now)
    }

    pub(super) fn event(&mut self, label: impl Into<String>) {
        self.events
            .push((Local::now().timestamp_millis(), label.into()));
    }

    fn reply(&mut self, receipt: &Receipt) {
        if let Some(artifact) = &receipt.artifact {
            let has_delivery = !artifact.files.is_empty()
                || artifact.branch.is_some()
                || artifact.worktree.is_some();
            if receipt.outcome == Outcome::Completed || (self.delivery.is_none() && has_delivery) {
                self.delivery = Some(artifact.clone());
            }
        }
        self.events.push((
            receipt.finished,
            format!("Execução · {}", receipt.outcome.label()),
        ));
        self.messages.push(Post {
            author: Some(self.bot),
            former: None,
            text: if receipt.answer.is_empty() {
                receipt
                    .failures
                    .first()
                    .cloned()
                    .unwrap_or_else(|| receipt.outcome.label().into())
            } else {
                receipt.answer.clone()
            },
            time: receipt.finished,
            outcome: Some(receipt.outcome),
            from: None,
            session: receipt.session.clone(),
        });
    }
}

/// Ephemeral controls, reset on project change.
#[derive(Default)]
pub(in crate::bots) struct Board {
    pub current: Option<u64>,
    pub completed: bool,
    pub fading: Option<u64>,
    pub creating: Option<(usize, Entity<InputState>, Entity<InputState>)>,
    pub reassign: bool,
    pub custom: Option<Entity<InputState>>,
    pub comment: Option<Entity<TextareaState>>,
    pub pending_discard_wt: bool,
    _submit: Option<Subscription>,
}

impl Bots {
    pub(in crate::bots) fn next_item_id(&self) -> u64 {
        self.store
            .items
            .iter()
            .map(|i| i.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    pub(in crate::bots) fn item_title(&self) -> &str {
        self.store
            .items
            .iter()
            .find(|i| Some(i.id) == self.board.current && i.bot == self.focus)
            .map_or("Item de trabalho", |i| i.title.as_str())
    }

    pub(in crate::bots) fn record_item_reply(&mut self, id: u64, bot: usize, receipt: &Receipt) {
        if let Some(item) = self
            .store
            .items
            .iter_mut()
            .find(|i| i.id == id && i.bot == bot)
        {
            item.reply(receipt);
        }
    }

    pub(in crate::bots) fn discard_item_worktree(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(wt) = self
            .store
            .items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| i.delivery.as_ref()?.worktree.clone())
        else {
            self.board.pending_discard_wt = false;
            return;
        };
        self.board.pending_discard_wt = false;
        let canon_wt = wt.canonicalize().unwrap_or_else(|_| wt.clone());
        let in_use = self.jobs.iter().any(|j| {
            let job_wt = j
                .worktree
                .as_ref()
                .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()));
            let sess_wt = j.session.as_ref().map(|s| {
                let cwd = &s.read(cx).cwd;
                cwd.canonicalize().unwrap_or_else(|_| cwd.clone())
            });
            job_wt
                .as_ref()
                .is_some_and(|p| p == &canon_wt || p.starts_with(&canon_wt))
                || sess_wt
                    .as_ref()
                    .is_some_and(|p| p == &canon_wt || p.starts_with(&canon_wt))
        });
        if in_use {
            return self.warn("Esta worktree está em uso por uma execução ativa.", cx);
        }
        let shared = self.store.items.iter().any(|i| {
            i.id != id
                && i.delivery
                    .as_ref()
                    .and_then(|d| d.worktree.as_ref())
                    .is_some_and(|p| p.canonicalize().unwrap_or_else(|_| p.clone()) == canon_wt)
        });
        if shared {
            return self.warn(
                "Esta worktree também é referenciada por outro item aberto.",
                cx,
            );
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let (wt_root, main_root, _branch) =
                        crate::git::worktree_info(&wt).ok_or_else(|| {
                            "Worktree inválida, com symlink ou fora de .worktrees/.".to_owned()
                        })?;
                    // Never force-delete uncommitted work or the branch when removing only the worktree.
                    crate::git::remove_worktree(&main_root, &wt_root, None, false).map(|()| wt_root)
                })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(removed_root) => {
                    for b in &mut this.store.bots {
                        if let Some((sid, _, _, true)) = b.last_session.as_ref() {
                            let matches_wt = b.receipts.iter().any(|r| {
                                r.session.as_ref().is_some_and(|sr| sr.id == *sid)
                                    && r.artifact
                                        .as_ref()
                                        .and_then(|a| a.worktree.as_ref())
                                        .is_some_and(|p| {
                                            p.canonicalize()
                                                .unwrap_or_else(|_| p.clone())
                                                .starts_with(&removed_root)
                                        })
                            });
                            if matches_wt {
                                b.last_session = None;
                            }
                        }
                    }
                    if let Some(item) = this.store.items.iter_mut().find(|i| i.id == id) {
                        if let Some(delivery) = item.delivery.as_mut() {
                            delivery.worktree = None;
                        }
                        item.event("Worktree removida (branch preservada)");
                    }
                    this.changed(cx);
                    this.warn("Worktree removida. A branch foi preservada.", cx);
                }
                Err(err) => {
                    this.warn(format!("Não foi possível remover a worktree: {err}"), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(in crate::bots) fn create_item(
        &mut self,
        title: String,
        criterion: String,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        if title.trim().is_empty() {
            self.warn("Dê um título ao item.", cx);
            return None;
        }
        let id = self.next_item_id();
        let mut item = WorkItem {
            id,
            bot: self.focus,
            title: title.trim().into(),
            criterion: criterion.trim().into(),
            created: Local::now().timestamp_millis(),
            ..Default::default()
        };
        item.event("Criado por você");
        self.store.items.insert(0, item);
        self.board.creating = None;
        self.board.completed = false;
        self.changed(cx);
        Some(id)
    }

    pub(in crate::bots) fn open_item(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self
            .store
            .items
            .iter()
            .find(|i| i.id == id && i.bot == self.focus)
        else {
            return;
        };
        let name = &self.store.bots[item.bot].current.profile.name;
        let input = cx.new(|cx| {
            let mut field = TextareaState::new(window, cx)
                .auto_grow(1, 5)
                .placeholder(format!("Comentar ou pedir algo para {name}…"));
            field.set_submit_on_enter(true, cx);
            field
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                this.send_comment(w, cx);
            }
        });
        self.board = Board {
            current: Some(id),
            comment: Some(input),
            _submit: Some(sub),
            ..Default::default()
        };
        self.go(Page::Item, cx);
    }

    /// The first time a conversation task is tracked, bind the item to that exact job.
    pub(in crate::bots) fn track_task(
        &mut self,
        job: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(j) = self
            .jobs
            .iter()
            .find(|j| j.id == job && j.bot == self.focus)
        else {
            return;
        };
        if let Some(id) = j.item {
            self.open_item(id, window, cx);
            return;
        }
        let now = Local::now().timestamp_millis() - j.elapsed_ms();
        let id = self.next_item_id();
        let item = WorkItem {
            id,
            bot: j.bot,
            title: first_line(&j.task),
            created: now,
            events: vec![(now, "Criado a partir da conversa".into())],
            messages: vec![Post {
                author: None,
                former: None,
                text: j.task.clone(),
                time: now,
                outcome: None,
                from: None,
                session: None,
            }],
            ..Default::default()
        };
        self.store.items.insert(0, item);
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == job) {
            j.item = Some(id);
        }
        self.changed(cx);
        self.open_item(id, window, cx);
    }

    #[cfg(feature = "demo")]
    pub(in crate::bots) fn first_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.store.items.iter().find(|i| i.bot == self.focus) {
            self.open_item(item.id, window, cx);
        } else if let Some(job) = self
            .jobs
            .iter()
            .find(|j| j.bot == self.focus && j.case.is_none())
        {
            self.track_task(job.id, window, cx);
        } else {
            self.go(Page::Today, cx);
        }
    }

    pub(super) fn send_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Item || self.store.blocked {
            return;
        }
        let Some(input) = self.board.comment.clone() else {
            return;
        };
        let text = input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let bot = self.focus;
        if self.store.bots[bot].paused || self.jobs.iter().any(|j| j.involves(bot)) {
            self.warn(
                "Aguarde a tarefa atual ou retome o bot antes de enviar.",
                cx,
            );
            return;
        }
        let Some(item) = self
            .store
            .items
            .iter_mut()
            .find(|i| Some(i.id) == self.board.current && i.bot == bot && i.done.is_none())
        else {
            return;
        };
        self.board.pending_discard_wt = false;
        let id = item.id;
        let task = format!(
            "Item #{} · {}\nPronto quando: {}\n\n{}",
            id, item.title, item.criterion, text
        );
        let posted_at = Local::now().timestamp_millis();
        let mut post = Post {
            author: None,
            former: None,
            text,
            time: posted_at,
            outcome: None,
            from: None,
            session: None,
        };
        item.messages.push(post.clone());
        item.due = None;
        item.event("Você enviou uma mensagem");
        post.text = task.clone();
        self.store.post(Target::Direct(bot), post);
        input.update(cx, |field, cx| field.set_value("", window, cx));
        self.enqueue(
            Target::Direct(bot),
            bot,
            task,
            Default::default(),
            None,
            Default::default(),
            false,
            cx,
        );
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == self.sequence) {
            job.item = Some(id);
            job.post_time = Some(posted_at);
        }
        self.changed(cx);
    }

    pub(super) fn edit_item(&mut self, change: impl FnOnce(&mut WorkItem), cx: &mut Context<Self>) {
        self.board.pending_discard_wt = false;
        if self
            .jobs
            .iter()
            .any(|j| j.item.is_some() && j.item == self.board.current)
        {
            self.warn("Interrompa a execução antes de alterar o item.", cx);
            return;
        }
        let Some(item) = self
            .store
            .items
            .iter_mut()
            .find(|i| Some(i.id) == self.board.current && i.bot == self.focus)
        else {
            return;
        };
        change(item);
        self.focus = item.bot;
        self.board.reassign = false;
        self.board.custom = None;
        self.notice = None;
        self.changed(cx);
    }

    pub(super) fn defer_item(&mut self, choice: usize, cx: &mut Context<Self>) {
        let now = Local::now();
        let at = |days, hour| {
            let date = now.date_naive() + Duration::days(days);
            Local
                .from_local_datetime(&date.and_hms_opt(hour, 0, 0)?)
                .earliest()
        };
        let until: Option<DateTime<Local>> = match choice {
            0 => Some(now + Duration::hours(3)),
            1 => at(0, 20),
            2 => at(1, 9),
            3 => at(7 - i64::from(now.weekday().num_days_from_monday()), 9),
            _ => self
                .board
                .custom
                .as_ref()
                .and_then(|f| {
                    NaiveDateTime::parse_from_str(f.read(cx).value().trim(), "%d/%m/%Y %H:%M").ok()
                })
                .and_then(|t| Local.from_local_datetime(&t).single()),
        };
        let Some(until) = until.filter(|t| *t > now) else {
            self.warn("Escolha uma data e hora futuras.", cx);
            return;
        };
        let due = until.timestamp_millis();
        self.edit_item(
            |item| {
                item.due = Some(due);
                item.event(format!("Adiado para {}", when_label(due, now)));
            },
            cx,
        );
    }

    pub(super) fn set_item_done(&mut self, outcome: Option<Outcome>, cx: &mut Context<Self>) {
        self.edit_item(
            |item| {
                item.done = outcome;
                item.due = None;
                item.event(outcome.map_or("Reaberto", Outcome::label));
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::WorkItem;
    use crate::bots::model::{HandoffArtifact, Outcome, Receipt};
    use std::path::PathBuf;

    fn receipt(outcome: Outcome, artifact: Option<HandoffArtifact>) -> Receipt {
        Receipt {
            turns: Some(1),
            revision: 1,
            case: None,
            label: "task".into(),
            agent: "claude".into(),
            model: None,
            folder: PathBuf::from("."),
            finished: 1,
            seconds: 1,
            tools: 0,
            edits: 0,
            cost: None,
            outcome,
            failures: vec![],
            answer: "ok".into(),
            session: None,
            artifact,
        }
    }

    #[test]
    fn reply_preserves_existing_delivery_on_cancelled_followup() {
        let mut item = WorkItem::default();
        let initial = HandoffArtifact {
            branch: Some("wai/bot-atlas".into()),
            worktree: Some(PathBuf::from("/repo/.worktrees/bot-atlas")),
            files: vec!["src/lib.rs".into()],
            ..Default::default()
        };
        item.reply(&receipt(Outcome::Completed, Some(initial.clone())));
        assert_eq!(item.delivery.as_ref(), Some(&initial));
        // A cancelled follow-up turn with no branch/worktree must not wipe the prior delivery.
        item.reply(&receipt(
            Outcome::Cancelled,
            Some(HandoffArtifact::default()),
        ));
        assert_eq!(item.delivery.as_ref(), Some(&initial));
    }
}
