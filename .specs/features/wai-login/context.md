# wai-login Context

**Gathered:** 2026-12-12
**Spec:** `.specs/features/wai-login/spec.md` (not written yet)
**Status:** Spec approved 2026-12-12; design

---

## Feature Boundary

An account inside wai, the base for remote control, wai-office, token sharing and moving settings between computers. Delivery 1: sign in / sign out plus syncing settings between computers. The other consumers get their own specs.

---

## Implementation Decisions

### Sign-in method

- GitHub OAuth. User picked "GitHub OAuth (Recomendado)".

### Delivery 1

- Login + settings sync. User picked "Login + sincronizar configs (Recomendado)".

### Backend

- User first picked "Servidor Go próprio na VPS (Recomendado)", then asked: "O que conseguimos fazer para não precisar esbarrar na LGPD? podemos usar o github como forma de logar, armazenar as configurações dentro do github do usuário, o que acha?"
- Agent answered: LGPD cannot be avoided entirely (GitHub login, id, e-mail and IP are personal data), but data kept between the user and GitHub is not processed by DGA; a server brings it back. Offered a server-less delivery 1.
- User picked "Com servidor Go já agora": the Go server on the VPS ships in delivery 1, so delivery 1 needs a privacy notice and the LGPD basics for what the server keeps.

### Storage

- Synced data lives in a secret gist in the user's GitHub account. User picked "Gist secreto (Recomendado)" (scope `gist` only; anyone with the gist URL can read it).

### Sync mode

- Automatic: a change is uploaded, opening wai downloads; on conflict the most recent change wins. User picked "Automática (Recomendado)".

### What is synced

- `settings.toml`, the list of installed extensions, and each extension's data. User picked "Settings (settings.toml), Extensões instaladas, Dados das extensões".
- Extension data may hold tokens and the gist is readable by URL, so extension data is encrypted before it leaves the computer.
- The server keeps one encryption key per user; wai encrypts locally, so the gist alone reveals nothing and the server never sees the content. User picked "Servidor guarda a chave (Recomendado)".
- Each extension declares in its manifest what of its data syncs; nothing else leaves the computer (wai-remoto's pairings belong to one computer). User picked "Extensão declara no manifest (Recomendado)".

### Who has an account

- Any GitHub account can sign in; this needs a privacy notice and a "delete my account" action. User picked "Qualquer conta GitHub (Recomendado)".

### Login is optional

- wai works as today without an account; signing in only turns on sync and the later features. User picked "Login opcional (Recomendado)".

---

### Design choices (2026-12-12)

- Sign-in uses GitHub's device flow: wai shows a code, opens github.com/login/device, the server checks the token belongs to the wai app, issues a session and discards the token. User picked "Device flow (Recomendado)".
- The account server stores its data in Postgres on Coolify. User picked "Postgres no Coolify" over SQLite.

## Facts found in the code

- `settings.toml` (`crates/wai-settings/src/lib.rs`, `Settings`) holds agents, models, terminal, fonts, theme, updates, conversation and extension indexes. No secrets today.
- `escritorio` deferred GitHub/Google login to a later swap (OFC-27); `wai-remoto` pairs phones with a QR + per-device token over Tailscale (AD-001).

---

## Deferred Ideas

- Remote control, wai-office and token sharing on top of the account: their own specs.
