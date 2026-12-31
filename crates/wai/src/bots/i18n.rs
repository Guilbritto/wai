//! Centralized PT-BR and EN copy catalog for the native Bots workspace.
use wai_settings::UiLanguage;

use super::Page;
use super::botpage::BotTab;
use super::model::Autonomy;

pub(super) type Pair = (&'static str, &'static str);

#[inline]
pub(super) fn t(lang: UiLanguage, pair: Pair) -> &'static str {
    lang.pick(pair.0, pair.1)
}

pub(super) fn money(lang: UiLanguage, v: f64) -> String {
    let (neg, abs) = if !v.is_finite() || v.abs() < 0.005 {
        (false, 0.0)
    } else {
        (v < 0.0, v.abs())
    };
    let s = format!("{abs:.2}");
    let sign = if neg { "-" } else { "" };
    match lang {
        UiLanguage::Portuguese => format!("{sign}US$ {}", s.replace('.', ",")),
        UiLanguage::English => format!("{sign}${s}"),
    }
}

pub(super) fn direct_placeholder(lang: UiLanguage, bot_name: Option<&str>) -> String {
    let name = bot_name.unwrap_or(t(lang, ("o bot", "the bot")));
    match lang {
        UiLanguage::Portuguese => format!("Mensagem para {name}…"),
        UiLanguage::English => format!("Message {name}…"),
    }
}

pub(super) fn greeting(lang: UiLanguage, hour: u32) -> &'static str {
    match (lang, hour) {
        (UiLanguage::Portuguese, 5..=11) => "Bom dia.",
        (UiLanguage::Portuguese, 12..=17) => "Boa tarde.",
        (UiLanguage::Portuguese, _) => "Boa noite.",
        (UiLanguage::English, 5..=11) => "Good morning.",
        (UiLanguage::English, 12..=17) => "Good afternoon.",
        (UiLanguage::English, _) => "Good evening.",
    }
}

pub(super) fn bot_tab(lang: UiLanguage, tab: BotTab) -> &'static str {
    match tab {
        BotTab::Today => t(lang, TAB_TODAY),
        BotTab::Chat => t(lang, TAB_CHAT),
        BotTab::Automations => t(lang, TAB_AUTOMATIONS),
        BotTab::Activity => t(lang, TAB_ACTIVITY),
        BotTab::Memory => t(lang, TAB_MEMORY),
        BotTab::Tools => t(lang, TAB_TOOLS),
        BotTab::Settings => t(lang, TAB_SETTINGS),
    }
}

pub(super) fn page_label(lang: UiLanguage, page: Page) -> &'static str {
    match page {
        Page::Overview => t(lang, NAV_OVERVIEW),
        Page::Inbox => t(lang, NAV_INBOX),
        Page::Evals => "Evals",
        Page::Activity => t(lang, TAB_ACTIVITY),
        Page::Routines => t(lang, ("Rotinas", "Routines")),
        Page::Templates => t(lang, NAV_TEMPLATES),
        Page::Scale => t(lang, NAV_SCALE),
        Page::Welcome => "Bots",
        Page::Hire => t(lang, NEW_BOT),
        Page::Interview => t(lang, ("Primeira conversa", "First chat")),
        Page::Today => t(lang, TAB_TODAY),
        Page::Item => t(lang, ("Item de trabalho", "Work item")),
        Page::Automations => t(lang, TAB_AUTOMATIONS),
        Page::AutomationEdit => t(lang, ("Editar automação", "Edit automation")),
        Page::Runs => t(lang, ("Execuções", "Runs")),
        Page::Memory => t(lang, TAB_MEMORY),
        Page::Tools => t(lang, TAB_TOOLS),
        Page::Settings => t(lang, TAB_SETTINGS),
        Page::Transfer => t(lang, ("Exportar e importar", "Export & import")),
        Page::States => t(lang, ("Estados", "States")),
        Page::Chat | Page::Edit => t(lang, ("Conversa", "Chat")),
    }
}

pub(super) fn autonomy_label(lang: UiLanguage, level: Autonomy) -> &'static str {
    match level {
        Autonomy::AskAll => t(lang, ("Pede aprovação", "Ask before changes")),
        Autonomy::AskBeforeLeaving => t(lang, ("Pede antes de sair", "Ask before leaving")),
        Autonomy::Worktrees => t(lang, ("Autônomo em worktree", "Worktree autonomous")),
    }
}

