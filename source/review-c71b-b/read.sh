#!/usr/bin/env bash
set -eu
rg -n 'Colour editor|boneColour|temporary|preferences.*colour' scripts/c43-d39-bindings.py scripts/c43-d44-flows.py | tail -65
cat desktop/src/colour/TextureProperties.tsx desktop/src/colour/TintDialog.tsx
