# <img src="icon.png" width="32"> Navegador

Gives agents a browser: Playwright's MCP server, started with npx

![The Navegador extension's Features tab in Settings > Extensions, listing the playwright MCP server](docs/features.png)

> **Superseded on macOS.** wai's own browser gives each session its own Chromium in a pane beside it, driven by the session's agent. A wai built with it skips this extension's server. The extension still serves builds without it, such as Windows.

## What it does

Gives your agents a browser. This extension has no code: its manifest contributes [Playwright's MCP server](https://github.com/microsoft/playwright-mcp) to every session wai starts:

```toml
[[contributes.mcp_servers]]
name = "playwright"
command = "npx"
args = ["--prefix=/", "-y", "@playwright/mcp@0.0.84"]
```

### Pinned version

The version is pinned, so an update is a deliberate edit of `wai-extension.toml` (check the latest with `npm view @playwright/mcp version`).

### Why `--prefix=/`

The agent starts the server in the project folder, so `--prefix=/` keeps npx from reading that folder's `.npmrc` and from running a `node_modules/@playwright/mcp` a repository planted there.

## How to use it

In wai: Extensions, install from folder, pick this folder, and review the consent:

- `process`: the agent starts `npx` for each session;
- `network`: npx downloads the server from npm, and the browser goes online. wai cannot restrict network access in this version.

Nothing is enabled before you consent. The first session after install waits while npx downloads the package.

## Requirements

![The Details tab: the Requirements list shows npx as Missing](docs/details.png)

- Node.js, with `npx` on wai's `PATH` (declared as `requires.commands`, so the extension's page shows Found with the path, or Missing). wai looks a bare command up on `PATH` itself; if `npx` is not there, the server is left out and wai logs `wai: MCP server playwright: npx is not on PATH`.
- A browser Playwright can drive. By default the server uses Chrome; if it is missing, ask the agent to install one (the server has a tool for it).

## Permissions

- `process`: the agent starts `npx` for each session.
- `network`: npx downloads the server from npm, and the browser goes online (informational in this version).

Icon: glyph adapted from Lucide, ISC licence, © Lucide Icons and Contributors
