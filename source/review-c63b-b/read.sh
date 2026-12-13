#!/usr/bin/env bash
set -e
rg -n 'parent.set|rest place|direction|parenting' '/c/Users/kaiga/Documents/SYNC/261017 toontown/spec/05_scene_planning.md'
sed -n '922,941p' '/c/Users/kaiga/Documents/SYNC/261017 toontown/spec/05_scene_planning.md'
