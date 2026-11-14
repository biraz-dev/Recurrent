#!/usr/bin/env sh
# Build the browser version into target/web/.
#
#   scripts/build-web.sh              compile, then lay out the page
#   scripts/build-web.sh --page-only  after editing web/: lay out the page
#                                     again beside the wasm already built
#
# WEB_OUT=dir puts the build somewhere other than target/web.
#
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <same as wasm-bindgen in Cargo.lock>
#
# No wasm-opt pass: older binaryen releases (e.g. Ubuntu's 108) break
# wasm-bindgen's reference table ("WebAssembly.Table.grow(): failed to grow").
set -eu
cd "$(dirname "$0")/.."

profile="${PROFILE:-web-release}"
out="${WEB_OUT:-target/web}"

if [ "${1:-}" != --page-only ]; then
  cargo build -p zrpg --target wasm32-unknown-unknown --profile "$profile"

  rm -rf "$out"
  mkdir -p "$out"
  wasm-bindgen --target web --no-typescript --remove-name-section \
    --out-dir "$out" --out-name zrpg \
    "target/wasm32-unknown-unknown/$profile/zrpg.wasm"
fi
if [ ! -f "$out/zrpg_bg.wasm" ]; then
  echo "build-web.sh: no $out/zrpg_bg.wasm; build it first (without --page-only)" >&2
  exit 1
fi

# The page and everything beside it: the icons and the web manifest.
cp -R web/. "$out/"

# Stamp the build into the page: the commit (marked "-dirty" when tracked
# files have changes), its date, and the wasm's size in bytes, which the
# loading bar counts against (a compressed response's Content-Length is
# smaller). The page versions the script and wasm URLs with the commit, so
# a cached page never runs with another deploy's files.
hash=$(git rev-parse --short HEAD 2>/dev/null || echo dev)
if [ "$hash" != dev ] && [ -n "$(git status --porcelain --untracked-files=no 2>/dev/null)" ]; then
  hash="$hash-dirty"
fi
date=$(git log -1 --format=%cs 2>/dev/null || true)
bytes=$(wc -c < "$out/zrpg_bg.wasm" | tr -d ' ')
sed "s|const BUILD = { hash: \"dev\", date: \"\", bytes: 0 };|const BUILD = { hash: \"$hash\", date: \"$date\", bytes: $bytes };|" \
  web/index.html > "$out/index.html"
if ! grep -q "const BUILD = { hash: \"$hash\", date: \"$date\", bytes: $bytes };" "$out/index.html"; then
  echo "build-web.sh: web/index.html has no BUILD line to stamp" >&2
  exit 1
fi

echo "Built $out ($(du -sh "$out" | cut -f1), build $hash, wasm $bytes bytes). Serve it with:"
echo "  python3 -m http.server --directory $out 8000"
