//! Pure rehearsal evaluation for draft automations.
use chrono::{DateTime, Local, TimeZone, Utc};

use super::super::model::Autonomy;
use super::super::routines::{Dest, Event, EventKind, Routine, When, day_word, list, passes};
use super::super::runs::{Run, RunStatus, duration, usd};
use super::editor_state::Row;

/// What the rehearsal learned from the world, besides the draft itself.
pub(in crate::bots) struct Found {
    /// None for triggers that are not events.
    pub events: Option<Result<Vec<Event>, String>>,
    /// Exit code (None: killed by a signal) and first line, or why it did not run.
    pub check: Option<Result<(Option<i32>, String), String>>,
}

/// The rows of the rehearsal. Pure: everything it needs is passed in.
pub(in crate::bots) fn rehearsal_rows(
    draft: &Routine,
    bot: &str,
    autonomy: Autonomy,
    found: &Found,
    past: &[Run],
    now: DateTime<Local>,
) -> (Vec<Row>, bool) {
    let mut rows = Vec::new();
    let mut approved = true;
    let week_ago = now.timestamp() - 7 * 86400;
    let mut matched = 1usize;
    match draft.when() {
        When::Event(spec) => match found.events.as_ref() {
            Some(Err(e)) => {
                approved = false;
                matched = 0;
                rows.push(Row {
                    key: "Eventos".into(),
                    value: "não consegui ler".into(),
                    small: e.clone(),
                    held: false,
                    failed: true,
                });
            }
            Some(Ok(events)) => {
                let hits: Vec<&Event> = events
                    .iter()
                    .filter(|e| e.at >= week_ago && passes(&spec.filters, e))
                    .collect();
                matched = hits.len();
                let ids: Vec<String> = hits.iter().take(3).map(|e| e.id.clone()).collect();
                let (one, many) = match spec.kind {
                    EventKind::CiFailed => ("execução", "execuções"),
                    EventKind::PrOpened => ("PR", "PRs"),
                };
                rows.push(Row {
                    key: "Eventos".into(),
                    value: match matched {
                        0 => "nenhum nos últimos 7 dias".into(),
                        n => format!("{n} nos últimos 7 dias"),
                    },
                    small: match ids.len() {
                        0 => "o gatilho esperaria o próximo".into(),
                        1 => format!("{one} {}", ids[0]),
                        _ => format!("{many} {}", list(ids)),
                    },
                    held: false,
                    failed: false,
                });
            }
            None => {}
        },
        When::Agenda(s) => {
            let mut fires = Vec::new();
            let mut at = now;
            while let Some(next) = s.next_after(at) {
                if next.timestamp() > now.timestamp() + 7 * 86400 || fires.len() >= 60 {
                    break;
                }
                fires.push(next);
                at = next;
            }
            matched = fires.len();
            rows.push(Row {
                key: "Disparos".into(),
                value: format!("{} nos próximos 7 dias", fires.len()),
                small: fires.first().map_or("nenhum horário válido".into(), |t| {
                    format!("próximo: {}", day_word(*t, now))
                }),
                held: false,
                failed: fires.is_empty(),
            });
            approved &= !fires.is_empty();
        }
        When::Once(o) => {
            let small = match o.pr {
                Some(n) => format!("quando as verificações do #{n} passarem"),
                None => Utc
                    .timestamp_opt(o.at, 0)
                    .single()
                    .map(|t| day_word(t.with_timezone(&Local), now))
                    .unwrap_or_default(),
            };
            rows.push(Row {
                key: "Disparo".into(),
                value: "uma vez".into(),
                small,
                held: false,
                failed: false,
            });
        }
        When::Webhook(w) => rows.push(Row {
            key: "Webhook".into(),
            value: if w.topic.trim().is_empty() {
                "qualquer POST autenticado".into()
            } else {
                format!("evento {}", w.topic.trim())
            },
            small: format!(
                "endpoint local /hooks/{} com X-Wai-Secret",
                bot.to_lowercase()
            ),
            held: false,
            failed: false,
        }),
        When::Every(i) => rows.push(Row {
            key: "Disparos".into(),
            value: i.label().to_lowercase(),
            small: String::new(),
            held: false,
            failed: false,
        }),
    }
    rows.push(match &found.check {
        _ if draft.check.trim().is_empty() => Row {
            key: "Verificação prévia".into(),
            value: "sem verificação".into(),
            small: "toda execução prossegue".into(),
            held: false,
            failed: false,
        },
        Some(Ok((Some(0), _))) => Row {
            key: "Verificação prévia".into(),
            value: "passaria agora".into(),
            small: "a verificação saiu com código 0".into(),
            held: false,
            failed: false,
        },
        Some(Ok((code, line))) => Row {
            key: "Verificação prévia".into(),
            value: "seria pulada agora".into(),
            small: if line.is_empty() {
                format!(
                    "saiu com código {}",
                    code.map_or("?".into(), |c| c.to_string())
                )
            } else {
                line.clone()
            },
            held: false,
            failed: false,
        },
        Some(Err(e)) => {
            approved = false;
            Row {
                key: "Verificação prévia".into(),
                value: "não rodou".into(),
                small: e.clone(),
                held: false,
                failed: true,
            }
        }
        None => Row {
            key: "Verificação prévia".into(),
            value: "não verificada".into(),
            small: String::new(),
            held: false,
            failed: false,
        },
    });
    let noun = |n: usize| match (draft.dest, n) {
        (Dest::Item, 1) => "1 item".to_owned(),
        (Dest::Item, n) => format!("{n} itens"),
        (Dest::Inbox, 1) => "1 aviso na caixa de entrada".to_owned(),
        (Dest::Inbox, n) => format!("{n} avisos na caixa de entrada"),
        (Dest::PrComment, 1) => "1 comentário no PR".to_owned(),
        (Dest::PrComment, n) => format!("{n} comentários no PR"),
        (Dest::Chat, 1) => "1 resposta na conversa".to_owned(),
        (Dest::Chat, n) => format!("{n} respostas na conversa"),
    };
    rows.push(Row {
        key: "Criaria".into(),
        value: if matched == 0 {
            "nada nesta semana".into()
        } else {
            noun(matched.min(draft.limits.per_day.map_or(usize::MAX, |n| n as usize * 7)))
        },
        small: if draft.fresh {
            "em uma conversa nova".into()
        } else {
            format!("na conversa principal de {bot}")
        },
        held: false,
        failed: false,
    });
    rows.push(Row {
        key: "Ações retidas".into(),
        value: match autonomy {
            Autonomy::AskAll => "toda edição e todo comando".into(),
            Autonomy::AskBeforeLeaving => "git push · gh pr create · comentários".into(),
            Autonomy::Worktrees => "merge · comentários".into(),
        },
        small: "esperariam sua aprovação".into(),
        held: true,
        failed: false,
    });
    let spent: Vec<&Run> = past
        .iter()
        .filter(|r| r.routine == draft.id && r.cost.is_some() && r.status != RunStatus::Skipped)
        .collect();
    let limit = draft.limits.cost_label().replace(" por execução", "");
    rows.push(if spent.is_empty() {
        Row {
            key: "Custo e duração".into(),
            value: "sem execuções para estimar".into(),
            small: format!("limites: {} · {}", limit, draft.limits.minutes_label()),
            held: false,
            failed: false,
        }
    } else {
        let n = spent.len() as f64;
        let cost = spent.iter().filter_map(|r| r.cost).sum::<f64>() / n;
        let secs = (spent.iter().map(|r| r.seconds).sum::<u64>() as f64 / n).round() as u64;
        let over = draft.limits.over_cost(cost);
        approved &= !over;
        Row {
            key: "Custo e duração".into(),
            value: format!("{} · {}", usd(cost), duration(secs)),
            small: if over {
                format!("acima do limite de {limit}")
            } else {
                format!("dentro do limite de {limit}")
            },
            held: false,
            failed: over,
        }
    });
    (rows, approved)
}
