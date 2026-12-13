# wai-login Tasks

## Execution Protocol (MANDATORY -- do not skip)

Implement these tasks with the `tlc-spec-driven` skill: **activate it by name and follow its Execute flow and Critical Rules.** Do not search for skill files by filesystem path. The skill is the source of truth for the full flow (per-task cycle, sub-agent delegation, the walk, check_proofs, the Verifier and the screens sub-agent).

**If the skill cannot be activated, STOP and tell the user - do not proceed without it.**

---

**Design**: `.specs/features/wai-login/design.md`
**Status**: Approved
**Approved**: 2026-12-12 - user: "aprovado"
**Build**: `cargo fmt --all --check; cargo clippy --workspace --all-targets --no-default-features -- -D warnings; test ! -d services/wai-account || (cd services/wai-account && go vet ./... && test -z "$(gofmt -l .)")`
**Run server**: `(docker start wai-account-pg >/dev/null 2>&1 || docker run -d --name wai-account-pg -e POSTGRES_PASSWORD=test -p 54329:5432 postgres:17 >/dev/null) && cd services/wai-account && WAI_ACCOUNT_TEST_DSN='postgres://postgres:test@localhost:54329/postgres?sslmode=disable' go test -v -count=1 ./...`
**Run account**: `cargo test -p wai-account`
**Run ext**: `cargo test -p wai-ext --lib --test manifest`
**Run wai**: `cargo build -p wai-agent --bin wai-fake-agent && cargo test -p wai --bin wai --no-default-features -- account_ sync_ update::`

### Prerequisites (before T1, not tasks)

- Rust gates run with `--no-default-features` (no embedded browser): this machine has no `cmake`/`ninja` for `cef-dll-sys`, and the feature does not touch `wai-browser`. CI still builds the default features.
- Go (1.27 installed) and Docker (29.9 installed) on PATH: the server's tests start Postgres 17 in the container `wai-account-pg`, port `54329`.
- No real GitHub OAuth App is needed to build or test: every GitHub call goes to a base URL the tests replace with a fake server. Creating the OAuth App (device flow on) and the Coolify resources is the user's, before the deploy.

---

## Test Coverage Matrix

> Generated from codebase, project guidelines, and spec - confirm before Execute. Guidelines found: `.github/workflows/ci.yml` and `mise.toml` (fmt, clippy `-D warnings`, `cargo test --workspace`, `go vet` + `go test` per Go module, `.github/windows-known-failures.txt`); no coverage thresholds - strong defaults applied.

| Code Layer | Required Test Type | Coverage Expectation | Location Pattern | Run Command |
| ---------- | ------------------ | -------------------- | ---------------- | ----------- |
| Server store (Postgres) | integration (real Postgres) | Every query path + constraint; SRV-01..05, 08, 10 | `services/wai-account/store_test.go` | Run server |
| Server routes | HTTP (`httptest`, fake GitHub) | Every route: happy + every listed error (401, 404, 429) | `services/wai-account/*_test.go` | Run server |
| `wai-account` pure logic (sign-in machine, plan, settings merge, crypto, ext data, view model) | unit | All branches; 1:1 to the spec ACs; every edge case | `#[cfg(test)] mod tests` per file in `crates/wai-account/src/` | Run account |
| `wai-account` HTTP and engine | unit with a local fake HTTP server / fake APIs | Each request shape and each failure status | same | Run account |
| `wai-ext` manifest and store | unit | `[sync]` parsing, API gate, path rules; `source` round-trip | `crates/wai-ext/tests/manifest.rs`, `store.rs` tests | Run ext |
| wai UI wiring (Settings > Account, Extensions page, Workspace) | integration (GPUI `TestAppContext`) | Each control's gesture and each state | `mod tests` in `settings_view/account.rs`, `extensions_view.rs`, `workspace.rs` | Run wai |
| Dockerfile, CI, docs | none | build gate only | - | build gate only |

## Gate Check Commands

> Generated from codebase - confirm before Execute.

| Gate Level | When to Use | Command |
| ---------- | ----------- | ------- |
| Quick | Server, `wai-account` or `wai-ext` tasks | the task's own run line (Run server / Run account / Run ext) |
| Full | wai UI wiring tasks | Run account, then Run wai |
| Build | End of each phase, docs and config tasks | `**Build**` line above, plus the quick gate of every layer the phase touched |

---

## Execution Plan

### Phase 1: Account server core

