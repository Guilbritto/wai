//! A question to an agent that never shows: a hidden ACP session on the session's agent. Its
//! text is collected until the turn ends, then the session closes. The id is remembered (last
//! `KEPT`) so late events, History and the transcript never see it.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{Context, Task};
use wai_agent::{PromptBlock, SessionEvent};

use crate::agents::RegistryEvent;
use crate::proc;
use crate::workspace::Workspace;

const KEPT: usize = 200;

pub(crate) struct HiddenAsk {
    text: String,
    done: smol::channel::Sender<Result<String, String>>,
}

impl Workspace {
    /// Asks `agent` `prompt` in `cwd`; the reply is its text. The deadline covers starting the
    /// session too. Permissions and questions are refused (`unrouted`).
    #[allow(dead_code)] // ponytail: Phases 5-8 wire the commit and pull request drafts.
    pub(crate) fn ask_hidden(
        &mut self,
        agent: &str,
        cwd: PathBuf,
        prompt: String,
        timeout: Duration,
        cx: &mut Context<Self>,
    ) -> Task<Result<String, String>> {
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(agent, cx)) else {
            return Task::ready(Err(format!("{agent} is not available")));
        };
        let timer = cx.background_executor().timer(timeout);
        cx.spawn(async move |this, cx| {
            let (tx, rx) = smol::channel::bounded(1);
            let mut id: Option<String> = None;
            let result = {
                let work = async {
                    let started =
                        (handle.new_session(cwd, Vec::new()).await).map_err(|e| e.to_string())?;
                    id = Some(started.id.clone());
                    this.update(cx, |w, cx| w.hold_hidden(&started.id, tx, cx))
                        .map_err(|e| e.to_string())?;
                    handle.prompt(started.id, vec![PromptBlock::Text(prompt)]);
                    rx.recv().await.map_err(|e| e.to_string()).and_then(|r| r)
                };
                let deadline = async {
                    timer.await;
                    Err(proc::timed_out(timeout))
                };
                smol::future::or(work, deadline).await
            };
            if let Some(id) = id {
                if result.is_err() {
                    handle.cancel(id.clone());
                }
                handle.close_session(id.clone()).await.ok();
                this.update(cx, |w, _| w.hidden_asks.remove(&id)).ok();
            }
            result
        })
    }

    fn hold_hidden(
        &mut self,
        id: &str,
        done: smol::channel::Sender<Result<String, String>>,
        cx: &mut Context<Self>,
    ) {
        self.hidden_sessions.push(id.to_string());
        let extra = self.hidden_sessions.len().saturating_sub(KEPT);
        self.hidden_sessions.drain(..extra);
        let ask = HiddenAsk {
            text: String::new(),
            done,
        };
        self.hidden_asks.insert(id.to_string(), ask);
        self.save_state(cx);
    }

    /// True when `event` belongs to a hidden session: it is consumed here, before any extension,
    /// transcript or notification hears of it.
    pub(crate) fn route_hidden(&mut self, event: &RegistryEvent) -> bool {
        let (RegistryEvent::Session { session, .. } | RegistryEvent::TurnEnded { session, .. }) =
            event
        else {
            return false;
        };
        if !self.hidden_sessions.contains(session) {
            return false;
        }
        let Some(ask) = self.hidden_asks.get_mut(session) else {
            return true;
        };
        match event {
            RegistryEvent::Session {
                event: SessionEvent::AgentText(text),
                ..
            } => ask.text.push_str(text),
            RegistryEvent::TurnEnded { .. } => {
                let text = ask.text.trim();
                let reply = match text.is_empty() {
                    true => Err("The agent sent no reply".to_string()),
                    false => Ok(text.to_string()),
                };
                ask.done.try_send(reply).ok();
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::TestAppContext;
    use wai_ext::HostEvent;
    use wai_settings::AppState;

    use crate::workspace::tests::{
        fake_settings, history_settings, load_history, open, open_at, wait_until,
    };

    type Got = Rc<RefCell<Option<Result<String, String>>>>;

    fn ask(
        workspace: &gpui_kit::Entity<crate::workspace::Workspace>,
        cx: &mut gpui_kit::VisualTestContext,
    ) -> Got {
        let got: Got = Rc::default();
        let slot = got.clone();
        let task = workspace.update(cx, |w, cx| {
            let cwd = std::env::temp_dir();
            w.ask_hidden("fake", cwd, "question".into(), Duration::from_secs(60), cx)
        });
        cx.spawn(async move |_| {
            *slot.borrow_mut() = Some(task.await);
        })
        .detach();
        got
    }

    #[gpui_kit::test]
    fn cpr_hidden_ask_returns_the_agents_reply(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings("--reply \"42 is the answer\""));
        let got = ask(&workspace, cx);
        wait_until(cx, "the reply", |_| got.borrow().is_some());
        assert_eq!(
            got.borrow().clone(),
            Some(Ok("42 is the answer".to_string()))
        );
    }

    #[gpui_kit::test]
    fn cpr_hidden_ask_never_reaches_a_transcript_or_extensions(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let path = std::env::temp_dir().join(format!("wai-hidden-{}.json", std::process::id()));
        // A state without `approved` approves today's settings; a missing file approves nothing.
        std::fs::write(&path, "{}").unwrap();
        let (workspace, cx) = open_at(cx, fake_settings("--reply hi"), Some(path.clone()));
        let got = ask(&workspace, cx);
        wait_until(cx, "the reply", |_| got.borrow().is_some());
        assert_eq!(got.borrow().clone(), Some(Ok("hi".to_string())));
        workspace.read_with(cx, |w, cx| {
            assert!(w.sessions.is_empty());
            let sent = w.ext_host.read(cx).sent.borrow();
            let heard = sent.iter().any(|e| {
                matches!(
                    e,
                    HostEvent::TurnEnded { .. } | HostEvent::SessionUpdate { .. }
                )
            });
            assert!(!heard, "{sent:?}");
            let kept = AppState::load(&path).hidden_sessions;
            assert_eq!(kept, w.hidden_sessions);
            assert_eq!(kept.len(), 1);
        });
        std::fs::remove_file(&path).ok();
    }

    #[gpui_kit::test]
    fn cpr_hidden_ask_refuses_permissions(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let flags = "--ask-permission --reply done";
        let (workspace, cx) = open(cx, fake_settings(flags));
        let got = ask(&workspace, cx);
        wait_until(cx, "the reply", |_| got.borrow().is_some());
        let reply = got.borrow().clone().unwrap().unwrap();
        assert!(reply.contains("chose:cancelled"), "{reply}");
    }

    #[gpui_kit::test]
    fn cpr_hidden_ask_past_its_deadline_times_out(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let flags = "--reply 'a b c d' --chunk-delay-ms 600000";
        let (workspace, cx) = open(cx, fake_settings(flags));
        let got = ask(&workspace, cx);
        wait_until(cx, "the ask to start", |cx| {
            workspace.read_with(cx, |w, _| !w.hidden_asks.is_empty())
        });
        cx.executor().advance_clock(Duration::from_secs(61));
        wait_until(cx, "the timeout", |_| got.borrow().is_some());
        assert_eq!(
            got.borrow().clone(),
            Some(Err("Timed out after 60s".to_string()))
        );
    }

    #[gpui_kit::test]
    fn cpr_hidden_sessions_stay_out_of_history(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, history_settings(3));
        workspace.update(cx, |w, _| w.hidden_sessions = vec!["session-1".into()]);
        let rows = load_history(&workspace, 2, cx);
        let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
        assert!(!ids.contains(&"session-1"), "{ids:?}");
    }
}
