#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
npm --prefix desktop run build:diagnostics
cargo build --release -p tt-desktop --features m0-diagnostics,tauri/custom-protocol -j 4