```
T1 → T2 → T3 → T4
```

### Phase 2: Account server routes and operations

```
T5 → T6 → T7 → T8
```

### Phase 3: wai-account client foundations

```
T9 → T10 → T11 → T12 → T13
```

### Phase 4: Sync building blocks

```
T14 → T15 → T16 → T17 → T18 → T19
```

### Phase 5: Sync engine and UI

```
T20 → T21 → T22 → T23 → T24 → T25
```

---

## Task Breakdown

### T1: Server skeleton

**What**: `go.mod`, `main.go` (HTTP server, graceful stop), `config.go` (env `DATABASE_URL`, `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET`, `PUBLIC_URL`, `GITHUB_API_URL` default `https://api.github.com`, `PORT`), `GET /health`, HTTPS-only middleware (`X-Forwarded-Proto: https` required unless `DEV=1`), `Dockerfile`.
**Where**: `services/wai-account/main.go`
**Depends on**: None
**Reuses**: `extensions/wai-escritorio/server/config.go`, `main.go`
**Requirement**: SRV-12

**Done when**:

- [x] `TestHealthAndHTTPSOnly` passes (health `200`; plain-HTTP request `403` outside DEV)
- [x] `TestConfigRequiresSecrets` passes
- [x] Gate check passes: Run server

**Tests**: unit
**Gate**: quick
**Commit**: `chore: start the wai-account server`

---

### T2: Postgres store

**What**: Schema migration at start (`accounts`, `sessions` from design.md) and store functions: upsert account by GitHub id, create session (stores SHA-256), lookup + renew to 90 days, delete session, get-or-create key, delete account, purge inactive (24 months) and expired sessions. `pgx/v5` (AD-004).
**Where**: `services/wai-account/store.go`
**Depends on**: T1
**Reuses**: none in repo
**Requirement**: SRV-01, SRV-02, SRV-03, SRV-04, SRV-05, SRV-08, SRV-10

**Done when**:

- [x] Store tests pass against `WAI_ACCOUNT_TEST_DSN`; without it they skip with "set WAI_ACCOUNT_TEST_DSN"
- [x] `TestStoreHasNoTokenOrEmailColumn` reads `information_schema.columns` and finds only the design's columns
- [x] Gate check passes: Run server

**Tests**: integration
**Gate**: quick
**Commit**: `chore: store wai accounts in Postgres`

---

### T3: GitHub token check

**What**: `checkToken(ctx, token) (GitHubUser, error)` calling `POST {GITHUB_API_URL}/applications/{client_id}/token` with basic auth; `404` → `errNotOurToken`; other non-200 → error.
**Where**: `services/wai-account/github.go`
**Depends on**: T2
**Reuses**: `net/http`
**Requirement**: SRV-01

**Done when**:

- [x] Tests with an `httptest` fake GitHub: 200 returns id/login/avatar, 404 → `errNotOurToken`, basic auth header sent, token in JSON body only
- [x] Gate check passes: Run server

**Tests**: unit
**Gate**: quick
**Commit**: `chore: check GitHub tokens belong to the wai app`

---

### T4: POST /v1/sessions with rate limit

**What**: Handler: body `{github_token}` (max 4 KB) → `checkToken` → upsert → new session (32 random bytes, base64url) → `201 {session, account}`; `401` for a foreign token; per-address limit 10/min using the last `X-Forwarded-For` hop → `429`.
**Where**: `services/wai-account/sessions.go`
**Depends on**: T3
**Reuses**: T2 store, T3 check
**Requirement**: SRV-01, SRV-02, SRV-03, SRV-04, SRV-07

**Done when**:

- [x] `TestSessionCreatesAccountWithOnlyIdentity`, `TestSessionReusesAccountAndUpdatesProfile`, `TestSessionStoredAsHash`, `TestNoGithubTokenOrEmailStored`, `TestForeignTokenIs401`, `TestSignInRateLimit` pass
- [x] Gate check passes: Run server

**Tests**: integration
**Gate**: quick
**Commit**: `chore: open wai sessions from GitHub tokens`

---

### T5: Authenticated routes

**What**: Bearer middleware (lookup + renew, `401` otherwise); `GET /v1/me`, `DELETE /v1/sessions/current`, `GET /v1/key`.
**Where**: `services/wai-account/auth.go`
**Depends on**: None - starts once Phase 1 is done
**Reuses**: T2 store
**Requirement**: SRV-05, SRV-06, SRV-08

