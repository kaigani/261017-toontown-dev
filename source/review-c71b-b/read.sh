#!/usr/bin/env bash
set -eu
rg -n -A30 -B4 'def window_handle' scripts/c43-d39-bindings.py
cat desktop/src/colour/useColourEditor.ts
