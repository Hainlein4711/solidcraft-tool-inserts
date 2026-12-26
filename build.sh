#!/usr/bin/env bash
# Builds the component, checks and tests the package and packs tool-inserts.zip (without tests).
# Needs: Rust with wasm32-unknown-unknown, wasm-tools, solidcraft-cli (on PATH or in $SOLIDCRAFT_CLI).
set -euo pipefail
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
(cd crate && cargo test --quiet && cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new crate/target/wasm32-unknown-unknown/release/tool_inserts.wasm -o tool-inserts/tool-inserts.wasm
"$CLI" plugin check tool-inserts
"$CLI" plugin test tool-inserts --require-cases
SOLIDCRAFT_CLI="$CLI" node scripts/check-reuse.mjs tool-inserts
rm -f tool-inserts.zip
(cd tool-inserts && zip -rq ../tool-inserts.zip plugin.json tool-inserts.wasm icons)
echo "done: tool-inserts.zip"
