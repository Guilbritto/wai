# Review Pane Context

Roadmap item R-04 (`docs/ROADMAP.md`, branch `docs/roadmap`). The binding source is the mockup `captures/r04-review-*.png`.

## Standing rule

Usability doubts take Orca's behaviour as the base (owner, 2026-12-18: "Sempre que houver uma dúvida de usabilidade que conflita com o wai, vamos pegar a usabilidade do orca como base, pois ela é mais concisa."). Orca and T3 Code were read in `/tmp/wai-research` on 2026-12-18; the defaults in the spec's Assumptions cite which one they follow.

## Decisions

### D1: The toolbar capsule gets a Review button

- **Asked**: "The mockup adds a Review button (⌘⌥R) to the toolbar's right capsule, between Search and Inspector. Today docs/design-system.md says that capsule only holds terminal, search and inspector. Should I add the button and update the doc?"
- **Answer**: "Adicionar, como no mockup (Recomendado)" (2026-12-18).
- **Effect**: a git-compare button, pressed while Review is open; ⌘⌥R toggles too; `docs/design-system.md` Layout lists it (AD-011).

### D2: The activity capsule says what is being reviewed

- **Asked**: "With Review open, the toolbar status reads 'Reviewing 3 changed files'. Today that spot shows the agent's state. What should it show with Review open?"
- **Answer**: "\"Reviewing N changed files\" (Recomendado)" - shown while the agent is idle; working, needs you and error keep the agent's status; N is the files in the open tab (2026-12-18).
