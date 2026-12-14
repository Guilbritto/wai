# wai-account

The wai account server. It holds accounts, wai sessions and one sync key per account, and checks
that a GitHub token was issued to wai's OAuth App. It never stores the GitHub token, the user's
e-mail or any synced content: settings and extension data live in a secret gist in the user's own
GitHub account (written by wai, not by this server).

| Route | What it does |
| ----- | ------------ |
| `POST /v1/sessions` `{github_token}` | Checks the token with GitHub, creates or updates the account, returns `201 {session, account}`. `401` for a token of another app, `429` past 10 sign-ins per minute per address |
| `GET /v1/me` | The account (renews the session to 90 days) |
| `GET /v1/key` | `{key}`: the account's 256-bit key, base64, created on the first call |
| `DELETE /v1/sessions/current` | Sign out (`204`) |
| `DELETE /v1/account` | Deletes the account, its key and all its sessions (`204`) |
| `GET /privacy` | Privacy notice, pt-BR or English (`?lang=pt|en`, else `Accept-Language`) |
| `GET /health` | `200`, for Coolify's health check |

Authenticated routes take `Authorization: Bearer <session>`. Every route but `/health` requires
`X-Forwarded-Proto: https` (set by Coolify's proxy); a plain-HTTP request gets `403`. Once a day the
server deletes accounts with no request for 24 months and expired sessions.

## Environment

| Variable | Required | Meaning |
| -------- | -------- | ------- |
| `DATABASE_URL` | yes | Postgres connection string. The tables are created at start |
| `GITHUB_CLIENT_ID` | yes | The OAuth App's client id |
| `GITHUB_CLIENT_SECRET` | yes | The OAuth App's client secret (used only for the token check) |
| `PUBLIC_URL` | yes | The server's public address, e.g. `https://account.example.com` |
| `GITHUB_API_URL` | no | Default `https://api.github.com` |
| `PORT` | no | Default `8080` |
| `DEV` | no | `1` accepts plain HTTP, for a local run without the proxy |

The log has one line per request (method, path, status, duration): never headers, bodies or query
strings.

## GitHub OAuth App

1. GitHub > Settings > Developer settings > OAuth Apps > New OAuth App (under the DGA organization).
2. Homepage URL: `PUBLIC_URL`. Callback URL: `PUBLIC_URL` (the device flow does not use it, GitHub
   requires one).
3. Tick **Enable Device Flow**.
4. Generate a client secret. Put the client id and secret in Coolify (`GITHUB_CLIENT_ID`,
   `GITHUB_CLIENT_SECRET`); the client id is also wai's build constant `WAI_GITHUB_CLIENT_ID`.

wai asks for the scope `gist` only, so it can read and write the user's `wai-sync` gist.

## Deploy on Coolify

1. Create a Postgres 17 resource. Copy its internal connection string into `DATABASE_URL`.
2. Create an application from this repository: build pack Dockerfile, base directory
   `services/wai-account`, branch `main`, port `8080`.
3. Set the environment variables above and the domain (HTTPS on). The proxy sets
   `X-Forwarded-Proto` and appends the caller's address to `X-Forwarded-For`, which the sign-in
   rate limit reads (last hop).
4. Health check path: `/health`.

Server commits are `chore:`: they never bump wai's version.

## Tests

```sh
docker run -d --name wai-account-pg -e POSTGRES_PASSWORD=test -p 54329:5432 postgres:17
WAI_ACCOUNT_TEST_DSN='postgres://postgres:test@localhost:54329/postgres?sslmode=disable' go test ./...
```

Without `WAI_ACCOUNT_TEST_DSN` the Postgres tests skip. GitHub is always a local fake.