pub(super) fn slash_prompt(lang: UiLanguage, slug: &str) -> (&'static str, &'static str) {
    match slug {
        "revisar" => (
            t(
                lang,
                (
                    "Revise as alterações atuais com foco em regressões e cite arquivos e linhas.",
                    "Review the current changes focusing on regressions and cite files and lines.",
                ),
            ),
            t(
                lang,
                ("/revisar · revisão de código", "/revisar · code review"),
            ),
        ),
        "resumir" => (
            t(
                lang,
                (
                    "Resuma o estado atual, riscos abertos e próximos passos objetivos.",
                    "Summarize the current state, open risks, and concrete next steps.",
                ),
            ),
            t(
                lang,
                (
                    "/resumir · resumo executivo",
                    "/resumir · executive summary",
                ),
            ),
        ),
        _ => (
            t(
                lang,
                (
                    "Rode os testes relevantes e relate o resultado real.",
                    "Run the relevant tests and report the actual result.",
                ),
            ),
            t(lang, ("/testes · verificar testes", "/testes · run tests")),
        ),
    }
}

// Navigation & shared chrome
pub(super) const SEARCH_BOTS: Pair = ("Buscar bots", "Search bots");
pub(super) const CLEAR_SEARCH: Pair = ("Limpar busca", "Clear search");
pub(super) const NO_RESULTS: Pair = ("Nenhum resultado", "No results");
pub(super) const NAV_OVERVIEW: Pair = ("Visão geral", "Overview");
pub(super) const NAV_INBOX: Pair = ("Caixa de entrada", "Inbox");
pub(super) const NAV_ALL_BOTS: Pair = ("Todos os bots", "All bots");
pub(super) const NAV_TEMPLATES: Pair = ("Modelos", "Templates");
pub(super) const NAV_SCALE: Pair = ("Escala", "Scale");
pub(super) const NAV_GROUPS: Pair = ("Grupos", "Groups");
pub(super) const HIDE_LIBRARY: Pair = ("Ocultar biblioteca", "Hide library");
pub(super) const SHOW_PENDING: Pair = ("Mostrar pendências", "Show pending");
pub(super) const PENDING: Pair = ("Pendências", "Pending");
pub(super) const NO_BOT_YET: Pair = ("Nenhum bot ainda", "No bots yet");
pub(super) const IMPORT: Pair = ("Importar", "Import");
pub(super) const IMPORT_ELLIPSIS: Pair = ("Importar…", "Import…");
pub(super) const IMPORT_WAIBOT: Pair = ("Importar .waibot", "Import .waibot");
pub(super) const NEW_BOT: Pair = ("Novo bot", "New bot");
pub(super) const NEW_GROUP: Pair = ("Novo grupo", "New group");
pub(super) const COLLECTION: Pair = ("Coleção", "Collection");
pub(super) const ROOM: Pair = ("Sala", "Room");
pub(super) const SETTING_UP: Pair = ("Em configuração", "Setting up");

// Bot page tabs & header
pub(super) const TAB_TODAY: Pair = ("Hoje", "Today");
pub(super) const TAB_CHAT: Pair = ("Conversas", "Chat");
pub(super) const TAB_AUTOMATIONS: Pair = ("Automações", "Automations");
pub(super) const TAB_ACTIVITY: Pair = ("Atividade", "Activity");
pub(super) const TAB_MEMORY: Pair = ("Memória", "Memory");
pub(super) const TAB_TOOLS: Pair = ("Ferramentas", "Tools");
pub(super) const TAB_SETTINGS: Pair = ("Ajustes", "Settings");
pub(super) const MAT_SATIN: Pair = ("Cetim", "Satin");
pub(super) const MAT_GLASS: Pair = ("Vidro", "Glass");
pub(super) const PAUSE: Pair = ("Pausar", "Pause");
pub(super) const RESUME: Pair = ("Retomar", "Resume");
pub(super) const MORE: Pair = ("Mais", "More");
pub(super) const DEFAULT_AGENT: Pair = ("Agente padrão", "Default agent");
pub(super) const WEEKLY_BUDGET: Pair = ("Orçamento da semana", "Weekly budget");

