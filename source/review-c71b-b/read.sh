#!/usr/bin/env bash
set -eu
rg -n -i '100.*drawing|drawing.*100|drawing.*scene.*unit|units.*field' docs/canvas-format.md reviews/M7-design-edit-texture.md spec/02_drawing.md crates/executor/src/scene* crates/executor/src/drawing* | head -30
