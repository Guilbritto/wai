# wai-login verification

**Verdict**: FAIL
**Proofs**: `proofs.md` at 410325f
**Verifier**: independent sub-agent (author != verifier)

## Checks

| Check | Test | Holds |
| --- | --- | --- |
| C1 | `crates/wai-account/src/view.rs` `view::tests::signed_out_shows_sign_in_and_privacy` | yes - asserts the exact actions and labels "Sign in with GitHub" / "Privacy" |
| C2 | `crates/wai-account/src/signin.rs` `signin::tests::start_requests_gist_scope_and_returns_device_page` | yes - request body equals `{"client_id","scope":"gist"}` exactly; pending state holds `https://github.com/login/device` |
| C3 | `crates/wai-account/src/view.rs` `view::tests::pending_shows_code_and_cancel` | yes - title "Waiting for GitHub…", code, only `Cancel` |
| C4 | `crates/wai-account/src/signin.rs` `signin::tests::authorized_poll_signs_in` | yes - token parsed from GitHub's answer, state SignedIn with login and avatar |
| C5 | `crates/wai-account/src/signin.rs` `signin::tests::pending_after_ten_minutes_expires_with_message` | yes - 599 s still pending, 600 s expired with the exact message; late poll and GitHub expiry too |
| C6 | `crates/wai-account/src/signin.rs` `signin::tests::cancel_ignores_later_completion` | yes - stale token and finish ignored, also across a new attempt |
| C7 | `crates/wai-account/src/signin.rs` `signin::tests::access_denied_shows_cancelled_message` | yes - exact message |
| C8 | `crates/wai-account/src/store.rs` `store::tests::stored_session_loads_signed_in` | yes - load round-trips and is `None` without a session; `Account::new` derives SignedIn from it with no request |
| C9 | `crates/wai-account/src/api.rs` `api::tests::sign_out_revokes_and_clears_store` | no - tests `api::sign_out`, which the app never calls; `Account::sign_out` (`crates/wai/src/account.rs`) goes through `Backend::sign_out` + `Stored::clear` and has no test |
| C10 | `crates/wai-account/src/api.rs` `api::tests::server_401_signs_out_with_message` | no - tests `api::check`, unused by the app; the real path (engine `Status::SessionEnded` -> `Account::ran` -> `signed_out(SESSION_ENDED)`) is untested at the wai layer |
| C11 | `crates/wai-account/src/store.rs` `store::tests::tokens_never_written_under_config` | no - the scanned tempdir is never handed to the code under test (`api::finish` takes no path, and the app does not call it), so the test cannot fail; the key is not scanned either |
| C12 | `crates/wai-account/src/engine.rs` `engine::tests::engine_signed_out_makes_no_requests` | yes - zero gist and server calls, no `sync.json` |
| C13 | `services/wai-account/sessions_test.go` `TestSessionCreatesAccountWithOnlyIdentity` | yes - row values, null key, one row; e-mail/name in GitHub's answer not kept (columns pinned by `TestStoreHasNoTokenOrEmailColumn`) |
| C14 | `services/wai-account/sessions_test.go` `TestSessionReusesAccountAndUpdatesProfile` | yes - same id, new login/avatar, 1 account, 2 sessions |
| C15 | `services/wai-account/sessions_test.go` `TestSessionStoredAsHash` | yes - stored bytes equal SHA-256 of the token |
| C16 | `services/wai-account/sessions_test.go` `TestNoGithubTokenOrEmailStored` | yes - only two tables; full row dump free of token, e-mail and session |
| C17 | `services/wai-account/auth_test.go` `TestAuthenticatedRequestRenewsSession` | yes - `expires_at` equals request + 90 days; valid past the first expiry |
| C18 | `services/wai-account/auth_test.go` `TestMissingUnknownExpiredSessionIs401` | yes - three routes x missing/unknown/malformed/expired |
| C19 | `services/wai-account/sessions_test.go` `TestSignInRateLimit` | yes - 10 pass, 11th 429, other address free, 59 s still 429, 60 s free, forged first hop ignored |
| C20 | `services/wai-account/auth_test.go` `TestKeyCreatedOnceAndStable` | yes - 32 bytes, stable, same across sessions |
| C21 | `services/wai-account/privacy_test.go` `TestPrivacyPageLanguages` | yes - pt-BR and en by header and `?lang=`, content checked |
| C22 | `services/wai-account/account_test.go` `TestPurgeDeletesInactiveAccounts` | yes - idle account and its sessions gone, active one kept (boundary only 24 months + 1 day; verifier example at 24 months -/+ 1 s also holds) |
| C23 | `services/wai-account/privacy_test.go` `TestLogsHoldNoSecrets` | yes - GitHub tokens, session, key, OAuth code and query absent from the logs |
| C24 | `services/wai-account/main_test.go` `TestHealthAndHTTPSOnly` | yes - `/health` 200 over plain HTTP, no/`http` proto 403, `https` passes |
| C25 | `crates/wai-account/src/engine.rs` `engine::tests::first_sign_in_creates_gist_and_uploads` | no - holds "one gist with settings and list" but not "secret": the fake records no `public` flag (it is asserted only in `gist::tests`, not the proof's test) |
| C26 | `crates/wai-account/src/plan.rs` `plan::tests::newer_remote_items_apply` | yes - each newer remote item is `Apply` |
| C27 | `crates/wai-account/src/engine.rs` `engine::tests::settings_change_uploads_after_debounce` | yes - nothing at 9 s after the last change, upload at 10 s, restart on a second change |
| C28 | `crates/wai-account/src/engine.rs` `engine::tests::open_applies_newer_items_then_synced` | yes - settings and ext data written, status Synced, no echo upload |
| C29 | `crates/wai-account/src/settings.rs` `settings::tests::terminal_shell_neither_uploaded_nor_replaced` | yes - upload strips it, download keeps local, absent table, no local shell; verifier examples (dotted key, inline table) also hold |
| C30 | `crates/wai-account/src/engine.rs` `engine::tests::extension_install_uploads_list` | yes - install and uninstall each upload the list 10 s later |
| C31 | `crates/wai/src/extensions_view.rs` `extensions_view::tests::account_other_computers_lists_missing` | yes - section and offers rendered; see finding on offers without "Install" |
| C32 | `crates/wai/src/extensions_view.rs` `extensions_view::tests::account_other_computers_install_opens_consent` | yes - consent dialog, nothing installed before consent |
| C33 | `crates/wai-account/src/engine.rs` `engine::tests::download_never_installs_or_uninstalls` | yes - installed list and extensions folder unchanged |
| C34 | `crates/wai-account/src/view.rs` `view::tests::signed_in_shows_last_sync_time` | yes - "Last synced <time>" with the report's time |
| C35 | `crates/wai-account/src/plan.rs` `plan::tests::later_change_wins_per_item` | yes - per item, both directions |
| C36 | `crates/wai-account/src/extdata.rs` `extdata::tests::packs_only_declared_files` | yes - exact carried set |
| C37 | `crates/wai-account/src/extdata.rs` `extdata::tests::undeclared_files_never_packed` | yes - undeclared file absent from the plain text |
| C38 | `crates/wai-account/src/extdata.rs` `extdata::tests::packed_blob_is_ciphertext` | yes - no plain content or names, nonce+tag length, wrong key / wrong id refused |
| C39 | `crates/wai/src/workspace.rs` `workspace::tests::account_sync_runs_before_extensions_start` | yes - extension with synced data not enabled until its file is written |
| C40 | `crates/wai-account/src/extdata.rs` `extdata::tests::file_over_512kb_skipped_and_named` | no - asserts `Packed::skipped`, which the engine discards; the note the Account section shows comes from `engine::ext_files` ("... is over 512 KB and was not synced.") and no test asserts it |
| C41 | `crates/wai-account/src/extdata.rs` `extdata::tests::bad_ciphertext_keeps_local_files_with_message` | yes - five bad blobs, exact message, local file and folder unchanged |
| C42 | `crates/wai-account/src/engine.rs` `engine::tests::data_for_missing_extension_applies_after_install` | yes - kept in the gist, written after install |
| C43 | `crates/wai-ext/tests/manifest.rs` `sync_files_need_api_1_23` | yes - 1.23 accepted, none/1.0/1.20/1.22 refused |
| C44 | `crates/wai-account/src/view.rs` `view::tests::signed_in_shows_delete_account` | yes |
| C45 | `crates/wai-account/src/delete.rs` `delete::tests::delete_confirm_text` | yes - exact text and buttons |
| C46 | `crates/wai-account/src/delete.rs` `delete::tests::delete_removes_server_account_then_gist` | yes - server failure leaves GitHub untouched, which pins the order |
| C47 | `crates/wai-account/src/delete.rs` `delete::tests::gist_delete_failure_shows_manual_message` | yes - exact text and gists link for find and delete failures |
| C48 | `crates/wai-account/src/engine.rs` `engine::tests::server_unreachable_keeps_session_and_shows_offline` | yes |
| C49 | `crates/wai-account/src/engine.rs` `engine::tests::gist_failure_keeps_pending_and_backs_off` | yes - 30/60/120/240/300/300 s, change not lost |
| C50 | `crates/wai-account/src/engine.rs` `engine::tests::pending_success_shows_synced` | yes |
| C51 | `crates/wai-account/src/engine.rs` `engine::tests::gist_401_shows_revoked_and_stops` | yes - no call after the 401 |
| C52 | `crates/wai-account/src/engine.rs` `engine::tests::deleted_gist_recreated_on_upload` | yes |
| C53 | `crates/wai-account/src/settings.rs` `settings::tests::unparsable_download_keeps_local_with_message` | yes - local bytes unchanged, no temp left |
| C54 | `crates/wai/src/workspace.rs` `workspace::tests::account_sync_starts_only_with_the_instance_lock` | yes - non-owner makes no call; `main.rs` passes `_instance.is_some()` |
| C55 | `crates/wai/src/extensions_view.rs` `extensions_view::tests::account_other_computers_not_installable_has_no_install` | yes - round 2, judged by the orchestrator (not the author): an index-sourced id absent from the indexes and a folder install each render "Not in your extension indexes" with no Install element, and a git source keeps Install |
| C56 | `crates/wai-account/src/engine.rs` `engine::tests::sync_uploads_git_sources_without_credentials` | yes - round 2: user:password and token-only https URLs come out bare, the uploaded list equals the exact expected JSON, ssh and plain URLs untouched, local record unchanged |
| C57 | `crates/wai-account/src/gist.rs` `gist::tests::truncated_file_is_read_from_raw_url` | yes - round 2: a 1 MB+300 B file served truncated is returned whole from `raw_url`, an untruncated file is not refetched (request list asserted) |

## Findings

| Finding | Evidence | Fix | Closed |
| --- | --- | --- | --- |
| Extension data over 1 MB per extension cannot be downloaded: GitHub's gist API returns at most 1 MB of each file's content (`truncated: true`), and all of an extension's declared files go into one `ext.<id>.bin`; the 512 KB check is per file, so two files under 512 KB already exceed it, and the other computer gets "Could not read <ext> data from the sync." | Verifier example: `pack` of two 400 KB declared files gives a 1,456,444-byte blob (one 512 KB file gives 932,136). `gist.rs` `FullFile` ignores `truncated`/`raw_url` | Cap the packed blob (e.g. skip files once the blob would pass ~1 MB and name them in the status), or fetch `raw_url` when `truncated`; add a test with two files that together pass the limit | 8c7fddd - C57 |
| A git install URL with credentials leaks in plain text to the gist | `wai-ext/src/store.rs` `recorded()` keeps `Source::Git { url }` verbatim; `check_git_source` accepts `https://user:token@host/...`; `engine::scan` puts it in `extensions.json`, uploaded unencrypted - against the goal "No synced secret is readable from the gist alone" | Strip userinfo (and query) from the URL before recording or before upload; test that `https://u:t@host/x` reaches the gist as `https://host/x` | dfc4246 - C56 |
| C9's test holds a function the app does not call: the app's sign-out (revoke + clear both tokens) has no test | `api::sign_out` is used only in tests; `crates/wai/src/account.rs` `Account::sign_out` calls `Backend::sign_out` and `signed_out` -> `Stored::clear` | Prove C9 at the wai layer (GPUI test: Sign out -> backend got `sign_out(session)`, store empty, settings file unchanged), or route the app through `api::sign_out` | 7019aed - C9 |
| C10's test holds `api::check`, unused by the app; the 401 -> "Your session ended. Sign in again." path in the app is untested | `api::check` has no caller outside tests; the app path is engine `Status::SessionEnded` -> `Account::ran` -> `signed_out(Some(SESSION_ENDED))` | Test `Account` with a backend whose `sessions().me` answers 401: signed-out state with the message, store cleared | 7019aed - C10 |
| C11's test cannot fail: the folder it scans is never given to the code under test | `store::tests::tokens_never_written_under_config` writes `settings.toml` to a tempdir, then calls `api::finish` (no path; not used by the app) and scans the tempdir | Drive a full sign-in and a sync (engine with that config dir, `Account` in a GPUI test) and scan the config dir for session, GitHub token and key | 7019aed - C11 |
| C40 does not prove "named in the Account section's sync status" | Test asserts `Packed::skipped`; `engine::upload_content` drops it and the status note comes from `engine::ext_files`, untested ("over 512 KB" appears in no test) | Engine test: declared file of 512 KB + 1 -> `report().notes` contains its name; keep the 512 KB exact case | 3b8b121 - C40 |
| C25 does not assert the gist is secret | Proof test uses `FakeGists`, which keeps no `public` flag; `public: false` is checked only in `gist::tests` | Assert `public: false` in C25's test (or point C25's proof at the gist test that does) | e75db78 - C25 |
| SYNC-07 says each missing extension gets an "Install" button; the build shows extensions not in this computer's indexes (and folder installs) with "Not in your extension indexes" and no button | `extensions_view::tests::account_other_computers_lists_missing` asserts `!has(("ext-offer-install", 1))` for `from-folder` | Record the behaviour in the spec as an approved departure (new requirement) or show a disabled "Install" with the reason | 2533cf9 - C55 |
