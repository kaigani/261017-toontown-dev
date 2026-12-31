#!/usr/bin/env bash
set -eu
timeout 530 pnpm install --frozen-lockfile
timeout 530 npm --prefix desktop run build:diagnostics
timeout 530 cargo build --release -p tt-desktop --features m0-diagnostics,tauri/custom-protocol -j 6
