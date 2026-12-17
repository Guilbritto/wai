#!/usr/bin/env bash
# Screenshots an extension in a scratch wai (fake HOME, fake project, nothing of the owner's).
# usage: extensions/shot.sh <extension-dir> <out.png> [VAR=value ...]
# SHOT_SETTINGS=<file>: its TOML is appended to the scratch settings.toml.
# SHOT_SEED=<dir>: copied over the scratch HOME (e.g. .config/wai/..., project/demo-app/...).
set -euo pipefail
[ $# -ge 2 ] || { echo "usage: $0 <extension-dir> <out.png> [VAR=value ...]" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
ext=$(cd "$1" && pwd)
out=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
shift 2

# Everything that needs the real HOME runs before it is swapped.
export PATH="$HOME/.cargo/bin:$PATH" CEF_PATH="$HOME/.local/share/cef"
unset GOROOT
export GOCACHE=${GOCACHE:-$(PATH="$HOME/.local/share/mise/installs/go/1.27/bin:$PATH" go env GOCACHE)}
export GOPATH=${GOPATH:-$HOME/go} GOMODCACHE=${GOMODCACHE:-$HOME/go/pkg/mod}
export PATH="$HOME/.local/share/mise/installs/go/1.27/bin:$PATH" GOTOOLCHAIN=local

(cd "$root" && cargo build -p wai --features screenshot)

fake=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && kill "$pid" 2>/dev/null || true; rm -rf "$fake"' EXIT

read -r id command perms < <(python3 -I - "$ext/wai-extension.toml" <<'PY'
import sys, tomllib
m = tomllib.load(open(sys.argv[1], "rb"))
print(m["id"], (m.get("process") or {}).get("command") or "-", ",".join(m.get("permissions", [])) or "-")
PY
)
version=$(python3 -I -c 'import sys,tomllib;print(tomllib.load(open(sys.argv[1],"rb"))["version"])' "$ext/wai-extension.toml")

conf="$fake/.config/wai"
mkdir -p "$conf/extensions"
rsync -a --exclude '.git' "$ext/" "$conf/extensions/$id/"
# A Go program goes into the scratch copy, never into extensions/.
if [ "$command" != "-" ] && [ -f "$ext/go.mod" ] && [[ $command == */* ]]; then
  (cd "$ext" && go build -o "$conf/extensions/$id/$command" .)
fi
python3 -I - "$conf/extensions.json" "$id" "$version" "$perms" <<'PY'
import json, sys
path, id, version, perms = sys.argv[1:]
granted = [] if perms == "-" else perms.split(",")
json.dump([{"id": id, "version": version, "enabled": True, "granted": granted}], open(path, "w"))
PY

# A default agent keeps the first-run Settings page closed; no update check keeps its notice out.
printf 'default_agent = "claude"\n[updates]\ncheck = false\n' > "$conf/settings.toml"

proj="$fake/project/demo-app"
mkdir -p "$proj/src"
printf '# demo-app\n' > "$proj/README.md"
printf 'fn main() {\n    println!("hello");\n}\n' > "$proj/src/main.rs"
printf '[package]\nname = "demo-app"\nversion = "0.1.0"\n' > "$proj/Cargo.toml"

[ -z "${SHOT_SETTINGS:-}" ] || cat "$SHOT_SETTINGS" >> "$conf/settings.toml"
[ -z "${SHOT_SEED:-}" ] || rsync -a "$SHOT_SEED/" "$fake/"

# A fixed prompt, so the terminal never shows the real user@host; ZDOTDIR/XDG point at the scratch HOME.
printf "PROMPT='demo@wai %%1~ %%# '\n" > "$fake/.zshrc"
printf "PS1='demo@wai \\W \\$ '\n" > "$fake/.bashrc"
unset ZDOTDIR XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME XDG_STATE_HOME

env "$@" USER=demo LOGNAME=demo HOME="$fake" ZDOTDIR="$fake" TERM=xterm-256color WAI_STATE_PATH="$fake/state.json" WAI_SHOT="$out" \
  "$root/target/debug/wai" "$proj" &
pid=$!
wait "$pid" || true
pid=
[ -s "$out" ] || { echo "no screenshot written to $out" >&2; exit 1; }
echo "$out"
