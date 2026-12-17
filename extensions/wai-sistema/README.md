# <img src="icon.png" width="32"> Sistema

Your computer's CPU and memory use in the bottom bar

![CPU and memory percentages in wai's bottom bar](docs/bottom-bar.png)

## What it does

Shows your computer's CPU and memory use in wai's bottom bar: a CPU icon with its percentage and a memory icon with its percentage, updated every 2 seconds. Each turns amber from 80% and red from 90%. No card, no click.

Memory is used memory over total, as gopsutil counts it (inactive pages count as available), close to Activity Monitor's "Memory Used".

## How to use it

Install it and the two items appear in the bottom bar. There is nothing to configure.

### Build and install

```sh
cd extensions/wai-sistema
go build -o bin/wai-sistema .
```

Then in wai: Extensions, install from folder, pick this folder, and review the consent (`process`, `bar`).

### Release

Set `version` in `wai-extension.toml`, commit, then push the tag `wai-sistema-v<version>`. The `extensions` workflow builds the six packages; paste the release's `index-entry.toml` into `extensions/index.toml`.

### Tests

```sh
go vet ./... && go test -race ./...
```

## Requirements

None.

## Permissions

- `process`: runs the `wai-sistema` program that reads CPU and memory use.
- `bar`: puts the CPU and memory items in the bottom bar.

Icon: glyph adapted from Lucide, ISC licence, © Lucide Icons and Contributors
