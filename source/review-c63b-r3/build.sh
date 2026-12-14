#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
mkdir -p source/review-c63b-r3/runtime
if [ ! -d desktop/node_modules ]; then pnpm install --frozen-lockfile; fi
npm --prefix desktop run build:diagnostics
cargo build --release -p tt-desktop --features m0-diagnostics,tauri/custom-protocol -j 4
