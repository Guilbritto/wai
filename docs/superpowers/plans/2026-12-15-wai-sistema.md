# wai-sistema Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A first-party wai extension with two bottom-bar items: a `cpu` icon with the CPU % and a `memory-stick` icon with the memory %.

**Architecture:** One Go program that speaks line-delimited JSON-RPC 2.0 on stdio (same shape as `wai-usage`'s `main.go`). After `initialize` it samples every 2 s with gopsutil and sends one `item/update` per item.

**Tech Stack:** Go 1.27, `github.com/shirou/gopsutil/v4` (checked on 2026-12-15: v4.26.11 builds with `CGO_ENABLED=0` for darwin, linux and windows on amd64 and arm64).

**Spec:** `docs/superpowers/specs/2026-12-15-wai-sistema-design.md`

## Global Constraints

- Manifest: `id = "wai-sistema"`, `name = "Sistema"`, `version = "0.1.0"`, `api = "1.3"`, `permissions = ["process", "bar"]`, `process.command = "bin/wai-sistema"`.
- Items: `cpu` (bar `bottom`, title `CPU`, icon `cpu`) and `memory` (bar `bottom`, title `Memory`, icon `memory-stick`).
- Text is the rounded percentage only (`23%`). No `card`, no `tooltip`.
- Tone `warning` at 80% or more, `danger` at 90% or more, otherwise no `tone` key. The threshold uses the rounded value, so the text and the colour always agree.
- It must build with `CGO_ENABLED=0` for all six platforms (the extension CI cross-builds on ubuntu).
- Logs go to stderr only; stdout carries only protocol lines.
- Commits are `chore:` (extensions never trigger a wai release), with no scope and no Co-Authored-By.
- Go locally: `unset GOROOT; mise exec go@1.27 -- go …`.

## Review Focus

1. **First reading.** gopsutil's first `cpu.Percent(0, false)` call has no previous sample. Prime it once before the loop, so the first value shown is a real 2 s reading and not 0% or the average since boot.
2. **A failed read.** If a sample fails, log it to stderr and send nothing on that tick. wai keeps the last value drawn. Never send `0%` or crash.
3. **wai stops the extension** (quit, disable) by closing stdin. `serve` returns on EOF and the process exits.
4. **Requests besides `initialize`** (`item/action` when the user clicks an item, anything unknown): answer them (`-32601` for unknown, `null` for `item/action`) so wai's queue never fills.
5. **Concurrent writes.** The ticker and the reader both write to stdout, so every write goes through one mutex and no lines interleave (`go test -race`).

---

### Task 1: The extension

**Files:**
- Create: `extensions/wai-sistema/wai-extension.toml`
- Create: `extensions/wai-sistema/go.mod`, `extensions/wai-sistema/go.sum` (`module wai-sistema`, `go 1.27.0`, gopsutil v4)
- Create: `extensions/wai-sistema/main.go`
- Create: `extensions/wai-sistema/main_test.go`
- Create: `extensions/wai-sistema/README.md` (what it shows, build and install from folder, the Release line as in `wai-rotinas`)
- Modify: `.gitignore` (add `extensions/wai-sistema/bin/` next to `extensions/wai-rotinas/bin/`)

**Interfaces:**
- Produces:
  - `func item(id, icon string, pct float64) map[string]any`: `{"item": id, "icon": icon, "text": "<rounded>%", "tone"?: "warning"|"danger"}`
  - `type sampler func() (cpu, mem float64, err error)`
  - `func serve(in io.Reader, out io.Writer, sample sampler, every time.Duration)`: answers requests, starts the ticker after `initialize`, returns on EOF of `in`
  - `func sampleSystem() (cpu, mem float64, err error)`: `cpu.Percent(0, false)[0]` and `mem.VirtualMemory().UsedPercent`
  - `main`: primes `cpu.Percent(0, false)` once, then `serve(os.Stdin, os.Stdout, sampleSystem, 2*time.Second)`

- [ ] **Step 1: Write the failing tests** in `main_test.go`

```go
func TestItem(t *testing.T) {
	cases := []struct {
		pct  float64
		text string
		tone any // nil = no tone key
	}{
		{0, "0%", nil}, {79.4, "79%", nil}, {79.5, "80%", "warning"},
		{89.4, "89%", "warning"}, {89.5, "90%", "danger"}, {100, "100%", "danger"},
	}
	for _, c := range cases {
		got := item("cpu", "cpu", c.pct)
		// assert got["item"] == "cpu", got["icon"] == "cpu", got["text"] == c.text,
		// got["tone"] == c.tone (absent when nil); no "card" or "tooltip" keys
	}
}

func TestServe(t *testing.T) {
	// in: an io.Pipe. out: a mutex-guarded line sink (like wai-usage's main_test.go sink).
	// sample: fails on its first call, then returns (23.4, 71.6, nil).
	// every: 10 * time.Millisecond.
	// 1. write {"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}
	//    -> first line is {"jsonrpc":"2.0","id":0,"result":{}}
	// 2. the next two item/update params are item("cpu","cpu",23.4) and item("memory","memory-stick",71.6)
	//    (the failed first sample sent nothing)
	// 3. write {"jsonrpc":"2.0","id":7,"method":"item/action","params":{"item":"cpu"}} -> a response with id 7, result null
	// 4. write {"jsonrpc":"2.0","id":8,"method":"nope"} -> a response with id 8, error code -32601
	// 5. close the pipe's writer -> serve returns within 1 s
}
```

- [ ] **Step 2: Run the tests and check they fail**

Run: `cd extensions/wai-sistema && unset GOROOT && mise exec go@1.27 -- go test ./...`
Expected: FAIL (`undefined: item`, `undefined: serve`)

- [ ] **Step 3: Implement `main.go` and the manifest** with the Interfaces above and the Global Constraints. Copy the read loop and the locked `write` from `~/Project/Guilherme/wai-usage/main.go` (`serve`, `server.write`), without the HTTP and scheduler parts. A ticker goroutine starts on `initialize` and stops when `serve` returns. Header comment on `main.go` in the `wai-usage` style.

- [ ] **Step 4: Run the tests and the cross-builds**

Run: `go vet ./... && go test -race ./...` → PASS
Run: `for t in darwin/arm64 darwin/amd64 linux/amd64 linux/arm64 windows/amd64 windows/arm64; do CGO_ENABLED=0 GOOS=${t%/*} GOARCH=${t#*/} go build -o /dev/null . || echo FAIL $t; done` → no `FAIL`
Run: `go build -o bin/wai-sistema . && (printf '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}\n'; sleep 5) | bin/wai-sistema` → the `initialize` response, then `item/update` lines for `cpu` and `memory` every 2 s, with values close to Activity Monitor's

- [ ] **Step 5: Commit**

```bash
git add .gitignore extensions/wai-sistema docs/superpowers/specs/2026-12-15-wai-sistema-design.md docs/superpowers/plans/2026-12-15-wai-sistema.md
git commit -m "chore: add wai-sistema, CPU and memory in the bottom bar"
```

### Task 2: Check it in wai

- [ ] **Step 1:** In the running wai: Extensions, install from folder, `extensions/wai-sistema`. The consent lists `process` and `bar`.
- [ ] **Step 2:** The bottom bar shows `[cpu icon] N%` and `[memory icon] N%`, changing every 2 s, with no card on hover. Memory is within a few points of Activity Monitor's "Memory Used". If it is far off, report the two numbers to the owner and stop; do not change the formula on your own.
- [ ] **Step 3:** Disable the extension: the items disappear and no `wai-sistema` process is left (`pgrep -f bin/wai-sistema` prints nothing).

### Task 3: Release (only after the owner says to)

- [ ] **Step 1:** Fast-forward `development` and `main` from the worktree as the repo's `CLAUDE.md` describes, then `git tag wai-sistema-v0.1.0 && git push origin wai-sistema-v0.1.0`. The `extensions` workflow builds the six packages.
- [ ] **Step 2:** Paste the release's `index-entry.toml` into `extensions/index.toml`, commit `chore: list wai-sistema 0.1.0 in the official index`, push.