**Done when**:

- [x] `TestAuthenticatedRequestRenewsSession`, `TestMissingUnknownExpiredSessionIs401`, `TestKeyCreatedOnceAndStable`, `TestSignOutDeletesSession` pass
- [x] Gate check passes: Run server

**Tests**: integration
**Gate**: quick
**Commit**: `chore: serve the account, its key and sign-out`

---

### T6: Account deletion and purge job

**What**: `DELETE /v1/account` (account, key, sessions) and a daily goroutine purging inactive accounts and expired sessions.
**Where**: `services/wai-account/account.go`
**Depends on**: T5
**Reuses**: T2 store
**Requirement**: DEL-03, SRV-10

**Done when**:

- [x] `TestDeleteAccountRemovesEverything`, `TestPurgeDeletesInactiveAccounts` pass
- [x] Gate check passes: Run server

**Tests**: integration
**Gate**: quick
**Commit**: `chore: delete wai accounts on request and after 24 months`

---

### T7: Privacy page and secret-free logs

**What**: `GET /privacy` in pt-BR and English (`Accept-Language`, `?lang=`) stating what is kept, why, for how long, and how to delete; request log middleware that never writes headers, bodies or query strings.
**Where**: `services/wai-account/privacy.go`
**Depends on**: T6
**Reuses**: `html/template`
**Requirement**: SRV-09, SRV-11

**Done when**:

- [x] `TestPrivacyPageLanguages`, `TestLogsHoldNoSecrets` pass
- [x] Gate check passes: Run server

**Tests**: unit
**Gate**: quick
**Commit**: `chore: serve the privacy notice and keep secrets out of logs`

---

### T8: Server CI and deploy notes

**What**: CI's Go job gets a Postgres service and `WAI_ACCOUNT_TEST_DSN` on Linux (other systems skip the store tests); `services/wai-account/README.md` with env vars, Coolify steps and the OAuth App setup (device flow on, scope `gist`).
**Where**: `.github/workflows/ci.yml`
**Depends on**: T7
**Reuses**: existing `go:test` task
**Requirement**: SRV-12

**Done when**:

- [ ] `actionlint` passes (`mise run lint:ci`) - not run locally: no actionlint/mise on this machine; CI's lint job runs it
- [x] Gate check passes: Build

**Tests**: none
**Gate**: build
**Commit**: `chore: test the account server against Postgres in CI`

---

### T9: Shared HTTP client

**What**: New crate `wai-account`; move `update.rs`'s hyper client into `wai-account::http::Client` with GET/POST/PATCH/DELETE, JSON bodies, bearer/basic headers and a body limit; `update.rs` calls it. Tests may allow plain HTTP to a local fake server.
**Where**: `crates/wai-account/src/http.rs`
**Depends on**: None - starts once Phase 2 is done
**Reuses**: `crates/wai/src/update.rs` `get`
**Requirement**: LOGIN-02 (transport)

**Done when**:

- [x] Tests against a `std::net::TcpListener` fake: each method's request line, headers and body; status and body returned; body over limit refused
- [x] Existing `update::` tests still pass (Run wai)
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: full
**Commit**: `chore: share wai's HTTPS client in wai-account`

---

### T10: Encryption

**What**: `crypto::seal(key, ext_id, bytes)` / `crypto::open(...)`: AES-256-GCM (`ring`), random 12-byte nonce prefixed, AAD `wai-sync:<ext_id>`.
**Where**: `crates/wai-account/src/crypto.rs`
**Depends on**: T9
**Reuses**: `ring`
**Requirement**: EXT-03, EXT-06

**Done when**:

- [x] Round-trip, wrong key, wrong extension id and flipped byte tests pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: encrypt synced extension data`

---

### T11: Credential store entries

**What**: `account::Stored { session, github_token, key, login, avatar_url }` saved / loaded / cleared through `Secrets` (`account/session`, `account/github`, `account/key`, `account/profile`).
**Where**: `crates/wai-account/src/store.rs`
**Depends on**: T10
**Reuses**: `crates/wai-settings/src/secrets.rs`
**Requirement**: LOGIN-08, LOGIN-11

**Done when**:

- [x] `stored_session_loads_signed_in`, `tokens_never_written_under_config` pass (`Secrets::memory()` + temp config dir scan)
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: keep the wai account in the credential store`

---

### T12: Device-flow sign-in machine

