#!/bin/sh
# Builds the page (web/dist), then the program that serves it, with the page
# inside it: target/release/excalidraw-local.
set -eu
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
cd web
[ -d node_modules ] || npm ci --ignore-scripts --no-audit --no-fund
npm run build
cd ..
cargo build --release