// Welcome onboarding
pub(super) const SKY_EMPTY: Pair = (
    "Cruzeiro do Sul, ainda vazio",
    "Southern Cross, still empty",
);
pub(super) const WELCOME_TITLE: Pair = ("Monte sua tripulação.", "Assemble your crew.");
pub(super) const WELCOME_SUBTITLE: Pair = (
    "Bots são colegas de IA que moram no seu Mac. Cada um tem pasta, memória e agenda próprias, trabalha enquanto o wai está aberto e chama você quando precisa.",
    "Bots are AI teammates living on your Mac. Each has its own folder, memory, and schedule, works while wai is open, and asks when it needs you.",
);
pub(super) const WELCOME_FOOTNOTE: Pair = (
    "Os bots trabalham com o wai aberto. Ao reabrir o app, eles retomam as execuções pendentes.",
    "Bots work while wai is open. When you reopen the app, they resume pending runs.",
);
pub(super) const USE_TEMPLATE: Pair = ("Usar um modelo", "Use a template");
pub(super) const VIEW_TEMPLATES: Pair = ("Ver modelos", "Browse templates");
pub(super) const START_SCRATCH: Pair = ("Começar do zero", "Start from scratch");
pub(super) const START_SCRATCH_DESC: Pair = (
    "Nome, função e agente. Na primeira conversa, o bot faz perguntas e escreve o próprio SOUL.md.",
    "Name, role, and agent. In the first chat, the bot asks questions and writes its own SOUL.md.",
);
pub(super) const CREATE_BOT: Pair = ("Criar bot", "Create bot");
pub(super) const IMPORT_DESC: Pair = (
    "Um arquivo .waibot, um subagente do Claude Code ou a pasta de um bot de outro app. Chega pausado.",
    "A .waibot file, a Claude Code subagent, or another app's bot folder. Arrives paused.",
);
pub(super) const PRINCIPLE_MEM_TITLE: Pair = ("Memória própria", "Own memory");
pub(super) const PRINCIPLE_MEM_DESC: Pair = (
    "SOUL.md e MEMORY.md na pasta do bot, editáveis como qualquer arquivo.",
    "SOUL.md and MEMORY.md in the bot's folder, editable like any file.",
);
pub(super) const PRINCIPLE_AUTO_TITLE: Pair = ("Iniciativa própria", "Own initiative");
pub(super) const PRINCIPLE_AUTO_DESC: Pair = (
    "Agendas, lembretes e eventos do GitHub pela sua conta do gh.",
    "Schedules, reminders, and GitHub events via your gh account.",
);
pub(super) const PRINCIPLE_WT_TITLE: Pair = ("Trabalho em worktrees", "Work in worktrees");
pub(super) const PRINCIPLE_WT_DESC: Pair = (
    "Código sempre numa branch nova. Nunca direto na main.",
    "Code always lives on a new branch. Never directly on main.",
);
pub(super) const PRINCIPLE_DECIDE_TITLE: Pair = ("Você decide", "You decide");
pub(super) const PRINCIPLE_DECIDE_DESC: Pair = (
    "Perguntas e aprovações chegam em laranja, num lugar só.",
    "Questions and approvals arrive in amber, all in one place.",
);

// Overview
pub(super) const NEEDS_YOU: Pair = ("Precisa de você", "Needs you");
pub(super) const WORKING: Pair = ("Trabalhando", "Working");
pub(super) const OPEN_CHAT: Pair = ("Abrir conversa", "Open chat");
pub(super) const NO_PENDING_DECISIONS: Pair =
    ("Nenhuma decisão pendente.", "No pending decisions.");
pub(super) const PICK_BOT_OR_ROOM: Pair = (
    "Escolha um bot ou uma sala para iniciar uma tarefa.",
    "Pick a bot or a room to start a task.",
);
pub(super) const NO_BOT_REQUESTS: Pair = ("Nenhum pedido de bots.", "No bot requests.");
pub(super) const NO_SESSION_REQUESTS: Pair = ("Nenhum pedido de sessões.", "No session requests.");
pub(super) const NO_WAITING_REQUESTS: Pair = ("Nenhum pedido esperando.", "No waiting requests.");
pub(super) const VIEW: Pair = ("Ver", "View");
pub(super) const COST_TODAY: Pair = ("Custo de hoje", "Today's cost");
pub(super) const UP_NEXT: Pair = ("A seguir", "Up next");
pub(super) const NO_SCHEDULED: Pair = ("Nenhuma automação agendada.", "No scheduled automations.");
pub(super) const NOTHING_DONE_TODAY: Pair =
    ("Nada terminou ainda hoje.", "Nothing finished yet today.");
pub(super) const CONV_TASKS: Pair = ("Tarefas das conversas", "Conversation tasks");

// Inbox
pub(super) const FILTER_ALL: Pair = ("Tudo", "All");
pub(super) const FILTER_APPROVALS: Pair = ("Aprovações", "Approvals");
pub(super) const FILTER_QUESTIONS: Pair = ("Perguntas", "Questions");
pub(super) const FILTER_ACCESS: Pair = ("Acesso", "Access");
pub(super) const FILTER_FROM: Pair = ("De quem", "From");
pub(super) const FILTER_SESSIONS: Pair = ("Sessões", "Sessions");
pub(super) const FILTER_EARLIER: Pair = ("Antes", "Earlier");
pub(super) const RESOLVED_TODAY: Pair = ("Resolvidos hoje", "Resolved today");
pub(super) const NOTHING_RESOLVED_TODAY: Pair =
    ("Nada foi resolvido hoje.", "Nothing resolved today.");
