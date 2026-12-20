# Commit and Pull Request Context

Roadmap item R-03 (`docs/ROADMAP.md`, branch `docs/roadmap`). The binding sources are the mockups `captures/r03-source-control-*.png` (Source Control, Orca's model, AD-012) and `captures/r03-pr-*.png` (the PR watch).

## Standing rule

Usability doubts take Orca's behaviour as the base (owner, 2026-12-18: "Sempre que houver uma dúvida de usabilidade que conflita com o wai, vamos pegar a usabilidade do orca como base, pois ela é mais concisa."). Orca and T3 Code were read in `/tmp/wai-research` on 2026-12-18 and 2026-12-20; the defaults in the spec's Assumptions cite which one they follow. Orca has no PR watch that wakes an agent; the watch follows T3 Code's `PullRequestWatchReactor` and `pullRequestWatch.ts`.

## Decisions

### D1: Source Control sits under Agents and Why It Needs You

- **Asked**: "R-03: no mockup, o inspector mostra só 'Source Control' (e 'Pull Request'). Hoje o inspector do wai sempre abre com a seção 'Agents' (subagentes, botões mover/recolher), depois 'Why It Needs You' e 'Proposed changes'. Como fica a ordem?"
- **Answer**: "Agents em cima (Recomendado)" (2026-12-20).
- **Effect**: the inspector draws Agents, Why It Needs You, then Source Control in place of Proposed changes for a session in a Git repository, then Pull Request. Outside Git, Proposed changes stays (AD-014).

### D2: The Watching section

- **Asked**: "R-03: os dois mockups divergem sobre a PR. O r03-pr mostra 'Pull Request' e uma seção 'Watching' (Checks: Every 2 min / Wakes: Failed checks, reviews / Stops: Merge, close or archive) com os botões. O r03-source-control, que você aprovou por último, só mostra 'Pull Request' com Stop Watching e Open in Browser logo abaixo dos checks. Qual vale?" (2026-12-20)
- **Answer**: "1" - with Watching (2026-12-20).
- **Effect**: while a PR is watched, the inspector draws the Watching section under Pull Request, as `captures/r03-pr-light.png` does, with Stop Watching and Open in Browser in it; `captures/r03-source-control-pr.png` puts the buttons under the checks instead (AD-015).

### D3: How the agent drafts

- **Asked**: "como o agente escreve a mensagem de commit e o texto da PR. 1. Sessão escondida do próprio agente da sessão, pelo ACP (recomendo) ... 2. Linha de comando do agente, como o Orca faz (`claude -p`) ... Qual opção você prefere para os rascunhos, 1 ou 2?" (2026-12-20)
- **Answer**: "1" (2026-12-20).
- **Effect**: drafts run in a hidden ACP session on the session's agent (AD-016); see `design.md` Approaches.
