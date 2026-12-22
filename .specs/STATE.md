# State

## Decisions

### AD-001
- **Decision**: The phone client is a Flutter app in its own repository (`wai-mobile`) and reaches wai only through wai-remoto's HTTP + SSE API, authenticated by a per-device token.
- **Reason**: User chose a native cross-platform app in a separate repository, and SSE over WebSocket to keep wai-remoto on Go's standard library.
- **Trade-off**: The API between wai-remoto and the app is a contract across two repositories: a change needs both sides released together.
- **Scope**: wai-remoto, wai-mobile, extension API 1.10
- **Date**: 2026-11-20
- **Status**: active

### AD-002: Extension art travels as palette + character patterns

- **Status**: active
- **Date**: 2026-11-26
- **Feature**: escritorio
- **Decision**: Colour art in the extension API (the `scene` node, API 1.14) is a palette of one-character keys to hex colours plus patterns of those characters, sent in the panel tree. wai rasterises and caches it; it does not load image files from extensions.
- **Rationale**: User picked "Paleta + padrões no JSON" over a PNG tileset and an incremental scene protocol. It extends the `pixels` node's model and keeps every render a whole tree.

### AD-003: Go extensions may take a small external module when the standard library lacks the protocol

- **Status**: active
- **Date**: 2026-11-26
- **Feature**: escritorio
- **Decision**: `wai-escritorio` depends on `github.com/coder/websocket`; `go.sum` is committed. Other Go extensions stay standard-library only unless the same reason applies.
- **Rationale**: The approved spec fixes WebSocket transport and Go's standard library has none.

### AD-004: The account server uses Postgres through pgx

- **Status**: active
- **Date**: 2026-12-12
- **Feature**: wai-login
- **Decision**: `services/wai-account` stores accounts and sessions in Postgres on Coolify, through `github.com/jackc/pgx/v5`; `go.sum` is committed. The rest of the server stays on Go's standard library.
- **Rationale**: User picked "Postgres no Coolify" over SQLite; Go's standard library has no Postgres driver (same reason as AD-003).

### AD-005: wai's own services live in `services/` and ship without a wai release

- **Status**: active
- **Date**: 2026-12-12
- **Feature**: wai-login
- **Decision**: Server code wai depends on (first: `services/wai-account`) lives in `services/<name>/` with its own Dockerfile, deploys through Coolify, and is committed as `chore:` so it never bumps wai's version.
- **Rationale**: It is neither an extension nor part of wai's binary; the release rule for extensions already keeps their commits out of wai's version.

### AD-006: The session lifecycle (R-01) leaves every PR-driven part of its mockup to R-03

- **Status**: active (AD-006)
- **Date**: 2026-12-18
- **Feature**: session-lifecycle
- **Decision**: R-01 ships no "Until Checks Finish" snooze, no PR badge on a session row, and none of the subtitles "Waiting on review", "Merged in #N" or "Until checks finish on #N". They arrive with R-03, which watches the PR.
- **Rationale**: Asked "R-01 submenu de Snooze: o mockup tem For 1 Hour, Until This Evening, Until Tomorrow, Until Monday, Until Checks Finish (desabilitado) e Custom…. Hoje o wai não tem seletor de data e hora. O que entra agora?", the user picked "4 horários + Custom…" over "Igual ao mockup". Asked "R-01 e PR: o mockup mostra coisas de pull request nas linhas (badge #41/#40, "Waiting on review", "Merged in #40"). O wai não acompanha PR hoje; isso é o R-03. O que fazer no R-01?", the user picked "Fica para o R-03 (Recomendado)". The host has no PR data before R-03.

### AD-007: Session rows keep today's Working subtitle and bold only the sessions that need the user

- **Status**: active (AD-007)
- **Date**: 2026-12-18
- **Feature**: session-lifecycle
- **Decision**: A Working row's subtitle stays the agent's current activity, not the project and worktree the R-01 mockup draws. A row's title is semibold only while the session needs the user; wai has no unread state.
- **Rationale**: Asked "R-01 linha Working: no mockup o subtítulo é "wai, worktree theme-import" (projeto e worktree). Hoje mostra o que o agente está fazendo ("Running cargo test", "Thinking…"). Qual fica?", the user picked "O que o agente faz (Recomendado)". Asked "R-01 negrito: no mockup, título em negrito marca sessão não lida (terminou e você ainda não abriu). Hoje o wai só põe em negrito quem precisa de você e não existe "não lida". Entra no R-01?", the user picked "Não, só Needs You (Recomendado)".

