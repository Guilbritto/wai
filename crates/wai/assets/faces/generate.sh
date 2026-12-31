#!/bin/sh
# generate.sh <avatar renderer> [Chrome]: draws every face of faces.js into this folder. The renderer
# is the folder with src/avatar and node_modules; the drawing needs WebGL, so it runs in a headless
# Chrome with a profile of its own.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
renderer=$(cd "$1" && pwd)
chrome=${2:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

"$renderer/node_modules/.bin/esbuild" "$here/faces.js" --bundle --loader:.png=dataurl \
  "--alias:renderer=$renderer/src" "--outfile=$tmp/page.js" --log-level=warning
echo '<!doctype html><meta charset=utf-8><body><script src="page.js"></script>' > "$tmp/page.html"
"$chrome" --headless=new "--user-data-dir=$tmp/profile" --no-first-run --disable-extensions \
  --disable-background-networking --disable-component-update --disable-sync \
  --dump-dom "file://$tmp/page.html" > "$tmp/out.html" 2> "$tmp/chrome.log"

# The page leaves a line per picture, its name and its bytes in base64, and then how many they are.
grep -E '^[a-z]+_[a-z]+ [A-Za-z0-9+/=]+$' "$tmp/out.html" > "$tmp/pictures" || true
drawn="$(wc -l < "$tmp/pictures" | tr -d ' ') pictures"
if ! grep -qx "$drawn" "$tmp/out.html"; then
  tail -5 "$tmp/chrome.log" >&2
  echo "the page did not draw every picture" >&2
  exit 1
fi
while read -r name bytes; do
  echo "$bytes" | base64 -d > "$here/$name.webp"
done < "$tmp/pictures"
echo "$drawn"
