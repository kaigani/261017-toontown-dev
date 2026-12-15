#!/usr/bin/env bash
set -eu
sed -n '260,310p' scripts/c43-d39-bindings.py
rg -n -B8 -A8 'data-tt-id=|data-tt-role=' desktop/src/canvas/CanvasView.tsx | tail -65