### AD-008: A session row's menu keeps today's items under the ones the R-01 mockup draws

- **Status**: active (AD-008)
- **Date**: 2026-12-18
- **Feature**: session-lifecycle
- **Decision**: The row menu lists Snooze, Mark as Done, Archive, Open to the Side and Rename… in the mockup's order, then today's Fork, Continue in terminal and group items.
- **Rationale**: Asked "R-01 menu da linha: o mockup desenha só Snooze, Mark as Done, Archive, Open to the Side e Rename…. O menu de hoje também tem Fork, Continue in terminal, Move to group, New group with this session e Remove from group, que o mockup não mostra. O que fazer com eles?", the user picked "Ficam abaixo (Recomendado)".

### AD-009: The R-01 screens keep wai's question card, status line, composer and header; the inspector and row menu follow the mockup

- **Status**: active (AD-009)
- **Date**: 2026-12-18
- **Feature**: session-lifecycle
- **Decision**: wai's question card, the status line under the transcript ("Esc to stop"), the composer and the header icons (with the native browser's globe) stay as they are. The inspector shows only the open session's agents (and Why It Needs You), or only the Snoozed section for a snoozed session; the row menu's highlight is `boreal`; the row under an open menu carries a `boreal` outline.
- **Rationale**: Shown a page comparing the capture with the running app, items 7 to 13 with a suggestion each, the user answered "7: o correto é do mockup; 8: sugestão; 9: sugestão; 10: sugestão; 11: foco azul; 12: azul; 13: Sugestão".

### AD-010: The Undo toast may cover the end of wai's wider composer

- **Status**: active (AD-010)
- **Date**: 2026-12-18
- **Feature**: session-lifecycle
- **Decision**: the Undo toast keeps the capture's bottom-right place and 340 px width; with wai's composer (AD-009) wider than the capture's, the toast covers the send button for its 5 s, and Enter still sends. Every item of the session row menu carries a leading icon.
- **Rationale**: Shown the round 2 comparison with a recommendation for each point, the user answered "segue o recomendado".

### AD-011: The toolbar capsule holds a Review button

- **Status**: active (AD-011)
- **Date**: 2026-12-18
- **Feature**: review-pane
- **Decision**: the toolbar's right capsule holds terminal, search, Review and the inspector toggle; the Review button (git-compare icon, ⌘⌥R) is pressed while Review is open. `docs/design-system.md` Layout lists it.
- **Rationale**: Asked "The mockup adds a Review button (⌘⌥R) to the toolbar's right capsule, between Search and Inspector. Today docs/design-system.md says that capsule only holds terminal, search and inspector. Should I add the button and update the doc?", the user chose "Adicionar, como no mockup (Recomendado)".

### AD-012: Commit happens in an Orca-style Source Control section, not the R-03 mockup's Commit sheet

- **Status**: active (AD-012)
- **Date**: 2026-12-20
- **Feature**: commit-pr
- **Decision**: the inspector carries a Source Control section modelled on Orca's: Staged and Changes lists with stage and unstage per file, a message box with a ✨ button that drafts the message, and one primary button that follows the state (Stage, Commit, Push, Create PR) with a menu for the other actions. The R-03 mockup's "Commit…" button and its Commit sheet are not built; the Pull Request and Watching sections follow r03-pr.
- **Rationale**: Asked "R-03 (commit/push/PR): onde e como o commit acontece? O mockup r03 que você aprovou no roadmap desenha um botão "Commit…" no Inspector que abre uma janela (…). O Orca usa um painel Source Control fixo na lateral direita (…)", the user picked "Painel como o Orca (Recomendado)".

### AD-013: The toolbar loses its activity viewer

