# wai-login (delivery 1: GitHub account + settings sync) Specification

**Approved**: 2026-12-12 - user: "pode seguir"

## Problem Statement

wai has no notion of who is using it. Every computer is set up by hand, and features that need to tie several computers or people together (remote control, wai-office, token sharing) have no identity to build on. Delivery 1 adds an optional GitHub account, held by a DGA-run Go server, and uses it for the first consumer: wai's settings, installed extensions and extension data follow the user to every computer they sign in on.

## Goals

- [ ] A user signs in with GitHub from wai in under 1 minute and sees their account in Settings > Account.
- [ ] After signing in on a second computer, that computer has the first one's settings and the list of its extensions within 10 seconds of opening.
- [ ] No synced secret is readable from the gist alone, and the server stores no GitHub token, e-mail or synced content.
- [ ] wai without an account works exactly as today.

## Out of Scope

| Feature | Reason |
| ------- | ------ |
| Remote control, wai-office, token sharing on top of the account | Their own specs (context.md, Deferred Ideas) |
| Google, e-mail or password sign-in | User picked GitHub only |
| Syncing prompt templates | Not picked (context.md, What is synced) |
| Syncing app state (open project, sessions, layout, approvals) | Not picked; it belongs to one computer |
| Merging two computers' changes to the same item | Most recent change wins (context.md, Sync mode) |
| Live sync while wai stays open on the other computer | Download happens when wai opens (context.md, Sync mode) |
| Uninstalling an extension because another computer removed it | The list only adds; removing stays a local act (assumption) |
| Teams, organisations, sharing settings between people | Not asked |
| Hosting/operating the VPS beyond a Coolify deploy description | Deploy is a separate go-ahead |

---

## Assumptions & Open Questions

