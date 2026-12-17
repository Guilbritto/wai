# Extension icons and READMEs with screenshots

## Why

The Extensions page shows every extension as a coloured tile with its first panel's Lucide icon or its
initial, and its Details tab shows only the one-line `description`. Nothing tells a user what an
extension looks like or how to use it, and nothing requires an author to. The owner wants every
extension to have its own icon, shown in wai, and a README that explains what it does and how to use
it, with screenshots, and wants both to be mandatory.

## Goals

- An extension declares its icon in the manifest; wai shows it on the Extensions page (rows and the
  Details hero), for installed extensions and for not-yet-installed ones in Available.
- Every extension in the official index must ship an icon and a README with at least one image; the
  index CI refuses an entry without them.
- Every first-party public extension gets an icon, a standard-layout README with screenshots, and a
  release that carries both: the nine in `extensions/` (1password, catppuccin, escritorio, familiar,
  material-icons, navegador, remoto, rotinas, sistema) and `wai-usage` (its own repo,
  `../wai-usage`).

## Non-goals

- Rendering the README inside wai (the Details tab keeps showing `description`). Option C, parked.
- Private extensions (private indexes, e.g. waycarbon): untouched, and the new requirement never
  applies to them.
- The activity-bar button: it keeps the panel's own `icon`.

## Anti-goals

- A wai that has not updated must keep working with the extensions it has. It refuses the new
  versions with the `needs a newer wai` message, never with an unknown-field error, and never breaks an
  installed extension.
- Screenshots must not show the owner's data (sessions, projects, chats, tokens, hostnames). They are
  taken from a scratch state, never from the wai the owner is running.

## Approaches (owner picked B)

- A. A fixed `icon.png` at the extension's root, no manifest field. Works on every wai, no API bump.
- **B. An `icon` field in `wai-extension.toml`, like `icon` in a VS Code `package.json`.** Explicit
  and what other editors do. The manifest refuses unknown fields, so it needs API 1.24 and every
  extension that uses it sets `api = "1.24"`; an older wai refuses those versions until it updates
  (it updates itself).
- C. B plus the README rendered in the Details tab. Parked: markdown with images in GPUI and fetching
  READMEs of extensions that are not installed is a project of its own.

## Design

### Manifest (API 1.24)

- New top-level `icon = "icon.png"`: optional for the manifest parser (manifest-only and private
  extensions keep working without it), a relative path inside the extension folder
  (`relative_inside`, no `..`), ending in `.png`. Anything else is an invalid manifest.
- `API` becomes `"1.24"`. docs/extensions.md: the field in the manifest table and example, the
  `api` list gains "to `"1.24"` when you use `icon`".
- At draw time wai reads the file only if it is a regular file (not a symlink) of at most 256 KB
  that decodes as PNG; otherwise it falls back to today's tile. The recommended size is 256×256,
  square; it is drawn at 32 px (rows) and 64 px (hero), clipped to the tile's rounded square.

### Index

- A listing gains optional `icon`: an `https://` URL (anything else is dropped, like `repository`).
  Every wai already ignores unknown index fields, so old wais are unaffected.
- The Extensions page downloads each listing's icon off the main thread with the same GET it uses
  for the index (`marketplace::net::get`, so a private GitHub index's icon uses the user's login),
  max 256 KB, PNG only, and keeps the decoded image in memory for the session, keyed by id and
  version. No disk cache. A failed download draws the tile.
- An installed extension draws its own `icon` file; a listing only matters when it is not
  installed.

### Release workflow (`.github/workflows/extension-release.yml`)

- `safe` also accepts `.png`; the manifest's `icon` joins the packed files.
- The icon is also published as a release asset `<id>-<version>-icon.png` (outside the
  `*.tar.gz` glob, so SHA256SUMS.txt and the package lines are unchanged), and `index-entry.toml`
  gets `icon = "<that asset's URL>"`.