**What**: `signin::Machine` with states `SignedOut{message}`, `Pending{user_code, verification_uri, deadline}`, `SignedIn`; `start` (POST device code, scope `gist`), `poll` (pending, slow_down +5 s, expired, denied, token), `cancel` (attempt id; late results ignored), 10-minute deadline. Clock injected.
**Where**: `crates/wai-account/src/signin.rs`
**Depends on**: T11
**Reuses**: T9 client
**Requirement**: LOGIN-02, LOGIN-04, LOGIN-05, LOGIN-06, LOGIN-07

**Done when**:

- [x] `start_requests_gist_scope_and_returns_device_page`, `authorized_poll_signs_in`, `pending_after_ten_minutes_expires_with_message`, `cancel_ignores_later_completion`, `access_denied_shows_cancelled_message`, `slow_down_adds_five_seconds` pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: sign in to GitHub with the device flow`

---

### T13: Account server client

**What**: `api::Server` (`create_session`, `me`, `key`, `sign_out`, `delete_account`) and `account::Account` operations: finish sign-in (session + key into the store), sign out (server revoke, then clear store even if the server is down), `401` → signed out with "Your session ended. Sign in again.".
**Where**: `crates/wai-account/src/api.rs`
**Depends on**: T12
**Reuses**: T9, T11
**Requirement**: LOGIN-04, LOGIN-08, LOGIN-09, LOGIN-10

**Done when**:

- [x] `sign_out_revokes_and_clears_store`, `server_401_signs_out_with_message`, `finish_stores_session_and_key` pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: talk to the wai account server`

---

### T14: Sync plan

**What**: `sync::Snapshot` (per item `changed_at`, `hash`) and pure `sync::plan(local, remote) -> Plan` (apply / upload / keep per item; later `changed_at` wins; equal hash = nothing).
**Where**: `crates/wai-account/src/plan.rs`
**Depends on**: None - starts once Phase 3 is done
**Reuses**: none
**Requirement**: SYNC-02, SYNC-11

**Done when**:

- [x] `newer_remote_items_apply`, `later_change_wins_per_item`, `equal_hash_does_nothing` pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: plan which synced items win`

---

### T15: Settings for sync

**What**: `settings_for_upload(text)` removes `terminal.shell`; `merge_downloaded(local, remote)` keeps local `terminal.shell`; an unparsable remote returns an error with "The synced settings could not be read.". `toml_edit` keeps layout.
**Where**: `crates/wai-account/src/settings.rs`
**Depends on**: T14
**Reuses**: `toml_edit` as in `crates/wai-settings/src/edit.rs`
**Requirement**: SYNC-05, EDGE-06

**Done when**:

- [x] `terminal_shell_neither_uploaded_nor_replaced`, `unparsable_download_keeps_local_with_message` pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: keep the computer's shell out of synced settings`

---

### T16: Gist client

**What**: `gist::Gists` trait + HTTP impl: find by description `wai-sync` (paged), create (`public: false`), patch files, delete; `401` → `Revoked`, `404` → `Missing`, `403/429`/network → `Retry`.
**Where**: `crates/wai-account/src/gist.rs`
**Depends on**: T15
**Reuses**: T9
**Requirement**: SYNC-01, EDGE-04, EDGE-05

**Done when**:

- [x] Request-shape and status-mapping tests against the local fake server pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: read and write the wai-sync gist`

---

### T17: Manifest `[sync]` and API 1.23

**What**: `[sync] files = [...]` in the manifest: relative paths only, no `..`, needs `api >= 1.23`; `API = "1.23"`; `docs/extensions.md` documents it.
**Where**: `crates/wai-ext/src/manifest.rs`
**Depends on**: T16
**Reuses**: existing manifest validation
**Requirement**: EXT-08

**Done when**:

- [x] `sync_files_need_api_1_23`, `sync_files_refuse_parent_and_absolute_paths` pass
- [x] Gate check passes: Run ext

**Tests**: unit
**Gate**: quick
**Commit**: `chore: let extensions declare synced files (API 1.23)`

---

### T18: Installed list with source and offers

**What**: `Record` gains optional `source` (index id or git URL) written at install; `wai-account::extensions::missing(synced, installed, indexes) -> Vec<Offer { id, installable }>`; the sync never installs or uninstalls.
**Where**: `crates/wai-ext/src/store.rs`
**Depends on**: T17
**Reuses**: `ExtStore`, `index.rs`
**Requirement**: SYNC-07, SYNC-09

**Done when**:

- [x] `record_source_round_trips` (Run ext) and `missing_extensions_listed`, `unknown_source_not_installable` (Run account) pass
- [x] Gate check passes: Run ext, Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: remember where an extension was installed from`

