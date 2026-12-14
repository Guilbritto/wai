# wai-login Design

**Spec**: `.specs/features/wai-login/spec.md`
**Status**: Approved 2026-12-12 - user: "pode seguir"

---

## Architecture Overview

Three parts: a Go account server (`services/wai-account/`, Postgres, deployed on Coolify), a Rust client crate in wai (`crates/wai-account/`: sign-in, session, key, gist sync, encryption), and wai's UI (Settings > Account, the Extensions page's "From your other computers"). GitHub is both the identity provider (device flow) and the storage (a secret gist). The server never sees synced content; the gist never holds a readable secret.

```mermaid
sequenceDiagram
    participant U as User
    participant W as wai (wai-account)
    participant G as GitHub
    participant S as wai-account server
    U->>W: Sign in with GitHub
    W->>G: POST /login/device/code (client_id, scope=gist)
    G-->>W: device_code, user_code, verification_uri, interval
    W->>U: show user_code (copied), open github.com/login/device
    U->>G: paste code, authorize
    loop every interval, up to 10 min
        W->>G: POST /login/oauth/access_token (device_code)
    end
    G-->>W: GitHub token
    W->>S: POST /v1/sessions {github_token}
    S->>G: POST /applications/{client_id}/token (basic auth: id+secret)
    G-->>S: 200 + user (id, login, avatar)
    S-->>W: wai session token, account
    Note over S: token discarded, session stored as SHA-256
    W->>W: keep both tokens in the OS credential store
    W->>S: GET /v1/key
    S-->>W: 256-bit key (created on first call)
```

```mermaid
flowchart TD
    A[wai opens, signed in] --> B[GET gist wai-sync]
    B --> C{per item: remote changed_at > local?}
    C -- yes --> D[apply: write settings.toml / note missing extensions / decrypt + write ext files]
    C -- no --> E[keep local]
    D --> F[Account: Synced at time]
    E --> F
    G[settings.toml / extensions.json / declared ext file changes] --> H[debounce 10 s]
    H --> I{content hash differs from last synced?}
    I -- yes --> J[PATCH gist item + manifest]
    I -- no --> K[nothing: an applied download is not echoed]
    J -- fails --> L[Sync pending, retry 30 s doubling up to 5 min]
```

**Where the rules run.** Every rule the user sees - which item wins, what is excluded (`terminal.shell`), which extensions are missing, size limits, the Account section's state - lives in `crates/wai-account` as plain functions over data, tested with `cargo test`. The GPUI views only render the state the crate returns. The server's rules are tested with `go test` against a Postgres started by the test (or `WAI_ACCOUNT_TEST_DSN`).

---

## Code Reuse Analysis

### Existing Components to Leverage

| Component | Location | How to Use |
| --------- | -------- | ---------- |
| OS credential store | `crates/wai-settings/src/secrets.rs` (`Secrets`, service `wai`) | Store `account/session`, `account/github`, `account/key` entries; `Secrets::memory()` in tests |
| HTTPS client | `crates/wai/src/update.rs` (`get`, hyper + rustls on ring, `Limited` body) | Move into `wai-account::http` as a small client with GET/POST/PATCH/DELETE + JSON; `update.rs` calls it |
| AES-256-GCM | `ring` (already in `Cargo.lock` through rustls) | `ring::aead::AES_256_GCM`, random nonce from `ring::rand::SystemRandom` |
| Settings watcher | `crates/wai/src/workspace.rs:673` (`watch_settings`, `reload_settings`) | `reload_settings` notifies the sync engine; a downloaded `settings.toml` reloads through the same path |
| Settings editing | `crates/wai-settings/src/edit.rs` (`toml_edit`) | Strip / keep `terminal.shell` while preserving the user's file layout |
| One wai per state folder | `crates/wai/src/instance.rs` | The process holding `wai.lock` is the only sync owner (EDGE-07) |
| Extension store | `crates/wai-ext/src/store.rs` (`ExtStore`, `Record`) | Source of the installed list; `Record` gains an optional `source` |
| Extension index | `crates/wai-ext/src/index.rs` | Resolve a synced id to an installable entry on the other computer |
| Manifest parsing | `crates/wai-ext/src/manifest.rs` (`API = "1.22"`) | New `[sync] files = [...]`, API 1.23 |
| Opening the browser | `open` crate (`crates/wai/Cargo.toml`) | Open `verification_uri` |
| Settings sections | `crates/wai/src/settings_view.rs` (`Section`) | New `Section::Account` |
| Go server pattern | `extensions/wai-escritorio/server/` (config, hub, tests) | Same layout: `main.go`, `config.go`, handlers, table tests |

### Integration Points

