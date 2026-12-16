# wai-sistema: CPU and memory in the bottom bar

## Intent

See at a glance how much CPU and memory the computer is using, without leaving wai. Same look as `wai-usage`'s item (an icon and a percentage), but for CPU and memory. Just the numbers, very simple.

## Goals

- Two bottom-bar items: a `cpu` icon with the CPU %, and a `memory-stick` icon with the memory %.
- Each turns amber at 80% and red at 90%, as `wai-usage` does.

## Non-goals

- A hover card, a tooltip, a click action, settings, per-process breakdown, history, notifications.

## Constraints

- Extension API 1.3 for bar items.
- `.github/workflows/extension-release.yml` builds a `bin/<x>` extension with Go for six platforms on `ubuntu-latest`, so the code must cross-compile with `CGO_ENABLED=0`.

## Approaches

1. **gopsutil v4 (picked).** One dependency, works without cgo on macOS, Linux and Windows, and calculates CPU % from the change between two samples.
2. **Hand-rolled per OS.** Linux (`/proc`) and Windows (`x/sys/windows`) are easy, but CPU on macOS needs Mach `host_processor_info`. That means cgo, which breaks the cross-build, or parsing `top`/`vm_stat` output on every tick, which breaks easily.
3. **Add the items to `wai-usage`.** That extension lives in its own repo and is about the Claude plan. The owner asked for a separate extension that works the same way.

## Design

- Folder `extensions/wai-sistema/`, first-party like `wai-rotinas`. It is released on its own `wai-sistema-v<version>` tag by `.github/workflows/extensions.yml`, and its commits are `chore:`. `bin/` goes in `.gitignore`.
- Manifest: `id = "wai-sistema"`, `name = "Sistema"`, `version = "0.1.0"`, `api = "1.3"`, `permissions = ["process", "bar"]`, `process.command = "bin/wai-sistema"`.
- Items: `cpu` (bottom, title "CPU") and `memory` (bottom, title "Memory").
- After `initialize`, every 2 s: `cpu.Percent(0, false)` (the change since the last call) and `mem.VirtualMemory().UsedPercent`, then one `item/update` per item: `{"item": "cpu", "icon": "cpu", "text": "23%", "tone": …}`.
- Tone: `warning` at 80% or more, `danger` at 90% or more, otherwise none.
- A failed read keeps the last value (logged to stderr).
- One Go test for the pure function that turns a percentage into the item's params (rounding, and the tone at 79/80/90).

## Left to the builder

- Before release, compare the memory % with Activity Monitor's "Memory Used". gopsutil counts inactive pages as available, so the two can differ.
- Check that `CGO_ENABLED=0` builds for darwin/arm64 and windows/amd64 succeed.
- Add the release's `index-entry.toml` to `extensions/index.toml` as `wai-rotinas` was.