---

### T19: Extension data pack and unpack

**What**: `extdata::pack(ext, data_dir, declared, key)` (only declared files, > 512 KB skipped and named, sealed) and `unpack` (open, temp file + rename; failure keeps local files with "Could not read <ext> data from the sync."); data for an uninstalled id stays pending.
**Where**: `crates/wai-account/src/extdata.rs`
**Depends on**: T18
**Reuses**: T10
**Requirement**: EXT-01, EXT-02, EXT-03, EXT-05, EXT-06, EXT-07

**Done when**:

- [x] `packs_only_declared_files`, `undeclared_files_never_packed`, `packed_blob_is_ciphertext`, `file_over_512kb_skipped_and_named`, `bad_ciphertext_keeps_local_files_with_message`, `unpack_writes_declared_files` pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: pack extension data for sync`

---

### T20: Sync engine

**What**: `sync::Engine` over `Gists` + `Server` fakes: `on_open` (find/create gist, plan, apply, status Synced(at)), `on_local_change` (10 s debounce, hash vs `sync.json`, no echo), retry 30 s doubling to 5 min, statuses Offline / Pending / Revoked / Error, no request while signed out, pending extension data applied after install.
**Where**: `crates/wai-account/src/engine.rs`
**Depends on**: None - starts once Phase 4 is done
**Reuses**: T13-T19
**Requirement**: SYNC-01, SYNC-03, SYNC-04, SYNC-06, SYNC-09, SYNC-10, EXT-07, LOGIN-12, EDGE-01, EDGE-02, EDGE-03, EDGE-04, EDGE-05

**Done when**:

- [x] The engine tests named in `## Checks` (C12, C25, C27, C28, C30, C33, C42, C49-C53) pass
- [x] Gate check passes: Run account

**Tests**: unit
**Gate**: quick
**Commit**: `chore: run the settings sync`

---

### T21: Account view model and Settings > Account

**What**: `wai-account::view::account_view(&State) -> AccountView` (lines, buttons, dialog text) and `Section::Account` rendering it with palette roles; "Sign in with GitHub" opens the device page and copies the code; "Privacy" opens `/privacy`.
**Where**: `crates/wai/src/settings_view/account.rs`
**Depends on**: T20
**Reuses**: `settings_view.rs` rows, `open`, `docs/design-system.md`
**Requirement**: LOGIN-01, LOGIN-03, SYNC-10, DEL-01

**Done when**:

- [x] `signed_out_shows_sign_in_and_privacy`, `pending_shows_code_and_cancel`, `signed_in_shows_last_sync_time`, `signed_in_shows_delete_account` (Run account) and `account_section_sign_in_opens_device_page` (Run wai) pass
- [x] Gate check passes: Full

**Tests**: integration
**Gate**: full
**Commit**: `feat: sign in to wai with GitHub in Settings > Account`

---

### T22: Workspace wiring

**What**: The lock-holding wai starts the engine on open; `reload_settings` and extension install/uninstall notify it; downloaded extension data is written before extensions start.
**Where**: `crates/wai/src/workspace.rs`
**Depends on**: T21
**Reuses**: `watch_settings`, `instance.rs`, `ext_host.rs`
**Requirement**: SYNC-03, SYNC-04, SYNC-06, EXT-04, EDGE-07

**Done when**:

- [x] `account_sync_runs_before_extensions_start`, `account_sync_starts_only_with_the_instance_lock` pass
- [x] Gate check passes: Full

**Tests**: integration
**Gate**: full
**Commit**: `feat: sync settings and extensions between computers`

---

### T23: Delete account

**What**: "Delete account" opens the confirm dialog with DEL-02's text; Delete calls the server, then deletes the gist; gist failure shows DEL-04's message with a link to `https://gist.github.com/<login>`.
**Where**: `crates/wai-account/src/delete.rs`
**Depends on**: T22
**Reuses**: T13, T16, the Settings dialog
**Requirement**: DEL-02, DEL-03, DEL-04

**Done when**:

- [x] `delete_confirm_text`, `delete_removes_server_account_then_gist`, `gist_delete_failure_shows_manual_message` pass
- [x] Gate check passes: Full

