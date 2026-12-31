//! The V4 gallery. Only triggers supported by the scheduler become runnable routines.
use super::super::model::Look;
use super::super::routines::{
    Days, EventKind, EventSpec, Filter, FilterKey, Routine, Schedule, When,
};

pub(in crate::bots) const CATEGORIES: [&str; 7] = [
    "Todos",
    "Código",
    "Versões e CI",
    "Suporte e triagem",
    "Planejamento e docs",
    "Operações",
    "Pessoal",
];
pub(in crate::bots) const FACES: [&str; 12] = [
    "Plêiades · M45",
    "Albireo · β Cygni",
    "Rodamoinho · M51",
    "Andrômeda · M31",
    "Sombrero · M104",
    "Anel · M57",
    "Nebulosa de Órion · M42",
    "Ômega Centauri · NGC 5139",
    "Sírius · α Canis Majoris",
    "Arcturus · α Boötis",
    "Saturno · o planeta dos anéis",
    "NEOWISE · C/2020 F3",
];

pub(in crate::bots) fn look(i: usize) -> Look {
    Look {
        satin: i % 2 == 1,
        shape: (i % 5) as u8,
        color: (i % 7) as u8,
        eyes: if i == 0 { 0 } else { 4 },
        finish: if i < 5 { 1 } else { 0 },
        refraction: Some(if i < 5 {
            65
        } else {
            32 + ((i * 83) % 67) as u8
        }),
        trim: 0,
    }
}

enum Trigger {
    Pr,
    Ci,
    At(Days, u16),
    Unsupported,
}
pub(in crate::bots) struct Suggestion(pub &'static str, pub &'static str, Trigger);
impl Suggestion {
    pub(in crate::bots) fn supported(&self) -> bool {
        !matches!(self.2, Trigger::Unsupported)
    }
    pub(in crate::bots) fn routine(&self, bot: usize, id: u64, cost: u32) -> Option<Routine> {
        let when = match self.2 {
            Trigger::Pr => When::Event(EventSpec {
                kind: EventKind::PrOpened,
                filters: vec![Filter {
                    key: FilterKey::Except,
                    value: "rascunhos".into(),
                }],
            }),
            Trigger::Ci => When::Event(EventSpec {
                kind: EventKind::CiFailed,
                filters: vec![Filter {
                    key: FilterKey::Branch,
                    value: "main".into(),
                }],
            }),
            Trigger::At(days, time) => When::Agenda(Schedule {
                days,
                times: vec![time],
            }),
            Trigger::Unsupported => return None,
        };
        let mut r = Routine::blank(bot, id);
        r.title = self.0.into();
        r.summary = self.1.into();
        r.task = format!(
            "{}. Siga a identidade do bot e entregue um resumo antes de qualquer ação externa.",
            self.0
        );
        r.when = Some(when);
        r.limits.cost = Some(f64::from(cost));
        Some(r)
    }
}

