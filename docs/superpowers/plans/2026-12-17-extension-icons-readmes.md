# Extension icons and READMEs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Extensions declare an `icon` (API 1.24) that the Extensions page draws, the official index requires an icon and a README with images, and the ten first-party public extensions ship both.

**Architecture:** `wai-ext` gains the manifest field, the index field and a small `icon` module of pure checks shared by wai, `wai-index-check` and a repo test. The Extensions page draws the installed file or the listing's downloaded PNG in place of the tile. Each extension folder gets `icon.png`, a standard README and `docs/*.png` screenshots taken from the `screenshot` build against a scratch `HOME`.

**Tech Stack:** Rust (GPUI via gpui-kit 0.9, serde/toml), GitHub Actions (bash + python3), Go extensions, Playwright (SVG → PNG, Remoto's phone page).

**Spec:** `docs/superpowers/specs/2026-12-16-extension-icons-readmes-design.md`

## Global Constraints

- `API` is `"1.24"`; a manifest with `icon` needs `api = "1.24"` or later, else `ManifestError::Unknown("icon needs api = \"1.24\" or later")`.
- `icon` is a relative path inside the extension (`relative_inside`), ending in `.png`; anything else: `ManifestError::Unknown(format!("icon {icon:?} must be a relative path to a .png inside the extension"))`.
- `MAX_ICON_BYTES = 256 * 1024`. Drawn: PNG signature and ≤ `MAX_ICON_BYTES`, regular file (not a symlink). Index CI also wants it square and at least 128 px. First-party icons are exactly 256×256.
- Index `icon` is `https://` only (else dropped, like `repository`).
- Release asset name: `<id>-<version>-icon.png`.
- README standard headings, in this order: `## What it does`, `## How to use it`, `## Settings` (only when the manifest has `contributes.settings`), `## Requirements`, `## Permissions`. Line 1 is `# <img src="icon.png" width="32"> <name>`, then the manifest `description`, then the hero screenshot. English.
- Commits: `feat:`/`fix:`/`chore:`/`test:`/`docs:`, no scope, no `Co-Authored-By`. Anything under `extensions/**` is `chore:`.
- Build in this worktree's own `target/` (never `CARGO_TARGET_DIR` to the main checkout); `export CEF_PATH=$HOME/.local/share/cef` for every cargo command; `cargo fmt --all` before each commit that touches Rust. Disk is ~20 GB free: `cargo clean` at the end.
- Go: `unset GOROOT; export PATH="$HOME/.local/share/mise/installs/go/1.27/bin:$PATH" GOTOOLCHAIN=local`.
- Never quit, kill or screenshot the owner's running wai. Screenshots come from a scratch `HOME` with fake data only.
- No push, tag, release or index PR before the owner's go (Task 10).

## Review Focus

- A listing whose `icon` URL 404s, times out or serves HTML: the Available row draws the tile, the list still loads. Pinned in Task 3 (`listing_icon_bad_falls_back`).
- An installed extension whose `icon` names a missing file, a symlink or a 2 MB PNG: the tile, no panic. Pinned in Task 3 (`installed_icon_rejects`).
- A wai older than 1.24 reading a new manifest: `needs a newer wai`, not an unknown-field error. Pinned in Task 1 (`icon_needs_api_1_24`, the `TooOld` case).
- A README whose only `![` is inside a code fence: counted as an image (accepted ceiling, plain scan). Pinned in Task 2 (`readme_has_image` cases) so the behaviour is deliberate.
- A private extension released with the shared workflow and no icon: release still succeeds with a warning. Pinned in Task 5 (local run of the step without `icon`).

---

### Task 1: Manifest `icon` (API 1.24)

**Files:**
- Modify: `crates/wai-ext/src/manifest.rs` (`Manifest`, `RawManifest`, `API`, `parse_manifest`)
- Modify: `crates/wai-ext/tests/manifest.rs` (`api_is_1_23` → `api_is_1_24`; new tests)
- Modify: `crates/wai-ext/tests/host.rs:144` (`"api": "1.24"`)
- Modify: `docs/extensions.md` (manifest example, field table, `api` list, "API version 1.23" → 1.24)

**Interfaces:**
- Produces: `Manifest.icon: Option<String>`; `const ICON_API: (u32, u32) = (1, 24)` (private); `pub const API: &str = "1.24"`.

- [ ] **Step 1: Write the failing tests** in `crates/wai-ext/tests/manifest.rs`

```rust
fn iconed(api: Option<&str>, icon: &str) -> Result<Manifest, ManifestError> {
    let api = api.map(|a| format!("api = \"{a}\"\n")).unwrap_or_default();
    parse(&format!("{api}id = \"x\"\nname = \"X\"\nversion = \"1\"\nicon = {icon:?}\n"))
}

#[test]
fn icon_needs_api_1_24() {
    assert_eq!(iconed(Some("1.24"), "icon.png").unwrap().icon.as_deref(), Some("icon.png"));
    for api in [None, Some("1.0"), Some("1.23")] {
        assert_eq!(
            iconed(api, "icon.png").unwrap_err(),
            ManifestError::Unknown("icon needs api = \"1.24\" or later".into()),
            "{api:?}"
        );
    }
    assert!(matches!(iconed(Some("1.25"), "icon.png"), Err(ManifestError::TooOld { .. })));
    assert_eq!(parse(FULL).unwrap().icon, None);
}

#[test]
fn icon_must_be_a_png_inside() {
    for bad in ["../icon.png", "/abs/icon.png", "icon.svg", "icon", ""] {
        assert_eq!(
            iconed(Some("1.24"), bad).unwrap_err(),
            ManifestError::Unknown(format!(
                "icon {bad:?} must be a relative path to a .png inside the extension"
            )),
            "{bad}"
        );
    }
    assert!(iconed(Some("1.24"), "assets/icon.png").is_ok());
}
```

Rename `api_is_1_23` to `api_is_1_24`: `API == "1.24"`, `"1.24"` accepted, `"1.25"` refused with `"Go Tools needs a newer wai (extension API 1.25; this wai has 1.24)"`. In `sync_files_need_api_1_23`, the "newer than this wai" case becomes `Some("1.25")`.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p wai-ext --test manifest -- icon api_is`
Expected: compile error, `no field icon on Manifest`.

- [ ] **Step 3: Implement** `icon: Option<String>` on `RawManifest` (`#[serde(default)]`) and `Manifest`. In `parse_manifest`, after the `[sync]` check, refuse it below `ICON_API` and refuse anything but a `relative_inside` path ending in `.png`. Bump `API` to `"1.24"`. Update `docs/extensions.md`: `icon = "icon.png"` in the example manifest with the comment `# optional (API 1.24): a PNG, 256×256, shown on the Extensions page`, a table row (`icon` | string, optional | API 1.24. A relative path to a `.png` inside the extension, at most 256 KB, square, 256×256 recommended. The Extensions page draws it instead of the coloured tile; a missing, oversized or unreadable file falls back to the tile. Required by the official index), and `to "1.24" when you use icon,` at the head of the `api` row's list.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p wai-ext`
Expected: PASS (host.rs updated to 1.24).

- [ ] **Step 5: Commit**

```bash
cargo fmt --all
git add crates/wai-ext docs/extensions.md
git commit -m "feat: extensions declare an icon in the manifest, API 1.24"
```

### Task 2: Icon checks and the index `icon`

**Files:**
- Create: `crates/wai-ext/src/icon.rs` (unit tests inside)
- Modify: `crates/wai-ext/src/lib.rs` (`pub mod icon;`)
- Modify: `crates/wai-ext/src/index.rs` (`Listing.icon`, `RawListing.icon`, tests)

**Interfaces:**
- Produces:
  - `pub const MAX_ICON_BYTES: usize = 256 * 1024;`
  - `pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)>`: `Some((w, h))` when the bytes start with the PNG signature and an `IHDR` chunk (width at bytes 16..20, height 20..24, big-endian) and `bytes.len() <= MAX_ICON_BYTES`; else `None`.
  - `pub fn readme_has_image(text: &str) -> bool`: true when the text holds `<img` or a `![` followed later on the same line by `](`.
  - `pub fn docs_problem(dir: &Path, m: &Manifest) -> Option<String>`: `None` when `m.icon` is set, `dir.join(icon)` is a regular file (`symlink_metadata`) whose bytes pass `png_size` with `w == h && w >= 128`, and `dir` holds a `README.md` for which `readme_has_image` is true. Otherwise one of: `"its manifest has no icon"`, `"its icon {icon} is missing"`, `"its icon {icon} is not a square PNG of 128 px or more, at most 256 KB"`, `"it has no README.md"`, `"its README.md has no image"`.
  - `Listing.icon: Option<String>` (https only, else `None`).

- [ ] **Step 1: Write the failing tests** (in `icon.rs` `#[cfg(test)]`, and in `index.rs` tests)

```rust
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0]);
    b
}

#[test]
fn png_size_reads_ihdr() {
    assert_eq!(png_size(&png(256, 256)), Some((256, 256)));
    assert_eq!(png_size(b"<html>not found</html>"), None);
    assert_eq!(png_size(&png(256, 256)[..20]), None);
    let mut big = png(256, 256);
    big.resize(MAX_ICON_BYTES + 1, 0);
    assert_eq!(png_size(&big), None);
}

#[test]
fn readme_has_image_cases() {
    assert!(readme_has_image("Intro\n![Panel](docs/panel.png)\n"));
    assert!(readme_has_image("<img src=\"icon.png\" width=\"32\">"));
    assert!(readme_has_image("```\n![x](y)\n```")); // ponytail: plain scan, code fences count
    assert!(!readme_has_image("# Title\nNo pictures [link](x)\n"));
    assert!(!readme_has_image("![alt] text\n(next line)"));
}

#[test]
fn docs_problem_names_what_is_missing() {
    // tempdir with manifest icon = "icon.png" + README with ![a](b): None.
    // Then, one at a time: no icon field, missing file, png(64, 64), png(256, 128),
    // a symlink to a valid PNG, no README.md, README without an image:
    // each returns the matching message from the Interfaces block.
}
```

In `index.rs` tests: an entry with `icon = "https://e.com/i.png"` parses to `Some("https://e.com/i.png")`; `icon = "http://e.com/i.png"` and `icon = "file:///i.png"` parse to `None` with the listing kept.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p wai-ext --lib -- icon index`
Expected: compile error, module `icon` not found.

- [ ] **Step 3: Implement** the three functions and the constant in `icon.rs`, and `icon` on `RawListing`/`Listing` (filtered with `https_url`, as `repository`). `docs_problem` takes `m: &Manifest` from `crate::Manifest`.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p wai-ext`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
cargo fmt --all
git add crates/wai-ext
git commit -m "feat: index entries carry an icon URL, shared PNG and README checks"
```

### Task 3: The Extensions page draws icons

**Files:**
- Modify: `crates/wai/src/marketplace.rs` (`Entry.icon`, `get_icon` in `net` and the test module, icon fetch in `fetch_all`)
- Modify: `crates/wai/src/extensions_view/page.rs` (`monogram`, `row`, `installed_row`, `listing_row`, `offers_section`, `hero`)
- Test: `crates/wai/src/extensions_view.rs` (tests module)

**Interfaces:**
- Consumes: `wai_ext::icon::{MAX_ICON_BYTES, png_size}`, `Listing.icon`, `Manifest.icon`.
- Produces:
  - `Entry { listing, from, icon: Option<Arc<gpui::Image>> }`.
  - `marketplace::net::get_icon(url: &str) -> anyhow::Result<Vec<u8>>` (limits: `https`, `MAX_ICON_BYTES`, 5 s); the test twin reads `https://test.invalid/<path>` like `get_index`.
  - `page::installed_icon(ext: &Installed) -> Option<PathBuf>`: `ext.dir.join(icon)` when `symlink_metadata` says regular file, `len <= MAX_ICON_BYTES`, and its first 24 bytes pass the signature check (read 24 bytes, not the file).
  - `monogram(id, name, icon: Option<Lucide>, image: Option<ImageSource>, size, cx)`: with `image`, an `img(image)` of `size`, rounded like the tile, `.debug_selector("ext-icon: <id>")`, `.with_fallback(<the tile>)`; without, today's tile.
  - `row`'s fields tuple gains `Option<ImageSource>` as its last element.

- [ ] **Step 1: Write the failing tests** in `extensions_view.rs` tests, next to `installs_and_updates_from_an_index`

```rust
/// An index icon that is a PNG becomes the entry's image; one that 404s, is HTML or is over
/// 256 KB leaves it None, and the listing is still there.
#[gpui_kit::test]
fn listing_icon_bad_falls_back(cx: &mut TestAppContext) {
    // index with four entries: icon -> a 256x256 PNG file; -> a missing path; -> an HTML file;
    // -> a 300 KB file starting with the PNG signature.
    // After the page loads: entries.len() == 4, icon.is_some() only for the first,
    // and, on Available, `has("ext-icon: good")` and `!has("ext-icon: missing")`.
}

/// An installed extension with `icon` draws it; a missing file, a symlink or a 2 MB file
/// draws the tile.
#[gpui_kit::test]
fn installed_icon_rejects(cx: &mut TestAppContext) {
    // sample_with(dir, "api = \"1.24\"\nid = ...\nicon = \"icon.png\"\n") + a valid PNG:
    // has("ext-icon: sample"). Then replace the file with a symlink, then a 2 MB file,
    // then remove it: !has("ext-icon: sample") each time.
}
```

The good icon is a copy of `crates/wai/assets/icon/icon.png` (a real PNG GPUI can decode). Open Available as `installs_and_updates_from_an_index` does (`click("ext-list-available", cx)`).

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p wai -- listing_icon_bad_falls_back installed_icon_rejects`
Expected: compile error, no field `icon` on `Entry`.

- [ ] **Step 3: Implement.** In `fetch_all`, after the merge, fetch the icons of the kept entries in parallel with `std::thread::scope` (one thread per entry with an `icon`), keep bytes for which `png_size` is `Some`, wrap as `Arc::new(Image::from_bytes(ImageFormat::Png, bytes))`. Mark it `// ponytail: one thread per listing; a pool if indexes grow past a few dozen`. In `page.rs`, pass `installed_icon(ext).map(ImageSource::from)` for installed rows and the hero, and `entry.icon.clone().map(ImageSource::from)` for listing and offer rows (an offer looks its entry up with `listing_for`).

- [ ] **Step 4: Run to verify they pass, and the page's other tests**

Run: `cargo test -p wai -- extensions_view marketplace --test-threads=4`
Expected: PASS.

- [ ] **Step 5: Look at it.** Build the screenshot binary once (it is reused by Tasks 7 and 9):
`cargo build -p wai --features screenshot` then, with a scratch `HOME` holding one extension that has an icon,
`HOME=$scratch WAI_STATE_PATH=$scratch/state.json WAI_SHOT=/tmp/ext-page.png WAI_SHOT_EXTENSIONS=<id> target/debug/wai $scratch/project` (the first argument is the project; `WAI_SHOT_EXTENSIONS` is `<id>[:<tab>][@available]`, see the doc comment above `screenshot` in `crates/wai/src/app.rs`).
Expected: `/tmp/ext-page.png` shows the PNG in the row and the 64 px hero, rounded, no tile behind it.

- [ ] **Step 6: Commit**

```bash
cargo fmt --all
git add crates/wai
git commit -m "feat: the Extensions page shows each extension's icon"
```

### Task 4: `wai-index-check` requires the icon and README

**Files:**
- Modify: `crates/wai-ext/src/bin/wai-index-check.rs`

**Interfaces:**
- Consumes: `wai_ext::icon::{docs_problem, png_size}`, `Listing.icon`.

- [ ] **Step 1: Implement.** In the package check, after `missing_program`, `else if let Some(p) = docs_problem(staged.dir(), m) { Err(p) }`. Per listing, before its packages: no `icon` → `FAIL <id>: no icon URL`; else download it with `download`, which gains a `max: &str` parameter (`MAX_BYTES` for packages, `"262144"` for icons), into the work dir and require `png_size` square ≥ 128 → else `FAIL <id>: its icon URL is not a square PNG of 128 px or more, at most 256 KB`. Update the file's doc comment with both rules.

- [ ] **Step 2: Verify against the current official index**

Run: `cargo run -q -p wai-ext --bin wai-index-check -- extensions/index.toml`
Expected: exit 1; each of the ten entries prints `FAIL <id>: no icon URL` and each package `FAIL <id> <platform>: its manifest has no icon` (nothing has an icon yet). That is the gate working; Task 10's index PR turns it green.

- [ ] **Step 3: Commit**

```bash
cargo fmt --all
git add crates/wai-ext/src/bin/wai-index-check.rs
git commit -m "feat: the official index requires an icon and a README with images"
```

### Task 5: Release workflow, index header, publishing docs

**Files:**
- Modify: `.github/workflows/extension-release.yml`
- Modify: `extensions/index.toml` (header comment only: add `# icon = "https://github.com/me/my-extension/releases/download/v0.1.0/my-extension-0.1.0-icon.png"` after `repository`)
- Modify: `docs/extensions.md` ("Publishing": icon and README rules, the release asset, the index check; a "Screenshots" paragraph pointing at Task 7's rig)

- [ ] **Step 1: Implement.** "Read the manifest": `safe` also accepts `.png`; add the manifest's `icon` to `files`; print `icon=<path or empty>`; print a `::warning::` line (to stderr) for no `icon`, a missing icon file, no `README.md`, or a README without an image (same rule as `readme_has_image`). "Build and pack": after packing, `if [ -n "$ICON" ]; then cp -- "$ICON" "$dist/$ID-$VERSION-icon.png"; fi`. "index-entry.toml": when `icon` is set, print `icon = <base>/<id>-<version>-icon.png` after `repository`. SHA256SUMS keeps `*.tar.gz` only.

- [ ] **Step 2: Verify the python blocks locally.** Extract each heredoc to a scratch file and run it in `extensions/wai-sistema` with `GITHUB_REPOSITORY=Guilbritto/wai GITHUB_REF_NAME=wai-sistema-v0.2.0` and a scratch dist holding a fake `SHA256SUMS.txt`.
Expected: with `icon = "icon.png"` temporarily added to the manifest the entry has `icon = "https://github.com/Guilbritto/wai/releases/download/wai-sistema-v0.2.0/wai-sistema-0.2.0-icon.png"` and `files=` lists `icon.png`; without it, a `::warning::` line and no `icon =` line, exit 0.

- [ ] **Step 3: Commit**

```bash
git add .github/workflows/extension-release.yml extensions/index.toml docs/extensions.md
git commit -m "feat: extension releases publish the icon and warn without docs"
```

(`extensions/index.toml` here is a comment-only change riding with the workflow; it ships no extension.)

### Task 6: The icon family — CHECKPOINT with the owner

**Files:**
- Create: `extensions/wai-<id>/icon.svg` and `icon.png` for the nine in-repo extensions; `../wai-usage/icon.svg` and `icon.png`
- Create (untracked, never committed): `.superpowers/icons/sheet.html`, `sheet.png`

- [ ] **Step 1: Draw the ten SVGs** (256×256 viewBox): a rounded square (radius 56) filled with a two-stop gradient from wai's palette (`crates/wai/assets/theme/aurora.json`, its accent colours), one glyph centred in 2-colour line style matching Lucide (stroke 16, round caps). Glyphs: 1password `key-round` over a vault door; catppuccin the Catppuccin logo (MIT); escritorio a floor-plan with two figures; familiar `paw-print`; material-icons the Material Icon Theme logo (MIT); navegador a globe with a cursor; remoto a phone with a signal arc; rotinas `repeat` with a clock; sistema `cpu` with a bar; usage a gauge. The two MIT logos carry their copyright and licence line as an XML comment at the top of `icon.svg` and one line at the bottom of their README (`Icon: the <project> logo, MIT licence, © <holder>`).
- [ ] **Step 2: Render each to a 256×256 PNG** with Playwright (`page.setContent` with the SVG at 256×256, `page.screenshot({ omitBackground: true, clip: {x:0,y:0,width:256,height:256} })`), then confirm `png_size` reads `(256, 256)` and the file is ≤ 256 KB (`stat -f %z`).
- [ ] **Step 3: Make the sheet**: all ten at 64 px and 32 px on the dark and the light Extensions page background, with names. Show it to the owner and STOP until they approve or ask for changes. Apply changes and show again.
- [ ] **Step 4: Commit (after approval)**

```bash
git add extensions/wai-*/icon.svg extensions/wai-*/icon.png
git commit -m "chore: icons for the first-party extensions"
(cd ../wai-usage && git add icon.svg icon.png && git commit -m "chore: add the extension icon")
```

### Task 7: Screenshot rig

**Files:**
- Create: `extensions/shot.sh`

**Interfaces:**
- Produces: `extensions/shot.sh <extension-dir> <out.png> [VAR=value ...]`: builds the extension's Go program when it has one, creates a scratch `HOME` (`mktemp -d`), seeds `$HOME/.config/wai` with the extension copied to `extensions/<id>/` and an `extensions.json` record (fields of `Record`, `crates/wai-ext/src/store.rs:40`) enabled with every permission the manifest asks for, a scratch project folder with a few fake files, runs `target/debug/wai` (screenshot build from Task 3) with `HOME`, `WAI_STATE_PATH=$HOME/state.json`, `WAI_SHOT=<out.png>` and the extra `VAR=value` pairs, waits for it to exit, prints the PNG path, removes the scratch `HOME`.

- [ ] **Step 1: Write the script.** Plain bash, `set -euo pipefail`.
- [ ] **Step 2: Verify:** `extensions/shot.sh extensions/wai-rotinas /tmp/rotinas.png WAI_SHOT_PANEL=1`
Expected: a PNG of wai with the Rotinas panel open, no owner session, project or name visible. Open it with the Read tool and check.
- [ ] **Step 3: Commit**

```bash
git add extensions/shot.sh
git commit -m "chore: a script that screenshots an extension in a scratch wai"
```

### Task 8: Repo test for the first-party folders (red until Task 9 is done)

**Files:**
- Modify: `crates/wai-ext/tests/manifest.rs` (new test next to `first_party_manifests_validate`, same `root`)

**Interfaces:**
- Consumes: `wai_ext::icon::{docs_problem, png_size}` (Task 2), `Manifest.icon` (Task 1).

- [ ] **Step 1: Write the test** `first_party_extensions_have_their_docs`: for each `extensions/wai-*` dir, parse `wai-extension.toml` with `parse_manifest` and collect a problem line `"<folder>: <problem>"` for: `docs_problem(dir, &m)` is `Some`; the icon's `png_size` is not exactly `(256, 256)`; the README's first line does not start with `# <img src="icon.png"`; the headings `## What it does`, `## How to use it`, `## Requirements`, `## Permissions` are missing or out of order; `## Settings` present iff `m.contributes.settings` is non-empty is violated; a `](docs/…)` target does not exist. Panic once at the end with all lines joined, so one run lists every folder still to do.
- [ ] **Step 2: Run:** `cargo test -p wai-ext --test manifest -- first_party_extensions_have_their_docs`
Expected: FAIL listing all nine folders (Task 9 fixes them one by one).
- [ ] **Step 3: Commit** (red on purpose; nothing is pushed before Task 10, when it is green)

```bash
cargo fmt --all
git add crates/wai-ext/tests/manifest.rs
git commit -m "test: first-party extensions keep their icon and README"
```

### Task 9: README, screenshots and manifest — one extension per run

Repeat for each row below, one commit each. In-repo rows live in `extensions/wai-<id>/`; `usage` lives in `../wai-usage/`.

| id | version → | hero shot (`docs/…png`) | more shots |
|---|---|---|---|
| 1password | 0.2.1 → 0.3.0 | Features tab (`WAI_SHOT_EXTENSIONS=wai-1password`) | an agent session calling its tools (`wai-fake-agent` if it can script an MCP tool call, else a real session in the scratch HOME) |
| catppuccin | 0.1.0 → 0.2.0 | wai in Mocha | Latte; Settings > Appearance theme picker (`WAI_SHOT_SETTINGS`) |
| escritorio | 0.2.0 → 0.3.0 | the office map (`WAI_SHOT_TREE` from its `dump_test.go` output, or the panel) | the people panel; setup sheet |
| familiar | 0.16.2 → 0.17.0 | the dock with the pet (`WAI_SHOT_PANEL`) | the speech bubble; the `@<name>` chat |
| material-icons | 0.1.0 → 0.2.0 | Files tree with icons (`WAI_SHOT_FILES`) | Settings > Appearance > Icon theme |
| navegador | 0.2.0 → 0.3.0 | an agent session using the browser tools | the wai browser pane it drives |
| remoto | 0.1.0 → 0.2.0 | the pairing panel with the QR (fake tailnet name) | its phone page in Playwright at 390×844 |
| rotinas | 0.2.0 → 0.3.0 | the panel with three fake routines | a routine's output diff; `rotinas.toml` example |
| sistema | 0.1.0 → 0.2.0 | the bottom bar, cropped | — |
| usage | 0.2.1 → 0.3.0 | the bottom bar pill, cropped | — |

**Files (per row):**
- Modify: `wai-extension.toml` (`api = "1.24"`, `icon = "icon.png"`, `version`)
- Modify: `README.md`
- Create: `docs/*.png`

- [ ] **Step 1: Take the shots** with `extensions/shot.sh` (crop with `sips --cropToHeightWidth` when the row says cropped). Open each with the Read tool: no real names, paths under the owner's home, tokens, hostnames or work projects.
- [ ] **Step 2: Rewrite `README.md`** to the Global Constraints layout, keeping every accurate fact of the current one (commands, settings, files, limits). `## Requirements` and `## Permissions` say "None." when empty; Permissions explains each permission in one line.
- [ ] **Step 3: Update the manifest** (api, icon, version).
- [ ] **Step 4: Verify**

Run (in the extension folder, Go ones): `go test ./...` → PASS.
Run (in-repo rows): `cargo test -p wai-ext --test manifest -- first_party_extensions_have_their_docs` → this folder is no longer in the failure list (after the last row: PASS).
Run (usage, in `../wai-usage`): `python3 -c "import tomllib; m=tomllib.load(open('wai-extension.toml','rb')); assert m['api']=='1.24' and m['icon']=='icon.png'"` and `grep -oE '\]\(docs/[^)]+\)' README.md | tr -d '()]' | xargs -n1 test -f` print nothing and exit 0.

- [ ] **Step 5: Commit**

```bash
git add extensions/wai-<id>
git commit -m "chore: <name> README with screenshots, icon, <version>"
```

### Task 10: Release — only after the owner's go

- [ ] **Step 1:** Ask the owner for the go, with the branch summary and the sheet/screenshots.
- [ ] **Step 2: wai.** `cargo fmt --all --check`, `cargo test -p wai-ext`, `cargo test -p wai -- --test-threads=4`. Check `git merge-base --is-ancestor origin/development HEAD` and `git merge-base --is-ancestor origin/main HEAD`; push `HEAD:development HEAD:main` (CLAUDE.md "Release", memory "release-from-worktree"). Watch `release.yml` until the macOS release is published with API 1.24 (check the jobs' conclusions, not just the exit code).
- [ ] **Step 3: Extensions.** For each in-repo extension, tag `wai-<id>-v<new version>` on the pushed commit and push the tag; check each `extensions.yml` run publishes `<id>-<version>-icon.png` and an `index-entry.toml` with `icon =`.
- [ ] **Step 4: wai-usage.** Point `.github/workflows/release.yml` at the wai commit pushed in Step 2 (or `@main`), commit `chore: release with the icon step`, push with `GH_TOKEN=$(gh auth token -u Guilbritto)`, tag `v0.3.0`.
- [ ] **Step 5: Index.** Replace the ten entries in `extensions/index.toml` with the new `index-entry.toml`s, commit `chore: list the first-party extensions with their icons`, open the PR as draft (`gh pr create --draft`), wait for `index.yml` green, merge to development, then bring `main` up (memory "wai-sistema-shipped": main gets merge commits; merge `origin/development` in a detached worktree at `origin/main`, push `HEAD:main`) after the wai release run has finished.
- [ ] **Step 6:** `cargo clean` in this worktree.
