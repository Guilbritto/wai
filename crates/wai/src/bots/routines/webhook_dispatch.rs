//! Local webhook delivery tracking, testing, and dispatch.
use std::collections::VecDeque;

use chrono::Utc;
use gpui_kit::Context;

use super::super::Bots;
use super::github_events::Event;
use super::scheduler::When;

impl Bots {
    #[allow(clippy::too_many_arguments)]
    fn record_webhook_delivery(
        &mut self,
        handle: &str,
        topic: Option<String>,
        status: u16,
        detail: impl Into<String>,
        started: std::time::Instant,
        test: bool,
        cx: &mut Context<Self>,
    ) {
        push_webhook_delivery(
            &mut self.webhook_log,
            super::super::webhook::WebhookDelivery {
                time: Utc::now().timestamp_millis(),
                handle: handle.to_owned(),
                topic,
                status,
                detail: detail.into(),
                latency_ms: started.elapsed().as_millis() as u64,
                test,
            },
        );
        cx.notify();
    }

    pub(in crate::bots) fn test_webhook(&mut self, bot: usize, cx: &mut Context<Self>) {
        let started = std::time::Instant::now();
        let Some(entry) = self.store.bots.get(bot) else {
            return;
        };
        let handle = entry.current.profile.handle.clone();
        if self.store.blocked {
            let msg = "Biblioteca bloqueada.";
            self.record_webhook_delivery(
                &handle,
                Some("wai.test".into()),
                503,
                msg,
                started,
                true,
                cx,
            );
            self.warn(msg, cx);
            return;
        }
        let paused = entry.paused;
        let active_hooks: Vec<String> = self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == bot && r.on())
            .filter_map(|r| match r.when() {
                When::Webhook(spec) => Some(spec.topic),
                _ => None,
            })
            .collect();
        let total_active = active_hooks.len();
        let matching_test = active_hooks
            .iter()
            .filter(|topic| webhook_matches(topic, Some("wai.test")))
            .count();
        let port_note = self
            .webhook_port
            .map_or("porta offline".to_owned(), |p| format!("127.0.0.1:{p}"));
        let (status, msg) = if self.webhook_port.is_none() {
            (
                503,
                format!(
                    "Servidor local offline · {total_active} automação(ões) de webhook ligada(s)."
                ),
            )
        } else if paused {
            (409, format!("Bot pausado ({port_note})."))
        } else if !self.can_run(bot) {
            (409, format!("Bot ocupado com outra tarefa ({port_note})."))
        } else if matching_test == 0 {
            (
                200,
                format!(
                    "Teste local ok ({port_note}) · 0 para wai.test ({total_active} automação(ões) ativa(s))."
                ),
            )
        } else {
            (
                202,
                format!(
                    "Teste local ok ({port_note}) · {matching_test}/{total_active} automação(ões) correspondem a wai.test."
                ),
            )
        };
        self.record_webhook_delivery(
            &handle,
            Some("wai.test".into()),
            status,
            msg.clone(),
            started,
            true,
            cx,
        );
        self.warn(msg, cx);
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(in crate::bots) fn webhook_call(
        &mut self,
        call: super::super::webhook::WebhookCall,
        cx: &mut Context<Self>,
    ) {
        use super::super::webhook::WebhookResponse;
        let started = std::time::Instant::now();
        if self.store.blocked {
            let msg = "A biblioteca de bots deste projeto está bloqueada.";
            let _ = call.reply.try_send(WebhookResponse::err(503, msg));
            self.record_webhook_delivery(&call.handle, call.topic, 503, msg, started, false, cx);
            return;
        }
        let now_ms = Utc::now().timestamp_millis();
        let Some(bot) = self
            .store
            .bots
            .iter()
            .position(|b| b.current.profile.handle == call.handle)
        else {
            let msg = format!("Bot @{} não encontrado.", call.handle);
            let _ = call.reply.try_send(WebhookResponse::err(404, msg.clone()));
            self.record_webhook_delivery(&call.handle, call.topic, 404, msg, started, false, cx);
            return;
        };
        if !self.store.bots[bot].accepts_webhook_secret(&call.secret, now_ms) {
            let msg = "Segredo inválido.";
            let _ = call.reply.try_send(WebhookResponse::err(401, msg));
            self.record_webhook_delivery(&call.handle, call.topic, 401, msg, started, false, cx);
            return;
        }
        let name = self.store.bots[bot].current.profile.name.clone();
        if self.store.bots[bot].paused {
            let msg = format!("{name} está pausado.");
            let _ = call.reply.try_send(WebhookResponse::err(409, msg.clone()));
            self.record_webhook_delivery(&call.handle, call.topic, 409, msg, started, false, cx);
            return;
        }
        let matching: Vec<u64> = self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == bot && r.on())
            .filter(|r| {
                matches!(r.when(), When::Webhook(ref spec) if webhook_matches(&spec.topic, call.topic.as_deref()))
            })
            .map(|r| r.id)
            .collect();
        if matching.is_empty() {
            let msg = format!("Nenhuma automação de webhook ligada para @{}.", call.handle);
            let _ = call.reply.try_send(WebhookResponse::ok(0, msg.clone()));
            self.record_webhook_delivery(&call.handle, call.topic, 200, msg, started, false, cx);
            return;
        }
        if !self.can_run(bot) {
            let msg = format!("{name} está ocupado com outra tarefa.");
            let _ = call.reply.try_send(WebhookResponse::err(409, msg.clone()));
            self.record_webhook_delivery(&call.handle, call.topic, 409, msg, started, false, cx);
            return;
        }
        let label = call
            .topic
            .as_deref()
            .map(|t| format!("Webhook · {t}"))
            .unwrap_or_else(|| "Webhook local".into());
        let event = Event {
            id: format!("hook-{now_ms}"),
            branch: call.topic.clone().unwrap_or_default(),
            author: "webhook".into(),
            title: label.clone(),
            draft: false,
            at: now_ms / 1000,
            line: label,
            data: call.payload,
        };
        let mut fired = 0usize;
        for id in matching {
            if self.fire(id, Some(event.clone()), false, None, cx) {
                fired += 1;
                break;
            }
        }
        let detail = if fired > 0 {
            format!("{name} iniciou a automação via webhook.")
        } else {
            format!("{name} não pôde iniciar a automação.")
        };
        let resp = WebhookResponse::ok(fired, detail.clone());
        let status = resp.status;
        let _ = call.reply.try_send(resp);
        self.record_webhook_delivery(&call.handle, call.topic, status, detail, started, false, cx);
    }
}