**Tests**: unit
**Gate**: full
**Commit**: `feat: delete the wai account from Settings`

---

### T24: "From your other computers"

**What**: The Extensions page lists `missing` offers; Install runs the normal install with its consent dialog; a non-installable entry shows "Not in your extension indexes".
**Where**: `crates/wai/src/extensions_view.rs`
**Depends on**: T23
**Reuses**: install + consent flow in `extensions_view`
**Requirement**: SYNC-07, SYNC-08

**Done when**:

- [x] `account_other_computers_lists_missing`, `account_other_computers_install_opens_consent` pass
- [x] Gate check passes: Full

**Tests**: integration
**Gate**: full
**Commit**: `feat: offer the extensions installed on your other computers`

---

### T25: User guide and design-system notes

**What**: `docs/user-guide.md` section "Account and sync"; `docs/design-system.md` updated if T21/T24 added a reusable component or token.
**Where**: `docs/user-guide.md`
**Depends on**: T24
**Reuses**: -
**Requirement**: LOGIN-01

**Done when**:

- [x] Gate check passes: Build

**Tests**: none
**Gate**: build
**Commit**: `chore: document the wai account and sync`

---

## Checks

**C1** - Signed out, Settings > Account shows "Sign in with GitHub" and a "Privacy" link (LOGIN-01, AC 1)
Proof: run account | view::tests::signed_out_shows_sign_in_and_privacy ... ok

**C2** - Sign-in asks GitHub's device endpoint for scope `gist` only and returns `https://github.com/login/device` (LOGIN-02, AC 2)
Proof: run account | signin::tests::start_requests_gist_scope_and_returns_device_page ... ok

**C3** - Pending shows "Waiting for GitHub…", the device code and "Cancel" (LOGIN-03, AC 3)
Proof: run account | view::tests::pending_shows_code_and_cancel ... ok

**C4** - An authorized poll ends signed in with login and avatar (LOGIN-04, AC 4)
Proof: run account | signin::tests::authorized_poll_signs_in ... ok

**C5** - After 10 minutes pending, state is signed out with "Sign-in expired. Try again." (LOGIN-05, AC 5)
Proof: run account | signin::tests::pending_after_ten_minutes_expires_with_message ... ok

**C6** - Cancel returns to signed out and a later completion of that attempt is ignored (LOGIN-06, AC 6)
Proof: run account | signin::tests::cancel_ignores_later_completion ... ok

**C7** - Denied authorization shows "GitHub sign-in was cancelled." (LOGIN-07, AC 7)
Proof: run account | signin::tests::access_denied_shows_cancelled_message ... ok

**C8** - A stored session loads as signed in without starting a sign-in (LOGIN-08, AC 8)
Proof: run account | store::tests::stored_session_loads_signed_in ... ok

**C9** - Sign out revokes on the server, clears both tokens and leaves `settings.toml` unchanged (LOGIN-09, AC 9)
Proof: run wai | workspace::tests::account_sign_out_revokes_and_clears_both_tokens ... ok

**C10** - A server `401` signs out with "Your session ended. Sign in again." (LOGIN-10, AC 10)
Proof: run wai | workspace::tests::account_session_ended_signs_out_with_message ... ok

**C11** - No token appears in any file under the config folder after sign-in (LOGIN-11, AC 11)
Proof: run wai | workspace::tests::account_sign_in_writes_no_secret_under_config ... ok

**C12** - Signed out, the engine makes zero requests to the server or GitHub (LOGIN-12, AC 12)
Proof: run account | engine::tests::engine_signed_out_makes_no_requests ... ok

**C13** - A first sign-in creates an account holding only GitHub id, login, avatar URL and dates (SRV-01, AC 1)
Proof: run server | --- PASS: TestSessionCreatesAccountWithOnlyIdentity

**C14** - A second sign-in reuses the account, updates login/avatar and issues a new session (SRV-02, AC 2)
Proof: run server | --- PASS: TestSessionReusesAccountAndUpdatesProfile

**C15** - Sessions are stored only as SHA-256 hashes (SRV-03, AC 3)
Proof: run server | --- PASS: TestSessionStoredAsHash

**C16** - The database holds no GitHub token, e-mail or synced content (SRV-04, AC 4)
Proof: run server | --- PASS: TestNoGithubTokenOrEmailStored

**C17** - A valid request extends the session to 90 days from that request (SRV-05, AC 5)
Proof: run server | --- PASS: TestAuthenticatedRequestRenewsSession