| Assumption / decision | Chosen default | Rationale | Confirmed? |
| --------------------- | -------------- | --------- | ---------- |
| Sign-in method | GitHub OAuth | User picked "GitHub OAuth (Recomendado)" | y |
| Server | A Go server run by DGA on the VPS (Coolify) ships in delivery 1 | User picked "Com servidor Go já agora" | y |
| Storage | A secret gist in the user's GitHub account; OAuth scope `gist` | User picked "Gist secreto (Recomendado)" | y |
| Sync mode | Automatic: upload on change, download when wai opens; most recent change wins | User picked "Automática (Recomendado)" | y |
| What syncs | `settings.toml`, the installed-extensions list, extension data the extension declares | User picked those three; "Extensão declara no manifest (Recomendado)" | y |
| Encryption key | The server keeps one random 256-bit key per user; wai encrypts extension data locally before upload (AES-256-GCM) | User picked "Servidor guarda a chave (Recomendado)" | y |
| Who signs in | Any GitHub account | User picked "Qualquer conta GitHub (Recomendado)" | y |
| Login required? | Optional | User picked "Login opcional (Recomendado)" | y |
| What the server keeps | GitHub numeric id, login, avatar URL, created/last-seen dates, the user's key, SHA-256 hashes of wai session tokens. No e-mail, no GitHub token, no synced content | Data minimisation keeps the LGPD footprint to what the account needs | y - approved with the spec |
| GitHub token | GitHub device flow from wai (user picked "Device flow (Recomendado)" at design, 2026-12-12); wai sends the token once to the server, which checks it belongs to the wai OAuth app and discards it; wai keeps it in the OS credential store (Keychain / Windows Credential Manager) | The gist is written from the user's computer; the server never holds gist access | y - approved with the spec |
| wai session lifetime | 90 days, renewed by each authenticated request | Long enough that a daily user never signs in again; a lost computer expires | y - approved with the spec |
| UI language | Settings section "Account", strings in English | wai's UI is English today (`settings_view.rs`) | y - approved with the spec |
| What "most recent" compares | Each item (settings file, extensions list, each extension's data) carries the time it changed; the newer one wins per item | Item-level keeps one computer's theme change from overwriting another's extension data | y - approved with the spec |
| Settings that belong to one computer | `terminal.shell` is not synced | A shell path from macOS breaks Windows and vice versa | y - approved with the spec |
| Extensions on the other computer | Missing ones are offered, never installed silently; installing goes through the normal consent dialog | Installing runs code; consent stays with the user | y - approved with the spec |
| Extension data limits | Declared files up to 512 KB per extension; larger ones are skipped and named in the sync status | Keeps the gist under GitHub's per-file limits | y - approved with the spec |
| Manifest field | Extensions declare synced files in a new manifest field, extension API 1.23 | The API is 1.22 on development (`crates/wai-ext/src/manifest.rs`); first read as 1.19 on an older branch | y - approved with the spec |
| Deleting the account | Deletes the server record, key and sessions, then the gist; local files stay | LGPD right to deletion; without the key the encrypted gist is useless anyway | y - approved with the spec |
| Inactive accounts | Server deletes accounts with no request for 24 months | LGPD retention: keep data no longer than needed | y - approved with the spec |
| Privacy notice | The server serves a privacy page; Settings > Account links it before sign-in | Required once the server keeps personal data | y - approved with the spec |
| Server address | Configurable at build/run time; the domain is chosen at deploy | Not a product behaviour | y - approved with the spec |

**Open questions:** none - all resolved or logged above.

---

## User Stories

### P1: Sign in and out with GitHub ⭐ MVP

**User Story**: As a wai user, I want to sign in with my GitHub account so that wai knows who I am on every computer.

**Why P1**: Everything else in this and the following specs hangs on the account.

**Acceptance Criteria**:

1. WHILE no account is signed in the Settings > Account section SHALL show a "Sign in with GitHub" button and a "Privacy" link to the server's privacy page.
2. WHEN the user uses "Sign in with GitHub" THEN wai SHALL open the system browser on GitHub's device authorization page (`https://github.com/login/device`) for the wai OAuth app asking only the `gist` scope.
3. WHILE the browser sign-in is pending the Account section SHALL show "Waiting for GitHub…", the device code GitHub asks for, and a "Cancel" button.
4. WHEN the user authorizes wai on GitHub THEN the Account section SHALL show the GitHub avatar and login within 5 seconds.
5. IF the browser sign-in is not completed within 10 minutes THEN wai SHALL return the Account section to the signed-out state with "Sign-in expired. Try again."
6. WHEN the user uses "Cancel" while sign-in is pending THEN wai SHALL return to the signed-out state and ignore a later completion of that attempt.
7. IF the user denies authorization on GitHub THEN wai SHALL show "GitHub sign-in was cancelled." in the signed-out state.
8. WHEN wai starts with a stored session THEN wai SHALL show the account as signed in without opening the browser.
9. WHEN the user uses "Sign out" THEN wai SHALL revoke the session on the server, delete the session and GitHub tokens from the OS credential store, and show the signed-out state; local settings files SHALL stay as they are.
10. IF the server answers that the session is invalid or expired THEN wai SHALL show the signed-out state with "Your session ended. Sign in again."
11. The wai client SHALL keep the session token and the GitHub token only in the OS credential store, never in a file under the config folder.
12. WHILE no account is signed in wai SHALL make no request to the account server or to GitHub's gist API.

**Independent Test**: Sign in from Settings > Account, restart wai, see the account still there, sign out, see the signed-out state.

---

### P1: Account server ⭐ MVP

**User Story**: As DGA, I want a small Go server that holds accounts so that wai has one identity across computers and later features.

**Why P1**: Sign-in and the encryption key both live there.

**Acceptance Criteria**:

1. WHEN a GitHub user completes OAuth for the first time THEN the server SHALL create an account holding only the GitHub numeric id, login, avatar URL, creation date and last-seen date.
2. WHEN an existing GitHub user completes OAuth THEN the server SHALL reuse their account, update login and avatar URL, and issue a new wai session.
3. The server SHALL store each wai session token only as a SHA-256 hash.
4. The server SHALL NOT store the GitHub access token, the user's e-mail, or any synced content.
5. WHEN a request carries a valid session THEN the server SHALL extend that session to 90 days from the request.
6. IF a request carries a missing, unknown or expired session THEN the server SHALL answer `401`.
7. IF one address makes more than 10 sign-in starts in one minute THEN the server SHALL answer `429` until the minute ends.
8. WHEN an account makes its first key request THEN the server SHALL create a random 256-bit key for it and return the same key on every later request.
9. The server SHALL serve the privacy page in Portuguese and English at `/privacy`.
10. WHEN an account has made no request for 24 months THEN the server SHALL delete it with its key and sessions.
11. The server SHALL NOT write tokens, keys or OAuth codes to its logs.
12. The server SHALL accept requests only over HTTPS behind the deploy's proxy, and SHALL answer `/health` with `200` for Coolify.

**Independent Test**: Run the server locally with a GitHub OAuth app, sign in twice from wai, and see one account row with hashed sessions and no token or e-mail.

---

### P1: Settings follow the user ⭐ MVP

**User Story**: As a signed-in user, I want my settings and installed extensions to reach my other computers so that I set wai up once.

**Why P1**: The consumer that proves the account end to end (user picked "Login + sincronizar configs").

**Acceptance Criteria**:

1. WHEN the user signs in and no wai gist exists in their account THEN wai SHALL create one secret gist and upload the current settings and installed-extensions list.
2. WHEN the user signs in and a wai gist exists THEN wai SHALL apply each item from the gist that is newer than the local one.
3. WHEN `settings.toml` changes while signed in THEN wai SHALL upload it within 10 seconds of the last change.
4. WHEN wai opens while signed in THEN wai SHALL download the gist and apply each newer item before showing the Account section as "Synced".
5. The sync SHALL leave `terminal.shell` of the local `settings.toml` untouched and SHALL NOT upload it.
6. WHEN the user installs or uninstalls an extension while signed in THEN wai SHALL upload the installed-extensions list within 10 seconds.
7. WHEN a download lists extensions not installed on this computer THEN the Extensions page SHALL show "From your other computers" with each missing extension and an "Install" button.
8. WHEN the user uses "Install" on a listed extension THEN wai SHALL run the normal install with its consent dialog.
9. The sync SHALL NOT install or uninstall an extension without the user acting.
10. WHILE signed in the Account section SHALL show the time of the last successful sync.
11. IF the same item changed on two computers THEN wai SHALL keep the one with the later change time and replace the other.
12. IF a missing extension is in none of this computer's extension indexes and has no git source THEN the "From your other computers" list SHALL show it with "Not in your extension indexes" and no "Install" button.  <!-- added 2026-12-13 after verification finding 8; design.md Risks row on `Record` source -->
13. The sync SHALL remove any user name or password from a git source URL before uploading the installed-extensions list.  <!-- added 2026-12-13 after verification finding 2; Goal: no synced secret readable from the gist -->

**Independent Test**: Sign in on computer A, change the theme, sign in on computer B, open wai, and see A's theme and A's extensions offered on B.

---

### P2: Extension data follows the user, encrypted

**User Story**: As a signed-in user, I want the data my extensions choose to share to reach my other computers without anyone reading it from the gist.

**Why P2**: The user picked it, and it needs the manifest field and encryption on top of P1.

**Acceptance Criteria**:

1. WHERE an extension's manifest declares synced files THEN wai SHALL upload only those files from its data folder.
2. The wai client SHALL NOT upload any file from an extension's data folder that the manifest does not declare.
3. The wai client SHALL encrypt each extension's synced files with the account key using AES-256-GCM before upload.
4. WHEN a download carries newer data for an installed extension THEN wai SHALL decrypt it and write the declared files into that extension's data folder before starting the extension.
5. IF a declared file is larger than 512 KB THEN wai SHALL skip it and name it in the Account section's sync status.
6. IF decryption of an item fails THEN wai SHALL leave the local files untouched and show "Could not read <extension> data from the sync." in the Account section.
7. WHEN a download carries data for an extension not installed here THEN wai SHALL keep it in the gist and apply it after the user installs that extension.
8. The extension manifest SHALL accept the synced-files field from extension API 1.23, and `docs/extensions.md` SHALL describe it.

**Independent Test**: An extension declares `config.json`; change it on A, open wai on B, and see the same `config.json` on B while the gist shows only ciphertext.

---

### P2: Delete my account

**User Story**: As a user, I want to delete my account and what it stored so that no data stays with DGA.

**Why P2**: LGPD right to deletion; sign-in works without it but opening to any GitHub account needs it before launch.

**Acceptance Criteria**:

1. WHILE signed in the Account section SHALL show "Delete account".
2. WHEN the user uses "Delete account" THEN wai SHALL ask "Delete your wai account? This removes it from the wai server and deletes your synced settings from GitHub. Files on this computer stay." with "Delete" and "Cancel".
3. WHEN the user confirms deletion THEN the server SHALL delete the account, its key and all its sessions, and wai SHALL delete the wai gist and show the signed-out state.
4. IF the gist deletion fails after the server deletion THEN wai SHALL show "Your account was deleted, but the synced copy on GitHub could not be removed. Delete the gist named wai-sync on GitHub." with a link to the user's gists.

**Independent Test**: Delete the account from Settings, see no row on the server and no wai gist on GitHub.

---

## Edge Cases

Numbered EDGE-01 to EDGE-08 in order.

- IF the account server cannot be reached THEN wai SHALL keep working, keep the stored session, and show "Can't reach the wai server" in the Account section.
- IF GitHub's gist API fails or rate-limits an upload THEN wai SHALL keep the change pending and retry with backoff up to every 5 minutes, showing "Sync pending" in the Account section.
- WHEN a pending upload succeeds THEN the Account section SHALL show "Synced" with the new time.
- IF the GitHub token is revoked on GitHub THEN wai SHALL show "GitHub access was revoked. Sign in again." and stop syncing.
- IF the user deletes the wai gist on GitHub while signed in THEN wai SHALL create a new one on the next upload.
- IF a downloaded `settings.toml` does not parse THEN wai SHALL keep the local file and show "The synced settings could not be read." in the Account section.
- WHEN two wai windows of the same install run at once THEN only one SHALL upload a change (one sync owner per install).
- IF GitHub returns a gist file marked `truncated` THEN wai SHALL read its full content from the file's `raw_url` before applying it.  <!-- added 2026-12-13 after verification finding 1 -->

---

## Implicit-requirement sweep

| Dimension | Covered by |
| --------- | ---------- |
| Input validation & bounds | SRV-07, EXT-05, settings parse edge case |
| Failure / partial-failure | Edge cases (server, GitHub, revoked token), DEL-04 |
| Idempotency / retry | SYNC-01 (one gist), retry edge case, SRV-02 |
| Auth boundaries & rate limits | SRV-06, SRV-07, LOGIN-11, LOGIN-12 |
| Concurrency / ordering | SYNC-11, one sync owner per install |
| Data lifecycle / expiry | SRV-05, SRV-10, DEL-03, LOGIN-05 |
| Observability | SRV-11, SRV-12; sync status in the Account section |
| External-dependency failure | Edge cases for server and GitHub |
| State-transition integrity | LOGIN-03 to LOGIN-10 (signed out → pending → signed in → signed out) |

---

## Requirement Traceability

| Requirement ID | Story | Phase | Status |
| -------------- | ----- | ----- | ------ |
| LOGIN-01 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-02 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-03 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-04 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-05 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-06 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-07 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-08 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-09 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-10 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-11 | P1: Sign in and out with GitHub | Design | Pending |
| LOGIN-12 | P1: Sign in and out with GitHub | Design | Pending |
| SRV-01 | P1: Account server | Design | Pending |
| SRV-02 | P1: Account server | Design | Pending |
| SRV-03 | P1: Account server | Design | Pending |
| SRV-04 | P1: Account server | Design | Pending |
| SRV-05 | P1: Account server | Design | Pending |
| SRV-06 | P1: Account server | Design | Pending |
| SRV-07 | P1: Account server | Design | Pending |
| SRV-08 | P1: Account server | Design | Pending |
| SRV-09 | P1: Account server | Design | Pending |
| SRV-10 | P1: Account server | Design | Pending |
| SRV-11 | P1: Account server | Design | Pending |
| SRV-12 | P1: Account server | Design | Pending |
| SYNC-01 | P1: Settings follow the user | Design | Pending |
| SYNC-02 | P1: Settings follow the user | Design | Pending |
| SYNC-03 | P1: Settings follow the user | Design | Pending |
| SYNC-04 | P1: Settings follow the user | Design | Pending |
| SYNC-05 | P1: Settings follow the user | Design | Pending |
| SYNC-06 | P1: Settings follow the user | Design | Pending |
| SYNC-07 | P1: Settings follow the user | Design | Pending |
| SYNC-08 | P1: Settings follow the user | Design | Pending |
| SYNC-09 | P1: Settings follow the user | Design | Pending |
| SYNC-10 | P1: Settings follow the user | Design | Pending |
| SYNC-11 | P1: Settings follow the user | Design | Pending |
| EXT-01 | P2: Extension data, encrypted | Design | Pending |
| EXT-02 | P2: Extension data, encrypted | Design | Pending |
| EXT-03 | P2: Extension data, encrypted | Design | Pending |
| EXT-04 | P2: Extension data, encrypted | Design | Pending |
| EXT-05 | P2: Extension data, encrypted | Design | Pending |
| EXT-06 | P2: Extension data, encrypted | Design | Pending |
| EXT-07 | P2: Extension data, encrypted | Design | Pending |
| EXT-08 | P2: Extension data, encrypted | Design | Pending |
| DEL-01 | P2: Delete my account | Design | Pending |
| DEL-02 | P2: Delete my account | Design | Pending |
| DEL-03 | P2: Delete my account | Design | Pending |
| DEL-04 | P2: Delete my account | Design | Pending |
| EDGE-01 | Edge Cases | Design | Pending |
| EDGE-02 | Edge Cases | Design | Pending |
| EDGE-03 | Edge Cases | Design | Pending |
| EDGE-04 | Edge Cases | Design | Pending |
| EDGE-05 | Edge Cases | Design | Pending |
| EDGE-06 | Edge Cases | Design | Pending |
| EDGE-07 | Edge Cases | Design | Pending |
| SYNC-12 | P1: Settings follow the user | Tasks | Pending |
| SYNC-13 | P1: Settings follow the user | Tasks | Pending |
| EDGE-08 | Edge Cases | Tasks | Pending |

**Coverage:** 57 total, 0 mapped to tasks.

---

## Sources

- `.specs/features/wai-login/context.md` - every product decision, with the user's words
- `crates/wai-settings/src/lib.rs` - what `settings.toml` holds
- `docs/extensions.md` - extension data folder and API version

---

## Success Criteria

- [ ] A second computer has the first one's settings within 10 seconds of opening wai after sign-in.
- [ ] The server database holds no GitHub token, e-mail or synced content.
- [ ] The gist alone reveals no extension data.
