#!/usr/bin/env bash
set -eu
rg -n 'name: "project.create"|name: "scene' crates/registry/src/inventory.rs | head -35
sed -n '100,140p' desktop/src/timeline/menus.ts
rg -n 'particle|Particle' desktop/src/shell/menu* desktop/src/menus/*
sed -n '295,320p' reviews/M7-design-particles-window.md
rg -n 'def record|def sent' scripts/c43-d39-bindings.py