pub(in crate::bots) struct Template {
    pub name: &'static str,
    pub category: usize,
    pub role: &'static str,
    pub skill: &'static str,
    pub suggestions: &'static [Suggestion],
    pub task: &'static str,
    pub example: &'static str,
    pub face: usize,
}
impl Template {
    pub(in crate::bots) fn count(&self) -> String {
        match self.suggestions.len() {
            1 => "1 automação".into(),
            n => format!("{n} automações"),
        }
    }
    pub(in crate::bots) fn soul(&self) -> String {
        format!(
            "{}\n\n## Habilidade · {}\n{}\nAntes de enviar alterações ou publicar algo, peça aprovação.",
            self.role, self.skill, self.task
        )
    }
}
pub(in crate::bots) const TEMPLATES: &[Template] = &[
    Template {
        name: "Revisão de PRs",
        category: 1,
        role: "Revisa novos PRs e envia um resumo antes de comentar.",
        skill: "pr-review-checklist",
        face: 0,
        suggestions: &[
            Suggestion(
                "Revisar novos PRs",
                "Ao abrir PR · exceto rascunhos",
                Trigger::Pr,
            ),
            Suggestion(
                "Resumo de PRs sem revisão",
                "Segundas às 9h",
                Trigger::At(Days::Weekly(0), 540),
            ),
        ],
        task: "Lê os PRs abertos e propõe um plano de revisão.",
        example: "Revise o #479 e diga se posso integrá-lo.",
    },
    Template {
        name: "Investigação de bugs",
        category: 1,
        role: "Reproduz bugs em uma worktree e encontra a causa.",
        skill: "bug-repro",
        face: 6,
        suggestions: &[Suggestion(
            "Nova issue com o rótulo bug",
            "Ao rotular · bug",
            Trigger::Unsupported,
        )],
        task: "Escolhe a issue de bug mais antiga e tenta reproduzir.",
        example: "Por que o terminal pisca ao redimensionar?",
    },
    Template {
        name: "Atualização de dependências",
        category: 1,
        role: "Agrupa atualizações, roda os testes e abre um PR semanal.",
        skill: "dep-bump",
        face: 9,
        suggestions: &[Suggestion(
            "Atualização semanal",
            "Sextas às 10h",
            Trigger::At(Days::Weekly(4), 600),
        )],
        task: "Lista as dependências desatualizadas e o risco de cada uma.",
        example: "O que quebra se eu atualizar o gpui?",
    },
    Template {
        name: "Revisões paradas",
        category: 1,
        role: "Encontra branches e PRs sem revisão há dias.",
        skill: "stale-review",
        face: 10,
        suggestions: &[Suggestion(
            "Varredura diária",
            "Dias úteis às 9h",
            Trigger::At(Days::Weekdays, 540),
        )],
        task: "Lista PRs parados e quem precisa agir.",
        example: "Quais PRs estão esperando por mim?",
    },
    Template {
        name: "Limpeza do projeto",
        category: 1,
        role: "Encontra worktrees paradas e branches já integradas. Pede antes de remover.",
        skill: "repo-tidy",
        face: 4,
        suggestions: &[Suggestion(
            "Faxina semanal",
            "Domingos às 20h",
            Trigger::At(Days::Weekly(6), 1200),
        )],
        task: "Conta worktrees e branches que podem sair.",
        example: "O que dá para apagar com segurança?",
    },
    Template {
        name: "Verificação de segurança",
        category: 1,
        role: "Roda cargo audit e npm audit toda semana e resume o resultado.",
        skill: "audit-summary",
        face: 0,
        suggestions: &[Suggestion(
            "Auditoria semanal",
            "Segundas às 8h",
            Trigger::At(Days::Weekly(0), 480),
        )],
        task: "Faz a primeira auditoria e explica cada aviso.",
        example: "Esse aviso de segurança me afeta?",
    },
    Template {
        name: "Falhas na CI",
        category: 2,
        role: "Investiga falhas na CI e sugere correções.",
        skill: "ci-failure-triage",
        face: 8,
        suggestions: &[
            Suggestion("Falha na CI da main", "Evento · CI falhou", Trigger::Ci),
            Suggestion(
                "Verificação matinal",
                "Dias úteis às 8h30",
                Trigger::At(Days::Weekdays, 510),
            ),
        ],
        task: "Lê as últimas 20 execuções e aponta testes instáveis.",
        example: "Por que a CI da main falhou hoje?",
    },
    Template {
        name: "Notas de versão",
        category: 2,
        role: "Escreve notas de versão no seu estilo a partir dos PRs integrados.",
        skill: "release-notes",
        face: 1,
        suggestions: &[Suggestion(
            "Rascunho antes da tag",
            "Ao criar tag v*",
            Trigger::Unsupported,
        )],
        task: "Lê as três últimas notas para aprender o tom.",
        example: "Escreva as notas da v0.42.",
    },
    Template {
        name: "Lançamento",
        category: 2,
        role: "Confere os passos do lançamento e acompanha o build.",
        skill: "release-check",
        face: 11,
        suggestions: &[Suggestion(
            "Checklist do lançamento",
            "Ao criar tag v*",
            Trigger::Unsupported,
        )],
        task: "Monta o checklist a partir do CLAUDE.md.",
        example: "Posso lançar hoje?",
    },
    Template {
        name: "Monitor de deploy",
        category: 2,
        role: "Acompanha deploys e avisa sobre anomalias.",
        skill: "deploy-watch",
        face: 0,
        suggestions: &[Suggestion(
            "Depois de cada deploy",
            "Evento · deploy",
            Trigger::Unsupported,
        )],
        task: "Descobre como o projeto faz deploy.",
        example: "O último deploy deu certo?",
    },
    Template {
        name: "Triagem de issues",
        category: 3,
        role: "Classifica novas issues, pede detalhes e encontra duplicadas.",
        skill: "issue-triage",
        face: 2,
        suggestions: &[Suggestion(
            "Nova issue",
            "Evento · issue aberta",
            Trigger::Unsupported,
        )],
        task: "Classifica as 10 issues mais recentes.",
        example: "Essa issue é duplicada?",
    },
    Template {
        name: "Relatos de bugs",
        category: 3,
        role: "Transforma relatos vagos em issues com passos claros.",
        skill: "bug-report",
        face: 7,
        suggestions: &[Suggestion(
            "Relato novo",
            "Evento · comentário",
            Trigger::Unsupported,
        )],
        task: "Reescreve uma issue vaga como exemplo.",
        example: "Organize o relato da #231.",
    },
    Template {
        name: "Temas de feedback",
        category: 3,
        role: "Agrupa opiniões por assunto toda semana.",
        skill: "feedback-themes",
        face: 3,
        suggestions: &[Suggestion(
            "Resumo semanal",
            "Sextas às 16h",
            Trigger::At(Days::Weekly(4), 960),
        )],
        task: "Agrupa as issues abertas por tema.",
        example: "O que as pessoas mais pedem?",
    },
    Template {
        name: "Especificações",
        category: 4,
        role: "Transforma ideias em especificações no seu formato.",
        skill: "spec-format",
        face: 4,
        suggestions: &[Suggestion(
            "Ideia marcada",
            "Ao rotular · ideia",
            Trigger::Unsupported,
        )],
        task: "Aprende o formato com uma especificação existente.",
        example: "Escreva a especificação dos Bots.",
    },
    Template {
        name: "Documentação",
        category: 4,
        role: "Percebe quando o código deixa a documentação desatualizada.",
        skill: "docs-drift",
        face: 5,
        suggestions: &[Suggestion(
            "Depois do merge",
            "Evento · PR integrado",
            Trigger::Unsupported,
        )],
        task: "Compara docs/ com o código e lista diferenças.",
        example: "O design-system.md está em dia?",
    },
    Template {
        name: "Limpeza do backlog",
        category: 4,
        role: "Pede autorização para fechar issues antigas.",
        skill: "backlog-prune",
        face: 10,
        suggestions: &[Suggestion(
            "Revisão mensal",
            "Dia 1 às 10h",
            Trigger::Unsupported,
        )],
        task: "Lista issues sem atividade há 6 meses.",
        example: "O que dá para fechar?",
    },
    Template {
        name: "Registro de incidentes",
        category: 5,
        role: "Monta a linha do tempo enquanto você resolve o incidente.",
        skill: "incident-log",
        face: 0,
        suggestions: &[Suggestion(
            "Incidente aberto",
            "Webhook local",
            Trigger::Unsupported,
        )],
        task: "Prepara o modelo de relatório.",
        example: "Monte a linha do tempo de hoje.",
    },
    Template {
        name: "Passagem de plantão",
        category: 5,
        role: "Resume o turno para a próxima pessoa.",
        skill: "handoff",
        face: 3,
        suggestions: &[Suggestion(
            "Fim do turno",
            "Dias úteis às 18h",
            Trigger::At(Days::Weekdays, 1080),
        )],
        task: "Resume as últimas 8 horas.",
        example: "O que aconteceu no meu turno?",
    },
    Template {
        name: "Resumo matinal",
        category: 6,
        role: "Resume de manhã os PRs pendentes, a CI e as mudanças da noite.",
        skill: "morning-brief",
        face: 0,
        suggestions: &[Suggestion(
            "Resumo da manhã",
            "Dias úteis às 8h",
            Trigger::At(Days::Weekdays, 480),
        )],
        task: "Faz o primeiro resumo agora.",
        example: "O que mudou desde ontem?",
    },
    Template {
        name: "Assistente pessoal",
        category: 6,
        role: "O Familiar como bot. Guarda informações e acompanha pendências.",
        skill: "familiar",
        face: 6,
        suggestions: &[Suggestion(
            "Revisão do dia",
            "Dias úteis às 18h",
            Trigger::At(Days::Weekdays, 1080),
        )],
        task: "Importa as memórias do Familiar.",
        example: "O que eu prometi esta semana?",
    },
    Template {
        name: "Pendências",
        category: 6,
        role: "Lembra compromissos que você assumiu em PRs e issues.",
        skill: "follow-ups",
        face: 8,
        suggestions: &[Suggestion(
            "Lembretes",
            "Dias úteis às 17h",
            Trigger::At(Days::Weekdays, 1020),
        )],
        task: "Procura promessas suas nos últimos 30 dias.",
        example: "O que estou devendo?",
    },
    Template {
        name: "Preparação de reuniões",
        category: 6,
        role: "Prepara notas antes das reuniões. Precisa da agenda, na fase 4.",
        skill: "meeting-prep",
        face: 11,
        suggestions: &[Suggestion(
            "Antes de cada reunião",
            "Agenda · 30 min antes",
            Trigger::Unsupported,
        )],
        task: "Mostra o que precisa para se conectar à agenda.",
        example: "Prepare minha reunião das 15h.",
    },
];