fn is_untrusted_webhook_error(entry: &super::super::webhook::WebhookDelivery) -> bool {
    !entry.test && matches!(entry.status, 401 | 404 | 503)
}

pub(super) fn push_webhook_delivery(
    log: &mut VecDeque<super::super::webhook::WebhookDelivery>,
    mut entry: super::super::webhook::WebhookDelivery,
) {
    entry.handle = if is_untrusted_webhook_error(&entry) {
        super::super::webhook::sanitize_label(&entry.handle, 48)
    } else {
        entry
            .handle
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_owned()
    };
    entry.topic = entry
        .topic
        .map(|t| super::super::webhook::sanitize_label(&t, 120))
        .filter(|t| !t.is_empty());
    entry.detail = super::super::webhook::sanitize_label(&entry.detail, 240);

    if is_untrusted_webhook_error(&entry) {
        while log.iter().filter(|d| is_untrusted_webhook_error(d)).count() >= 4 {
            if let Some(pos) = log.iter().rposition(is_untrusted_webhook_error) {
                log.remove(pos);
            } else {
                break;
            }
        }
    }
    while log.iter().filter(|d| d.handle == entry.handle).count() >= 12 {
        if let Some(pos) = log.iter().rposition(|d| d.handle == entry.handle) {
            log.remove(pos);
        } else {
            break;
        }
    }
    log.push_front(entry);
    while log.len() > 60 {
        if let Some(pos) = log.iter().rposition(is_untrusted_webhook_error) {
            log.remove(pos);
        } else {
            log.pop_back();
        }
    }
}

pub(super) fn webhook_matches(expected: &str, incoming: Option<&str>) -> bool {
    let expected = expected.trim();
    expected.is_empty()
        || incoming
            .map(str::trim)
            .is_some_and(|got| got.eq_ignore_ascii_case(expected))
}