| System | Integration Method |
| ------ | ------------------ |
| GitHub OAuth device flow | `https://github.com/login/device/code`, `https://github.com/login/oauth/access_token` (`grant_type=urn:ietf:params:oauth:grant-type:device_code`); errors `authorization_pending`, `slow_down` (+5 s), `expired_token`, `access_denied`. Device flow must be enabled on the OAuth app |
| GitHub token check | Server: `POST https://api.github.com/applications/{client_id}/token` with basic auth `client_id:client_secret`; `200` returns the user, `404` = not a token of this app |
| GitHub gists | `GET /gists` (paged, find description `wai-sync`), `POST /gists` (`public: false`), `PATCH /gists/{id}`, `DELETE /gists/{id}` |
| Postgres | Coolify resource; server reads `DATABASE_URL`; schema migrated at start |
| Coolify | `services/wai-account/Dockerfile`, `/health`, env `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET`, `DATABASE_URL`, `PUBLIC_URL` |
| wai build | Server URL and OAuth `client_id` are build constants in `wai-account` (`WAI_ACCOUNT_URL`, `WAI_GITHUB_CLIENT_ID` env at build, defaults to production); tests point at a local server |

---

## Components

### Account server (`services/wai-account/`, Go)

- **Purpose**: Hold accounts, wai sessions and per-account keys; check GitHub tokens.
- **Interfaces** (JSON over HTTPS, session as `Authorization: Bearer <token>`):
  - `POST /v1/sessions {github_token}` → `201 {session, account{id, login, avatar_url}}`; `401` token not from wai's app; `429` over 10/min per address (SRV-07; address from `X-Forwarded-For` the last hop, appended by Coolify's proxy).
  - `GET /v1/me` → `200 account` (renews session, SRV-05).
  - `DELETE /v1/sessions/current` → `204` (sign out, LOGIN-09).
  - `GET /v1/key` → `200 {key: base64}` (created on first call, SRV-08).
  - `DELETE /v1/account` → `204`, deletes account, key, sessions (DEL-03).
  - `GET /privacy` (pt-BR / en by `Accept-Language`, `?lang=`), `GET /health`.
  - Daily job: delete accounts with `last_seen < now - 24 months` (SRV-10); delete expired sessions.
- **Dependencies**: Postgres, GitHub API.
- **Reuses**: escritorio server's layout and test style.

### `wai-account` crate (`crates/wai-account/`, Rust)

- **Purpose**: Everything the client does for the account, without GPUI.
- **Interfaces**:
  - `http::Client` - GET/POST/PATCH/DELETE, JSON, body limit; `update.rs` moves onto it.
  - `signin::start() -> DeviceCode`, `signin::poll(&DeviceCode) -> Poll { Pending, SlowDown, Token, Expired, Denied }`, `signin::finish(github_token) -> Session` - the state machine `SignedOut → Pending{code, deadline} → SignedIn | SignedOut{message}` (LOGIN-03..07), deadline 10 min.
  - `Account::load(&Secrets) -> Option<Account>`, `Account::sign_out()`, `Account::delete()`.
  - `sync::Engine` - `on_open()`, `on_local_change(Item)`, `status() -> SyncStatus { Synced(at), Pending, Offline, Revoked, Error(String) }`.
  - `sync::plan(local: &Snapshot, remote: &Snapshot) -> Plan` - pure: per item, apply / upload / keep (SYNC-02, SYNC-04, SYNC-11).
  - `sync::settings_for_upload(&str) -> String` and `sync::merge_downloaded(local: &str, remote: &str) -> String` - drop / keep `terminal.shell` (SYNC-05).
  - `sync::missing_extensions(synced, installed) -> Vec<Offer>` (SYNC-07).
  - `crypto::seal(key, ext_id, bytes) -> Vec<u8>`, `crypto::open(...)` - AES-256-GCM, 12-byte random nonce, AAD = `wai-sync:<ext_id>` (EXT-03, EXT-06).
- **Dependencies**: `wai-settings` (Secrets), `wai-ext` (store, manifest, index), `ring`, `hyper*`, `tokio`, `toml_edit`, `serde_json`.
- **Reuses**: listed above.

### Account section (`crates/wai/src/settings_view/account.rs`)

- **Purpose**: Render the account state from `wai-account`: signed out (button + Privacy link), pending (code, "Waiting for GitHub…", Cancel), signed in (avatar, login, last sync / pending / error lines, Sign out, Delete account with confirm dialog).
- **Reuses**: Settings rows and buttons from `docs/design-system.md`, palette roles only.

### "From your other computers" (Extensions page)

- **Purpose**: List `missing_extensions` with Install (normal consent flow, SYNC-08); an entry found in no configured index shows "Not in your extension indexes" with no button.
- **Location**: `crates/wai/src/extensions_view/`.

### Manifest `[sync]` (`crates/wai-ext/src/manifest.rs`)

