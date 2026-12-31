# Building wai

Every macOS command below was run on macOS (Apple silicon). Windows commands are marked
**CI only**: they are not run on a developer machine, only on GitHub's `windows-latest`.

## Setup with mise

[mise](https://mise.jdx.dev) installs everything below and the git hook in one step:

```sh
mise install        # Rust (from rust-toolchain.toml), Go, Node, cmake, ninja, lefthook, actionlint, cargo-deny
mise run cef        # macOS: the CEF distribution, at ~/.local/share/cef
mise run ci         # what CI runs on unix: fmt, clippy, tests, Go, cargo-deny, workflow lint
mise run package    # macOS: target/release/wai.app (installs cargo-packager on first use)
```

`mise install` also runs `lefthook install`, so every commit gets the fast checks (`cargo fmt`,
`gofmt`, `actionlint`); run `mise run hooks` to install it again. `mise tasks` lists every task.
Versions are pinned in `mise.toml` and `mise.lock`; the Rust version only in `rust-toolchain.toml`.

## Requirements

Without mise:

- Rust: the toolchain pinned in `rust-toolchain.toml` (rustup installs it, with the Windows target,
  on first use).
- macOS: the Xcode Command Line Tools are enough; full Xcode is not needed.
- To use the Claude agent: Node.js (`npx`) and a signed-in Claude Code.
- macOS: the CEF distribution for the embedded browser (the `browser` feature, on by default).
  `crates/wai-browser/scripts/cef-dev.sh fetch` installs it at `~/.local/share/cef`; export
  `CEF_PATH=$HOME/.local/share/cef` before building. Without `CEF_PATH`, every target directory
  downloads its own copy (~350 MB). `--no-default-features` builds without the browser.

## Build and run

```sh
cargo build -p wai            # target/debug/wai
cargo build --release -p wai  # target/release/wai
```

`wai [FOLDER]` opens FOLDER, else the last project, else the current directory. When the
current directory is the one a launcher picked (`/` from Finder, the Dock or `open`, or the
install folder from a Windows shortcut), it opens your home folder instead. It keeps its settings
and state in `~/.config/wai` (`%APPDATA%\wai` on Windows). To try a build without touching your
own config, give it a throwaway home:

```sh
mkdir -p /tmp/wai-demo && HOME=$(mktemp -d) target/debug/wai /tmp/wai-demo
```

Run the built binary this way, never `cargo run`: under a fake `HOME`, rustup installs a whole
toolchain into it.

## Test

The UI and agent tests start the fake agent, so build it first:

```sh
cargo build -p wai-agent --bin wai-fake-agent
cargo test --workspace
```

The rest of the CI gate:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

On Windows the build and test commands are the same (**CI only**, `.github/workflows/ci.yml`).

## Package

Packaging uses [cargo-packager](https://github.com/crabnebula-dev/cargo-packager). Its config is
`[package.metadata.packager]` in `crates/wai/Cargo.toml`, which is also the one place that sets the
bundle id (`app.wai.ide`, a placeholder). Only the `wai` binary is packaged.

`mise run package` installs it for you. Without mise:

```sh
cargo install cargo-packager --version 0.11.8 --locked
```

### macOS: app and DMG

For a local test installation, use `WAI_LOCAL_BUILD=1 CI=true cargo packager --release`
in the second step. The status bar identifies this copy as `local`. It skips release checks
on launch. A manual check can open the public release page but cannot replace the local app.
The flag is compiled into this build and leaves the user's settings and adapter checks intact.

```sh
crates/wai-browser/scripts/cef-dev.sh release
CI=true cargo packager --release
```

- `cef-dev.sh release` writes the CEF framework and the five `wai Helper*.app` bundles to
  `target/release/cef`; the packager copies them into `wai.app/Contents/Frameworks`
  (`[package.metadata.packager.macos] frameworks`).
- It builds the release binary first, then writes `target/release/wai.app` and
  `target/release/wai_<version>_aarch64.dmg`.
- Always pass `--release`; the hook builds only the release binary.
- `CI=true` skips the create-dmg step that drives Finder through AppleScript to arrange the DMG
  window; that step needs permission to control Finder. Only the `CI=true` form has been verified.
- The first DMG build downloads the create-dmg script (pinned to a commit) into
  `~/Library/Caches/.cargo-packager`.
- The bundle is not signed or notarized: the binary carries only the linker's ad-hoc signature.

Check the bundle id and version:

```sh
plutil -extract CFBundleIdentifier raw target/release/wai.app/Contents/Info.plist
plutil -extract CFBundleShortVersionString raw target/release/wai.app/Contents/Info.plist
```

### Windows: NSIS installer (CI only)

```powershell
cargo install cargo-packager --version 0.11.8 --locked
cargo packager --release
```

It writes `target\release\wai_<version>_x64-setup.exe` and downloads NSIS on first use. The
installer uses `assets/icon/icon.ico`; `wai.exe` itself has no embedded icon yet.

## Releases

Every push to `main` runs `.github/workflows/release.yml`: it runs CI, computes the next version with
semantic-release from the conventional commits since the last tag (`feat:` is minor, `fix:` patch,
`!` or `BREAKING CHANGE:` major; only `fix:`, `feat:`, `perf:`, `revert:` and breaking changes publish; `docs:`, `ci:` and the like do not), builds both platforms
with that version stamped into `Cargo.toml`, and publishes a release `v<version>` with these assets:

- `wai_<version>_aarch64.dmg` (download) and `wai_<version>_aarch64.app.zip` (what the in-app updater
  installs);
- `wai_<version>_x64-setup.exe`;
- `SHA256SUMS.txt`, in `sha256sum` format, covering every asset.

Each platform waits only for its own CI. The release goes out with the macOS assets as soon as the
macOS build is ready; the Windows build takes about three times as long, and the `windows-release`
job then adds the installer and its line in `SHA256SUMS.txt`. A failed Windows test or build holds
back only the installer: rerun the failed jobs and it lands in the same release.

The repository's `Cargo.toml` keeps a placeholder version; the real one exists only in the build and
the tag. To release, merge into `development`, fast-forward `main` and push both. The install notes in
`.github/release-notes.md` are appended to every release. Each signing step runs only when its secrets
exist; without them, the packages are unsigned. The repository secrets are:

- **`APPLE_CERTIFICATE`:** a *Developer ID Application* `.p12`, base64 (`base64 -i cert.p12`). If
  codesign reports a certificate chain error, re-export the `.p12` with its chain.
- **`APPLE_CERTIFICATE_PASSWORD`:** the `.p12` password. It must not contain `"` or `\`. When a
  command fails, cargo-packager logs the whole command line, password included. GitHub masks only the
  exact secret value, and that line is escaped, so such a password would appear in the log.
- **`APPLE_ID` and `APPLE_TEAM_ID`:** the notarization account and team.
- **`APPLE_APP_PASSWORD`:** an app-specific password for that Apple ID, not the account password.
- **`WINDOWS_CERTIFICATE`:** a `.pfx` with its private key, base64.
- **`WINDOWS_CERTIFICATE_PASSWORD`:** the `.pfx` password.

macOS signs with both certificate secrets. It also notarizes only when `APPLE_ID`, `APPLE_TEAM_ID` and
`APPLE_APP_PASSWORD` are all set.

Windows code-signing certificates issued since June 2023 keep their key on hardware and cannot be
exported as a `.pfx`. For those, use a cloud signer instead:

1. Set `windows = { sign-command = "<tool> … %1" }` in `[package.metadata.packager]`.
2. Remove the workflow's certificate import step.

After the first signed release, check the downloaded DMG and the app inside it:

```sh
spctl -a -t open --context context:primary-signature -v wai_<version>_aarch64.dmg
xcrun stapler validate wai_<version>_aarch64.dmg
spctl -a -t exec -vv /Volumes/<volume>/wai.app       # expect: accepted, Notarized Developer ID
xcrun stapler validate /Volumes/<volume>/wai.app
```

The workflow notarizes and staples the app, not the DMG. So the two DMG lines show a signed DMG
without a ticket until the DMG itself is notarized too (`notarytool submit --wait` and
`stapler staple` on it). The two app lines must pass.

## Icon

`crates/wai/assets/icon/icon.svg` is the source. After editing it, regenerate `icon.png` and
`icon@2x.png` (from which cargo-packager builds the `.icns`) and `icon.ico` (the NSIS installer
icon). This needs macOS (`sips`):

```sh
crates/wai/assets/icon/generate.sh
```
