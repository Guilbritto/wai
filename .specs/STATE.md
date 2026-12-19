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

## Handoff