- The job warns (`::warning::`), never fails, when the manifest has no `icon`, the file is missing,
  or there is no `README.md` with at least one image (`![…](…)` or `<img`, a plain regex over the
  file). Private extensions call this workflow `@main` too; failing would break their releases
  (the requirement is not forced on private ones). Mandatory is enforced by the index
  CI and the repo test below.

### Index CI (`wai-index-check`)

- Each package must hold a manifest with `icon`, that file as a PNG of at most 256 KB, and a
  README with at least one image; each entry must have `icon`, and its URL must download as a PNG
  of at most 256 KB. Only the official index's CI runs this checker, so private indexes are not
  affected.
- On a wai older than 1.24 an Available entry that needs 1.24 behaves as on every earlier API bump:
  Install downloads the package and refuses it with `needs a newer wai`. No new page state.
- The checker is built from the base branch: the wai change lands on `development` before any
  index PR that lists the new versions.

### Extension folder layout (the "reorganization")

```
extensions/wai-<id>/
  wai-extension.toml   icon = "icon.png", api >= "1.24"
  icon.png             256×256
  README.md            standard sections, screenshots inline
  docs/                the screenshots (*.png), not packed
  …                    code as today
```

README sections, in English (docs stay English): the icon and the name as a heading, the one-line
description, a hero screenshot, **What it does**, **How to use it** (steps, with more screenshots),
**Settings** (when it has any), **Requirements** (commands, apps, accounts), **Permissions** (what
it asks for and why). Images use relative paths (`docs/panel.png`), which GitHub renders.

Existing READMEs keep their accurate content, reorganized into these sections, with what is
missing written and screenshots added; `wai-remoto/DESIGN.md` stays as is.

A repo test (in `crates/wai-ext/tests/`, so CI's `cargo test` runs it) checks each
`extensions/wai-*` folder: the manifest has `icon`, the file is a 256×256
PNG, the README has the standard headings and at least one image, and every relative image path in
it exists.

### Icons

One family: a rounded-square tile on wai's palette, a single glyph per extension in the style of
the Lucide set wai uses. Each is drawn as SVG and rendered to a 256×256 PNG; the SVG source is kept
next to it (`icon.svg`, not packed). Catppuccin and Material Icon Theme may use their own MIT
logos; 1Password and Tailscale are trademarks, so wai-1password and wai-remoto get original
glyphs. The owner approves one sheet with all ten before they are committed.

### Screenshots

Taken with the `screenshot` feature build (`WAI_SHOT_PANEL`, `WAI_SHOT_TREE`,
`WAI_SHOT_EXTENSIONS`, `WAI_SHOT_SIZE`) against a scratch config and state folder with the
extension installed from its folder, fake data only. Extensions without a panel get what shows
their effect: Catppuccin, wai in its themes; Material Icon Theme, the Files tree; Sistema and
Usage, the bottom bar; Navegador and 1Password, an agent session using their tools or their
Features tab; Remoto, its phone page (Playwright, phone viewport) and its pairing panel. Navegador
and 1Password use `wai-fake-agent` for the session when it can script a tool call, else a real
session in the scratch state. Real screenshots only, no placeholders. Dark theme, the default size,
PNG, cropped to what the section talks about.

### Releases

1. wai: API 1.24, manifest `icon`, index `icon`, page drawing, index check, workflow, docs.
   `feat:` commit, released through `main` (CLAUDE.md "Release").
2. Each extension: `icon`, `api = "1.24"`, README, docs/, version bumped one minor, `chore:`
   commits, tagged `<id>-v<version>` after step 1 is on `main` (the workflow runs from there).
3. `wai-usage`: same in its repo; its `release.yml` moves from the pinned wai commit to the
   workflow that has the icon step.
4. One index PR with the ten new entries (icons included), `chore:`.

Pushes, tags, releases and the index PR wait for the owner's go once the work is reviewed.

## Left to the builder

- Where the icon cache lives in `ExtensionsView` and how a download is triggered and joined.
- The exact clip and border of the image inside the tile.
- The README wording, the number of screenshots beyond the hero (two to four is the target), and
  how each scratch state is seeded.