- **Status**: active (AD-013)
- **Date**: 2026-12-20
- **Feature**: commit-pr
- **Decision**: the toolbar no longer draws the activity viewer (project, branch, a rule and the session's status words, `crates/wai/src/topbar.rs:216`). The title stays on the left and the toolbar buttons on the right. Project and branch remain in the composer's pills and the status in the session's sidebar row. This supersedes the redesign C `.activity` element and R-04's "Reviewing N changed files" in that viewer; the roadmap mockups drop it too.
- **Rationale**: Shown the R-03 Source Control mockup, the user said: "Eu solicitei a remoção [screenshot of the pill: wai > fix/updater-502 | Finished, 3 files changed 41m] isso só ocupa espaço e não ajuda em nada."

### AD-014: The inspector keeps Agents on top and puts Source Control in place of Proposed changes

- **Status**: active (AD-014)
- **Date**: 2026-12-20
- **Feature**: commit-pr
- **Decision**: for a session in a Git repository the inspector draws Agents (with its move and collapse buttons), Why It Needs You, Source Control, then the Pull Request sections. Source Control replaces Proposed changes; outside Git, Proposed changes stays. The R-03 captures draw Source Control as the first section and no Agents section.
- **Rationale**: Asked "R-03: no mockup, o inspector mostra só 'Source Control' (e 'Pull Request'). Hoje o inspector do wai sempre abre com a seção 'Agents' (subagentes, botões mover/recolher), depois 'Why It Needs You' e 'Proposed changes'. Como fica a ordem?", the user picked "Agents em cima (Recomendado)".

### AD-015: A watched PR shows the Watching section, with the PR's buttons in it

- **Status**: active (AD-015)
- **Date**: 2026-12-20
- **Feature**: commit-pr
- **Decision**: while a session's PR is watched, the inspector draws Watching under Pull Request (Checks "Every 2 min", Wakes "Failed checks, reviews", Stops "Merge, close or archive"), with Stop Watching and Open in Browser in it, as `r03-pr` draws. `r03-source-control-pr` has no Watching section and puts the two buttons under the checks.
- **Rationale**: Asked "R-03: os dois mockups divergem sobre a PR. O r03-pr mostra 'Pull Request' e uma seção 'Watching' (...) com os botões. O r03-source-control (...) só mostra 'Pull Request' com Stop Watching e Open in Browser logo abaixo dos checks. Qual vale?", with "1. Com Watching (recomendo)" and "2. Sem Watching", the user answered "1".

### AD-016: wai asks an agent a hidden question through a closed ACP session on that agent

- **Status**: active (AD-016)
- **Date**: 2026-12-20
- **Feature**: commit-pr
- **Decision**: drafts (commit message, PR title and body) and any later hidden question open a new ACP session on the asking session's agent, prompt it, collect its text, and close it. Its id is kept in the state file and left out of History; its events never reach a transcript or extensions. No agent-specific command line (`claude -p`) is used.
- **Rationale**: Asked to choose between "1. Sessão escondida do próprio agente da sessão, pelo ACP (recomendo)" and "2. Linha de comando do agente, como o Orca faz (`claude -p`)", the user answered "1".

### AD-017: The R-03 screens accept the existing app and the shot data where they differ from the captures

- **Status**: active (AD-017)
- **Date**: 2026-12-21
- **Feature**: commit-pr
- **Decision**: the R-03 pictures are judged with three accepted differences: the chat transcript (its messages, Edits card, tool rows and "Esc to stop" footer), the composer and the bottom bar are wai's existing ones, which R-03 does not change; the sidebar's Working and Drafts subtitles are the screenshot agent's text ("Thinking...", "New session"); the `r03-source-control-menu` header reads "↑1" because the shot repository holds an unpushed commit, so Push and Undo Last Commit are live. The file-row differences were fixed instead (b8c81bc).
- **Rationale**: Asked "As outras diferenças das telas não são do painel novo: o histórico do chat e a caixa de mensagem (o app atual, que esta entrega não mexeu), textos do agente de teste na barra lateral e o '↑1' na tela do menu (o repositório de teste precisa de um commit não enviado para Push e Undo ficarem ativos). Registro essas como diferenças aceitas para fechar a verificação?", the user answered "Aceitar (Recomendado)". Asked about the file list ("o nome do arquivo é cortado ... Arquivos de código mostram um ícone de código ... Corrijo?"), the user answered "Corrigir os dois (Recomendado)".

### AD-018: Worktree setup, deletion, cleanup and script approval follow the owner's four R-02 answers

- **Status**: active (AD-018)
- **Date**: 2026-12-21
- **Feature**: worktree-lifecycle
- **Decision**: a failed setup script marks its step failed with its output in the transcript and the agent starts anyway; deleting a worktree (by hand or by the cleanup) deletes its branch only when it is merged (contained in the default branch, or its pull request merged) and keeps it otherwise; the cleanup removes only worktrees whose pull request merged, with no age policy; an approval of a repository script holds for that repository and that exact command, and a changed command asks again.
- **Rationale**: Asked "R-02: quando o script de setup de uma worktree nova falha (ex.: `pnpm install` dá erro), o que acontece com a sessão?", the user answered "Agente começa mesmo assim (Recomendado)". Asked "R-02: ao apagar uma worktree (pela lista ou pela limpeza automática), o que acontece com a branch dela (ex.: wai/dock-dark)?", the user answered "Apaga só se mergeada (Recomendado)". Asked "R-02: a limpeza automática deve remover worktrees só quando o PR foi mergeado (...), ou também por idade (ex.: worktree parada há 30 dias)?", the user answered "Só PR mergeado (Recomendado)". Asked "R-02: quando você aprova um script do repositório ('Always Run This Command'), a aprovação vale para quê?", the user answered "Esse projeto + esse comando (Recomendado)".

### AD-019: The R-02 screens keep the existing app and put Worktree under Agents

- **Status**: active (AD-019)
- **Date**: 2026-12-21
- **Feature**: worktree-lifecycle
- **Decision**: the inspector draws Agents, Worktree, then Source Control; the R-02 captures draw Worktree above Agents. The R-02 captures bind only the parts R-02 adds (the Worktrees settings page, the "This Project" group, the setup approval card, the "Preparing worktree" steps, the Worktree section, the "Waiting to run setup" row subtitle and the "Starts after setup" agent words); the sidebar's other rows, the transcript's messages and status line, the composer, the bottom bar and the Settings nav's other entries stay wai's existing ones.
- **Rationale**: Asked "R-02: o mockup desenha a seção 'Worktree' (Branch, From, Path, Copied, Setup) no TOPO do painel da direita, acima de 'Agents'. No R-03 você escolheu deixar Agents em cima de Source Control. Onde fica a seção Worktree?", the user answered "Agents, Worktree, Source Control (Recomendado)". Asked "R-02: os mockups também desenham partes do app que já existem e que o R-02 não muda: barra lateral, chat, caixa de mensagem e a lista de páginas das configurações. Onde o app atual for diferente do desenho, qual vale?", the user answered "Vale o app atual (Recomendado)".

### AD-020: The R-06 capture binds the nested rows; tool calls keep the agent's titles

- **Status**: active (AD-020)
- **Date**: 2026-12-22
- **Feature**: agent-tools
- **Decision**: the R-06 captures bind only what R-06 adds to the sidebar (the nested rows, their lines and a child shown again in Needs You); the transcript, the composer, the inspector and the bottom bar stay wai's existing ones, as AD-019 does for R-02. Calls to wai's tools show in the transcript with the title the agent gives them; wai does not retitle them as the capture's "wai: Opened <title>" rows do.
- **Rationale**: Asked "Na conversa do mockup do R-06, as chamadas às ferramentas do wai aparecem com nomes legíveis (\"wai: Opened Notes: Familiar section\"). Mas o wai mostra o nome que o próprio agente dá à chamada, que pode vir cru (algo como \"open_session\"). O que a especificação deve exigir?", the user answered "Nome do agente (Recomendado)".

### AD-021: wai's own MCP server for sessions is the wai binary relaying over loopback

- **Status**: active (AD-021)
- **Date**: 2026-12-22
- **Feature**: agent-tools
- **Decision**: the tools wai gives its sessions (R-06) are served by the wai binary itself, run by the agent as the stdio MCP server `wai` (`wai --agent-tools`). It relays each call to the running wai over a loopback port, with the calling session's `browser_token` as both the secret and the caller's identity, passed in the server's environment (`WAI_AGENT_TOOLS`), never in its arguments. Later host tools for sessions (the settings tools included) join this server instead of adding another.
- **Rationale**: asked how a session should reach wai, the user answered "O próprio wai (Recomendado)". Every agent wai runs speaks stdio MCP, and `links.rs` already proves the loopback-with-token path.

### AD-022: A capture binds neither the monitor's height nor what extensions draw

- **Status**: active (AD-022)
- **Date**: 2026-12-22
- **Feature**: agent-tools (first given for review-pane)
- **Decision**: a picture taken on this Mac's 883 pt monitor may cut what a 982 pt capture shows at the bottom; the app fills whatever height the monitor gives it. Items an extension supplies (the bottom bar's `MCP`, `Remote`, `Week`, and by the same reason the left rail's extension entries such as Routines and Familiar) are not bound by a capture, since the screenshot build runs without extensions.
- **Rationale**: shown the R-04 picture against its capture on 2026-12-20, with "2." the window shorter than the capture and its lower part cut, and "3." the bottom bar's MCP/Remote/Week items missing, the user answered "2. isso é indiferente, vai ficar com a altura do monitor" and "3. isso é irelevante, esses dados vem com uma extensão." The rail's extension entries are the same case as answer 3.

## Handoff