**C18** - Missing, unknown or expired sessions get `401` (SRV-06, AC 6)
Proof: run server | --- PASS: TestMissingUnknownExpiredSessionIs401

**C19** - The 11th sign-in start from one address in a minute gets `429` (SRV-07, AC 7)
Proof: run server | --- PASS: TestSignInRateLimit

**C20** - The first key request creates a 32-byte key and later requests return the same one (SRV-08, AC 8)
Proof: run server | --- PASS: TestKeyCreatedOnceAndStable

**C21** - `/privacy` serves Portuguese and English (SRV-09, AC 9)
Proof: run server | --- PASS: TestPrivacyPageLanguages

**C22** - An account idle for 24 months is deleted with its key and sessions (SRV-10, AC 10)
Proof: run server | --- PASS: TestPurgeDeletesInactiveAccounts

**C23** - Logs hold no token, key or OAuth code after a full sign-in (SRV-11, AC 11)
Proof: run server | --- PASS: TestLogsHoldNoSecrets

**C24** - `/health` answers `200` and plain-HTTP requests are refused (SRV-12, AC 12)
Proof: run server | --- PASS: TestHealthAndHTTPSOnly

**C25** - With no wai gist, sign-in creates one secret gist with settings and the extensions list (SYNC-01, AC 1)
Proof: run account | engine::tests::first_sign_in_creates_gist_and_uploads ... ok

**C26** - Gist items newer than local ones are applied (SYNC-02, AC 2)
Proof: run account | plan::tests::newer_remote_items_apply ... ok

**C27** - A `settings.toml` change uploads 10 seconds after the last change (SYNC-03, AC 3)
Proof: run account | engine::tests::settings_change_uploads_after_debounce ... ok

**C28** - Opening wai applies newer items, then status is Synced (SYNC-04, AC 4)
Proof: run account | engine::tests::open_applies_newer_items_then_synced ... ok

**C29** - `terminal.shell` is neither uploaded nor replaced locally (SYNC-05, AC 5)
Proof: run account | settings::tests::terminal_shell_neither_uploaded_nor_replaced ... ok

**C30** - Installing or uninstalling an extension uploads the list within 10 seconds (SYNC-06, AC 6)
Proof: run account | engine::tests::extension_install_uploads_list ... ok

**C31** - The Extensions page shows "From your other computers" with each missing extension and "Install" (SYNC-07, AC 7)
Proof: run wai | extensions_view::tests::account_other_computers_lists_missing ... ok

**C32** - "Install" on an offer opens the normal consent dialog (SYNC-08, AC 8)
Proof: run wai | extensions_view::tests::account_other_computers_install_opens_consent ... ok

**C33** - A download never installs or uninstalls an extension (SYNC-09, AC 9)
Proof: run account | engine::tests::download_never_installs_or_uninstalls ... ok

**C34** - Signed in, the Account section shows the last successful sync time (SYNC-10, AC 10)
Proof: run account | view::tests::signed_in_shows_last_sync_time ... ok

**C35** - The item with the later change time wins (SYNC-11, AC 11)
Proof: run account | plan::tests::later_change_wins_per_item ... ok

**C36** - Only declared files are packed (EXT-01, AC 1)
Proof: run account | extdata::tests::packs_only_declared_files ... ok

**C37** - An undeclared file in the data folder is never packed (EXT-02, AC 2)
Proof: run account | extdata::tests::undeclared_files_never_packed ... ok

**C38** - The packed blob is AES-256-GCM ciphertext that opens only with the account key and the same extension id (EXT-03, AC 3)
Proof: run account | extdata::tests::packed_blob_is_ciphertext ... ok

**C39** - Downloaded extension data is written before that extension starts (EXT-04, AC 4)
Proof: run wai | workspace::tests::account_sync_runs_before_extensions_start ... ok

**C40** - A declared file over 512 KB is skipped and named in the sync status (EXT-05, AC 5)
Proof: run account | engine::tests::file_over_512kb_named_in_sync_status ... ok

**C41** - A failed decryption keeps local files and shows "Could not read <extension> data from the sync." (EXT-06, AC 6)
Proof: run account | extdata::tests::bad_ciphertext_keeps_local_files_with_message ... ok

**C42** - Data for an extension not installed applies after it is installed (EXT-07, AC 7)
Proof: run account | engine::tests::data_for_missing_extension_applies_after_install ... ok