pub(super) const HIDE_FILTERS: Pair = ("Ocultar filtros", "Hide filters");
pub(super) const MODE_LIST: Pair = ("Lista", "List");
pub(super) const MODE_FOCUS: Pair = ("Foco", "Focus");
pub(super) const PAUSED_CHAINS: Pair = ("Cadeias pausadas", "Paused chains");
pub(super) const SECTION_NOW: Pair = ("Agora", "Now");
pub(super) const SECTION_EARLIER: Pair = ("Mais cedo", "Earlier");
pub(super) const OPEN: Pair = ("Abrir", "Open");
pub(super) const ALL_CAUGHT_UP: Pair = ("Tudo em dia.", "All caught up.");
pub(super) const NOTHING_HERE: Pair = ("Nada por aqui.", "Nothing here.");

// Conversation & composer
pub(super) const PLACEHOLDER_PARALLEL: Pair = (
    "Mensagem paralela · cada @bot em worktree isolada",
    "Parallel message · each @bot runs in an isolated worktree",
);
pub(super) const PLACEHOLDER_GROUP: Pair = (
    "Mensagem para a equipe · @ para delegar",
    "Message the crew · @ to delegate",
);
pub(super) const HINT_PARALLEL: Pair = (
    "Execução paralela em worktrees isoladas com síntese ao final",
    "Parallel execution in isolated worktrees with a final summary",
);
pub(super) const HINT_SEQUENCE: Pair = (
    "Repasse na ordem das menções",
    "Sequential handoff in mention order",
);
pub(super) const HINT_ENTER: Pair = (
    "Enter envia · Shift + Enter quebra a linha",
    "Enter sends · Shift + Enter inserts a newline",
);
pub(super) const MODE_PARALLEL: Pair = ("Paralelo", "Parallel");
pub(super) const MODE_SEQUENCE: Pair = ("Sequência", "Sequence");
pub(super) const HISTORY: Pair = ("Histórico", "History");
pub(super) const OPEN_ACP_SESSION: Pair = ("Abrir sessão ACP", "Open ACP session");
pub(super) const BUDGET_PAUSED: Pair = ("Orçamento pausado", "Budget paused");
pub(super) const QUEUED: Pair = ("Na fila", "Queued");
pub(super) const WITH_APPROVAL: Pair = ("Com aprovação", "With approval");
pub(super) const PERMISSIONS: Pair = ("Permissões", "Permissions");
pub(super) const SEND_MESSAGE: Pair = ("Enviar mensagem", "Send message");
pub(super) const MENTION_BOT: Pair = ("Mencionar bot", "Mention bot");
pub(super) const SLASH_TOOLTIP: Pair = ("Comandos e habilidades (/)", "Commands & skills (/)");
pub(super) const DISMISS_CHAIN: Pair = ("Encerrar cadeia", "Dismiss chain");

// Delivery card (item.rs)
pub(super) const OPEN_SESSION: Pair = ("Abrir sessão", "Open session");
pub(super) const REQUEST_ADJUST: Pair = ("Pedir ajuste", "Request change");
pub(super) const KEEP_BRANCH: Pair = ("Manter branch", "Keep branch");
pub(super) const CONFIRM_REMOVE: Pair = ("Confirmar remoção", "Confirm removal");
pub(super) const REMOVE_WORKTREE: Pair = ("Remover worktree", "Remove worktree");

// Memory history
pub(super) const REV_HISTORY_TITLE: Pair = ("Histórico de revisões", "Revision history");
pub(super) const REV_HISTORY_SUB: Pair = (
    "compare ou restaure em 1 clique",
    "compare or restore in 1 click",
);
pub(super) const RESTORE: Pair = ("Restaurar", "Restore");
pub(super) const DIFF_NO_CHANGE: Pair = (
    "Nenhuma diferença em SOUL.md, MEMORY.md ou regras.",
    "No differences in SOUL.md, MEMORY.md, or rules.",
);
pub(super) const DIFF_REORDERED_ONLY: Pair = (
    "Diferença apenas na ordem ou em linhas vazias.",
    "Differences are only in line order or blank lines.",
);

