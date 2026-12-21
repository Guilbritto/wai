# Worktree Lifecycle Context

Roadmap item R-02 (`docs/ROADMAP.md`, branch `docs/roadmap`). The binding sources are the mockups `captures/r02-worktrees-*.png` (the Worktrees settings page) and `captures/r02-setup-*.png` (a new worktree waiting on its setup script).

## Standing rule

Usability doubts take Orca's behaviour as the base (owner, 2026-12-18: "Sempre que houver uma dúvida de usabilidade que conflita com o wai, vamos pegar a usabilidade do orca como base, pois ela é mais concisa."). Orca was read in `/tmp/wai-research/orca` on 2026-12-21: the delete dialog copy, the `ORCA_ROOT_PATH` and `ORCA_WORKTREE_PATH` script variables, and its refusal to remove a worktree with running agent sessions. Approval by exact command follows T3 Code, as the roadmap says.

## Decisions

### D1: A failed setup script

- **Asked**: "R-02: quando o script de setup de uma worktree nova falha (ex.: `pnpm install` dá erro), o que acontece com a sessão?" (2026-12-21)
- **Answer**: "Agente começa mesmo assim (Recomendado)" (2026-12-21).
- **Effect**: the step shows as failed with the script's output in the transcript, and the agent starts with the first message (AD-018).

### D2: The branch of a deleted worktree

- **Asked**: "R-02: ao apagar uma worktree (pela lista ou pela limpeza automática), o que acontece com a branch dela (ex.: wai/dock-dark)?" (2026-12-21)
- **Answer**: "Apaga só se mergeada (Recomendado)" (2026-12-21).
- **Effect**: the branch is deleted when the default branch contains it or its pull request merged; otherwise it stays (AD-018).

### D3: What the cleanup removes

- **Asked**: "R-02: a limpeza automática deve remover worktrees só quando o PR foi mergeado (como no mockup: 'Remove worktrees whose pull request merged, After 7 Days'), ou também por idade (ex.: worktree parada há 30 dias)?" (2026-12-21)
- **Answer**: "Só PR mergeado (Recomendado)" (2026-12-21).
- **Effect**: one policy, merged pull requests, with the delay the popup sets; no age policy (AD-018).

### D4: What an approval covers

- **Asked**: "R-02: quando você aprova um script do repositório ('Always Run This Command'), a aprovação vale para quê?" (2026-12-21)
- **Answer**: "Esse projeto + esse comando (Recomendado)" (2026-12-21).
- **Effect**: an approval is keyed by the repository and the exact command; a changed command, or the same command in another repository, asks again (AD-018).

### D5: Where the Worktree section sits

- **Asked**: "R-02: o mockup desenha a seção 'Worktree' (Branch, From, Path, Copied, Setup) no TOPO do painel da direita, acima de 'Agents'. No R-03 você escolheu deixar Agents em cima de Source Control. Onde fica a seção Worktree?" (2026-12-21)
- **Answer**: "Agents, Worktree, Source Control (Recomendado)" (2026-12-21).
- **Effect**: the inspector draws Agents, Worktree, then Source Control (AD-019).

### D6: The existing app in the mockups

- **Asked**: "R-02: os mockups também desenham partes do app que já existem e que o R-02 não muda: barra lateral, chat, caixa de mensagem e a lista de páginas das configurações. Onde o app atual for diferente do desenho, qual vale?" (2026-12-21)
- **Answer**: "Vale o app atual (Recomendado)" (2026-12-21).
- **Effect**: the captures bind only what R-02 adds; the rest stays wai's existing screens (AD-019).
