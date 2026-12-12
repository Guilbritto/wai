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

## Handoff