pub(super) fn mood_label(lang: UiLanguage, mood: super::avatar::Mood) -> &'static str {
    use super::avatar::Mood;
    match mood {
        Mood::Idle => t(lang, ("Livre", "Idle")),
        Mood::Listen => t(lang, ("Conversando", "Chatting")),
        Mood::Work => t(lang, ("Trabalhando", "Working")),
        Mood::Read => t(lang, ("Lendo", "Reading")),
        Mood::Ask => t(lang, ("Precisa de você", "Needs you")),
        Mood::Wait => t(lang, ("Esperando", "Waiting")),
        Mood::Setup => t(lang, ("Em configuração", "Setting up")),
        Mood::Done => t(lang, ("Concluiu", "Done")),
        Mood::Error => t(lang, ("Falhou", "Failed")),
        Mood::Broke => t(lang, ("Sem agente", "No agent")),
        Mood::Pause => t(lang, ("Pausado", "Paused")),
    }
}

// Constellation
pub(super) const CONST_TITLE: Pair = ("Cruzeiro do Sul", "Southern Cross");
pub(super) const CONST_SUB: Pair = (
    "a tripulação nas posições reais das estrelas",
    "crew at real star positions",
);
pub(super) const CONST_HINT: Pair = (
    "Passe o mouse e clique nas estrelas",
    "Hover and click the stars",
);
pub(super) const CONST_SACK: Pair = ("Saco de Carvão", "Coalsack");
pub(super) const CONST_LEGEND_WORK: Pair = ("trabalhando", "working");
pub(super) const CONST_LEGEND_NEED: Pair = ("precisa de você", "needs you");
pub(super) const CONST_LEGEND_WAIT: Pair = ("esperando", "waiting");
pub(super) const CONST_LEGEND_PAUSE: Pair = ("pausado", "paused");
pub(super) const CONST_LEGEND_HANDOFF: Pair = ("repasse em andamento", "handoff in progress");

// Inbox extra
pub(super) const INBOX_SUBTITLE: Pair = (
    "Pedidos de bots e de sessões. Nada sai do Mac sem passar por aqui.",
    "Requests from bots and sessions. Nothing leaves your Mac without passing here.",
);
pub(super) const INBOX_ZERO_SUB: Pair = (
    "Nenhum pedido esperando. Os bots chamam você aqui quando precisarem.",
    "No pending requests. Bots reach out here whenever they need you.",
);
pub(super) const INBOX_SHORTCUTS: Pair = (
    "Atalhos: J/K navegar · A aprovar · D recusar · Enter/V abrir contexto · 1–3 opções",
    "Shortcuts: J/K navigate · A approve · D deny · Enter/V open context · 1–3 options",
);

// Tools & webhook
pub(super) const PORT_OFFLINE: Pair = ("porta offline", "port offline");
pub(super) const SEND_TEST: Pair = ("Enviar teste", "Send test");
pub(super) const TEST_CHIP: Pair = ("teste", "test");
pub(super) const LATEST_DELIVERIES: Pair = ("Últimas entregas", "Recent deliveries");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i18n_returns_distinct_pt_and_en_copy() {
        assert_eq!(greeting(UiLanguage::Portuguese, 9), "Bom dia.");
        assert_eq!(greeting(UiLanguage::English, 9), "Good morning.");
        assert_eq!(greeting(UiLanguage::English, 15), "Good afternoon.");
        assert_eq!(greeting(UiLanguage::English, 22), "Good evening.");
        assert_eq!(money(UiLanguage::Portuguese, 3.5), "US$ 3,50");
        assert_eq!(money(UiLanguage::English, 3.5), "$3.50");
        assert_eq!(money(UiLanguage::Portuguese, -0.0), "US$ 0,00");
        assert_eq!(money(UiLanguage::English, -0.0), "$0.00");
        assert_eq!(money(UiLanguage::Portuguese, -1.25), "-US$ 1,25");
        assert_eq!(money(UiLanguage::English, -1.25), "-$1.25");
        assert_eq!(money(UiLanguage::English, f64::NAN), "$0.00");
        assert_eq!(money(UiLanguage::English, f64::INFINITY), "$0.00");
        assert_eq!(bot_tab(UiLanguage::Portuguese, BotTab::Memory), "Memória");
        assert_eq!(bot_tab(UiLanguage::English, BotTab::Memory), "Memory");
        assert_eq!(page_label(UiLanguage::English, Page::Inbox), "Inbox");
        assert_eq!(
            page_label(UiLanguage::Portuguese, Page::Inbox),
            "Caixa de entrada"
        );
        assert_ne!(
            t(UiLanguage::Portuguese, WELCOME_TITLE),
            t(UiLanguage::English, WELCOME_TITLE)
        );
        assert_eq!(
            slash_prompt(UiLanguage::English, "revisar").1,
            "/revisar · code review"
        );
    }
}