**C43** - `[sync] files` is accepted only with `api >= 1.23` (EXT-08, AC 8)
Proof: run ext | sync_files_need_api_1_23 ... ok

**C44** - Signed in, the Account section offers "Delete account" (DEL-01, AC 1)
Proof: run account | view::tests::signed_in_shows_delete_account ... ok

**C45** - The confirm dialog shows DEL-02's text with "Delete" and "Cancel" (DEL-02, AC 2)
Proof: run account | delete::tests::delete_confirm_text ... ok

**C46** - Confirming deletes the server account, then the gist, then shows signed out (DEL-03, AC 3)
Proof: run account | delete::tests::delete_removes_server_account_then_gist ... ok

**C47** - A gist deletion failure after the server deletion shows DEL-04's message with the gists link (DEL-04, AC 4)
Proof: run account | delete::tests::gist_delete_failure_shows_manual_message ... ok

**C48** - Server unreachable: session kept, "Can't reach the wai server" shown (EDGE-01)
Proof: run account | engine::tests::server_unreachable_keeps_session_and_shows_offline ... ok

**C49** - A failed or rate-limited upload stays pending, shows "Sync pending" and retries up to every 5 minutes (EDGE-02)
Proof: run account | engine::tests::gist_failure_keeps_pending_and_backs_off ... ok

**C50** - A pending upload that succeeds shows "Synced" with the new time (EDGE-03)
Proof: run account | engine::tests::pending_success_shows_synced ... ok

**C51** - A gist `401` shows "GitHub access was revoked. Sign in again." and stops syncing (EDGE-04)
Proof: run account | engine::tests::gist_401_shows_revoked_and_stops ... ok

**C52** - A deleted gist is recreated on the next upload (EDGE-05)
Proof: run account | engine::tests::deleted_gist_recreated_on_upload ... ok

**C53** - An unparsable downloaded `settings.toml` keeps the local file and shows "The synced settings could not be read." (EDGE-06)
Proof: run account | settings::tests::unparsable_download_keeps_local_with_message ... ok

**C54** - Only the wai holding the instance lock starts the sync (EDGE-07)
Proof: run wai | workspace::tests::account_sync_starts_only_with_the_instance_lock ... ok

**C55** - A missing extension with no index entry and no git source shows "Not in your extension indexes" and no "Install" button (SYNC-12, AC 12)
Proof: run wai | extensions_view::tests::account_other_computers_not_installable_has_no_install ... ok

**C56** - The uploaded installed-extensions list holds git sources without user name or password (SYNC-13, AC 13)
Proof: run account | engine::tests::sync_uploads_git_sources_without_credentials ... ok

**C57** - A gist file marked `truncated` is read in full from its `raw_url` (EDGE-08)
Proof: run account | gist::tests::truncated_file_is_read_from_raw_url ... ok

---

## Handoff

The feature's live state, written as it happens - a compaction gives no warning.

**Settled mid-build:** commits - user: "Sim, commits locais (Recomendado)" (one local commit per task on feat/wai-login, no push); execution - user: "Sub-agentes por lote (Recomendado)" (4 batches: phases 1-2, 3, 4, 5)
**Dispatched:** batch 1 (phases 1-2, T1-T8) at HEAD 1511041 - returned (T8 6439b0d; actionlint not run locally, CI lint job runs it); batch 2 (phase 3, T9-T13) at HEAD 99ef6f5 - returned (T13 324cd2c); batch 3 (phase 4, T14-T19) at HEAD 324cd2c - returned (T17 6218c45, after T18-T19 because of the API 1.23 fix); batch 4 (phase 5, T20-T25) at HEAD 047eaf7 - returned (T25 ca9e7d4); Verifier at HEAD 410325f (proofs 57 pass) - returned FAIL, 8 findings; fix worker at HEAD 135870a - returned (closed at 4848f5d)
**Walked:** none

---

## Phase Execution Map

```
Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5

Phase 1:  T1 → T2 → T3 → T4
Phase 2:  T5 → T6 → T7 → T8
Phase 3:  T9 → T10 → T11 → T12 → T13
Phase 4:  T14 → T15 → T16 → T17 → T18 → T19
Phase 5:  T20 → T21 → T22 → T23 → T24 → T25
```

Execution is strictly sequential. 25 tasks pack into batches: Phases 1-2 (8), Phase 3 (5), Phase 4 (6), Phase 5 (6).
