#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
timeout 530 pnpm install --frozen-lockfile
timeout 530 npm --prefix desktop run build:diagnostics
timeout 530 cargo build --release -p tt-desktop --features m0-diagnostics,tauri/custom-protocol -j 4