- **Purpose**: `[sync] files = ["config.json"]`, relative paths inside the data folder, no `..`, no absolute paths; requires `api >= 1.23`.

---

## Data Models

### Postgres

```sql
create table accounts (
  id          bigserial primary key,
  github_id   bigint unique not null,
  login       text not null,
  avatar_url  text not null,
  sync_key    bytea,               -- 32 bytes, null until first GET /v1/key
  created_at  timestamptz not null default now(),
  last_seen   timestamptz not null default now()
);
create table sessions (
  token_hash  bytea primary key,   -- sha256(token); token = 32 random bytes, base64url
  account_id  bigint not null references accounts(id) on delete cascade,
  expires_at  timestamptz not null
);
```

### Gist `wai-sync` (description `wai-sync`, secret)

| File | Content |
| ---- | ------- |
| `manifest.json` | `{"version":1,"items":{"settings":{"changed_at":<unix ms>,"hash":"<sha256>"},"extensions":{...},"ext.<id>":{...}}}` |
| `settings.toml` | The user's file without `terminal.shell` |
| `extensions.json` | `[{"id","version","source"?}]` |
| `ext.<id>.bin` | base64(nonce ‖ AES-256-GCM(JSON `{"files":{"<path>":"<base64>"}}`)) |

### Local `<config>/sync.json`

`{"account_login","gist_id","items":{"<item>":{"changed_at","hash"}}}`: what was last synced. A local item whose hash differs from it changed locally at its file's modification time.

---

## Error Handling Strategy

| Error Scenario | Handling | User Impact |
| -------------- | -------- | ----------- |
| Server unreachable | Keep session; sync uses cached key from credential store | "Can't reach the wai server" (EDGE-01) |
| Server `401` | Delete local tokens | Signed out, "Your session ended. Sign in again." (LOGIN-10) |
| GitHub `401` on gist | Stop sync | "GitHub access was revoked. Sign in again." (EDGE-04) |
| GitHub `403/429` or network | Keep pending, retry 30 s doubling to 5 min | "Sync pending" (EDGE-02) |
| Gist missing (`404`) | Create a new one on next upload | none (EDGE-05) |
| Downloaded settings do not parse | Keep local | "The synced settings could not be read." (EDGE-06) |
| Decryption fails | Keep local files | "Could not read <ext> data from the sync." (EXT-06) |
| Gist deletion fails after account deletion | Server data is gone | DEL-04 message with link to `https://gist.github.com/<login>` |

---

## Risks & Concerns

| Concern | Location | Impact | Mitigation |
| ------- | -------- | ------ | ---------- |
| `Record` keeps no install source | `crates/wai-ext/src/store.rs:40` | An extension installed from a folder or git URL cannot be installed elsewhere from the id alone | `Record` gains optional `source` (index id or git URL) at install; old records resolve through the indexes; otherwise "Not in your extension indexes" |
| HTTP client lives inside `update.rs` | `crates/wai/src/update.rs:496` | Copying it would fork TLS setup | Move it to `wai-account::http` in one task, `update.rs` tests stay green |
| A secret gist is readable by URL | gist | `settings.toml` content readable if the URL leaks | Settings hold no secrets today (context.md); extension data is encrypted; documented on the privacy page |
| Clock skew decides "most recent" | sync | A computer with a wrong clock wins wrongly | Accepted (user picked most-recent-wins); `changed_at` from the computer's clock |
| `X-Forwarded-For` can be forged | server rate limit | Bypass of SRV-07 | Trust only the last hop Coolify's proxy appends; 10/min is abuse control, not auth |
| Extension writes a declared file while sync writes it | ext data | Torn file | Downloaded data is written before the extension starts (EXT-04); writes go to a temp file + rename |
| Server commits would bump wai's version | `.github/workflows/release.yml` | A server change releases wai | Server commits use `chore:` (same rule as extensions); its deploy is Coolify from `main` |

---

## Tech Decisions

| Decision | Choice | Rationale |
| -------- | ------ | --------- |
| Sign-in flow | GitHub device flow, server checks the token with `POST /applications/{client_id}/token` | User picked "Device flow (Recomendado)"; no secret in the app, no local listener; the check stops tokens from other apps getting a wai session |
| Server database | Postgres on Coolify, driver `github.com/jackc/pgx/v5` | User picked "Postgres no Coolify"; Go's standard library has no Postgres driver (AD-004) |
| Encryption | `ring` AES-256-GCM, AAD binds the ciphertext to the extension id | Already in the tree; a swapped file fails to open |
| Session token | 32 random bytes, stored as SHA-256 | SRV-03; same model as wai-remoto |
| Server location | `services/wai-account/` in this repo, `chore:` commits | Not an extension, not part of wai's binary (AD-005) |
