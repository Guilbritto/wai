# wai-sistema

Shows your computer's CPU and memory use in wai's bottom bar: a CPU icon with its percentage and a memory icon with its percentage, updated every 2 seconds. Each turns amber from 80% and red from 90%. No card, no click.

Memory is used memory over total, as gopsutil counts it (inactive pages count as available), close to Activity Monitor's "Memory Used".

## Build and install

```sh
cd extensions/wai-sistema
go build -o bin/wai-sistema .
```

Then in wai: Extensions, install from folder, pick this folder, and review the consent (`process`, `bar`).

## Release

Set `version` in `wai-extension.toml`, commit, then push the tag `wai-sistema-v<version>`. The `extensions` workflow builds the six packages; paste the release's `index-entry.toml` into `extensions/index.toml`.

## Tests

```sh
go vet ./... && go test -race ./...
```
