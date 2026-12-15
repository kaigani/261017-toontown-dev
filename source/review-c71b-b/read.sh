#!/usr/bin/env bash
set -eu
rg -n 'preferences|colourChooser|colour.tintOffset|textureProperties' scripts/c43-d44-flows.py | tail -70
rg -n 'anim.skeleton.create|element.transform.set|drawing.lock|preferences|view.*mode|camera.*mode' spec/A_command_registry.md | head -60
rg -n 'bone_page|current.*skeleton|properties.*tab' scripts/c43-d39-bindings.py | tail -30
rg -n 'temporary.select|temporarySelect|select.*Control|Control.*select' crates/gesture desktop/src scripts/c43-d39-bindings.py
