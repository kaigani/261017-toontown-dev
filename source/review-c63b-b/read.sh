#!/usr/bin/env bash
set -e
rg -n 'id:|rotation|static' desktop/src/panels/TransformFields.tsx
rg -n 'drop|skin' scripts/c51b-timing-three-way.py
