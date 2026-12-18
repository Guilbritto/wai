# Session lifecycle: decisions

Roadmap item R-01 (`docs/ROADMAP.md` on branch `docs/roadmap`). Mockups: `r01-inbox`, `r01-snoozed` (`.superpowers/roadmap-now`, untracked by rule; copies in `captures/`, kept out of git).

## Answered on 2026-12-18

### D1 Archive

- **Question**: "R-01 Archive: no wai de hoje, o History é a lista de sessões do próprio agente, e uma sessão vai para lá quando você a encerra pelo × "End session" da linha. Como o Archive deve funcionar?"
- **Answer**: "Igual ao End session (Recomendado)": Archive ends the session, which stays in History and can be resumed from there. No new storage. The row's × is renamed Archive.

### D2 Grouped sessions

- **Question**: "R-01 grupos: hoje uma sessão que está num grupo ou work area aparece dentro do grupo, e não nas seções Needs You, Working e Done. Quando uma sessão de grupo entra em Snooze ou Done, o que acontece?"
- **Answer**: "Vai para Snoozed/Done (Recomendado)": it shows in Snoozed or Done like any other session and returns to its group when it wakes or gets a message. It stays a member of the group.

### D3 Snooze options

- **Question**: "R-01 submenu de Snooze: o mockup tem For 1 Hour, Until This Evening, Until Tomorrow, Until Monday, Until Checks Finish (desabilitado) e Custom…. Hoje o wai não tem seletor de data e hora. O que entra agora?"
- **Answer**: "4 horários + Custom…": the four times plus a date and time picker. Until Checks Finish is not in the menu (it comes with R-03, which watches the PR). AD-006.

### D4 Mockup extras

- **Question**: "R-01 extras do mockup: além do ciclo de vida, o mockup reescreve os subtítulos das linhas ("Wants to edit 2 files", "Explore asks which…", "Finished, 3 files changed"), mostra o status "Plan written" e uma seção "Why It Needs You" no inspector. Isso entra no R-01?"
- **Answer**: "Sim, tudo do mockup": rewrite every row's subtitle, detect a written plan, and add the inspector section.

### D5 PR parts of the mockup

- **Question**: "R-01 e PR: o mockup mostra coisas de pull request nas linhas (badge #41/#40, "Waiting on review", "Merged in #40"). O wai não acompanha PR hoje; isso é o R-03. O que fazer no R-01?"
- **Answer**: "Fica para o R-03 (Recomendado)". AD-006.

### D6 Working subtitle

- **Question**: "R-01 linha Working: no mockup o subtítulo é "wai, worktree theme-import" (projeto e worktree). Hoje mostra o que o agente está fazendo ("Running cargo test", "Thinking…"). Qual fica?"
- **Answer**: "O que o agente faz (Recomendado)". AD-007.

### D7 Unread

- **Question**: "R-01 negrito: no mockup, título em negrito marca sessão não lida (terminou e você ainda não abriu). Hoje o wai só põe em negrito quem precisa de você e não existe "não lida". Entra no R-01?"
- **Answer**: "Não, só Needs You (Recomendado)". AD-007.

### D8 Row menu

- **Question**: "R-01 menu da linha: o mockup desenha só Snooze, Mark as Done, Archive, Open to the Side e Rename…. O menu de hoje também tem Fork, Continue in terminal, Move to group, New group with this session e Remove from group, que o mockup não mostra. O que fazer com eles?"
- **Answer**: "Ficam abaixo (Recomendado)". AD-008.
