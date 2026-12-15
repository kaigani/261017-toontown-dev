#!/usr/bin/env bash
set -eu
rg -n 'const id|id=|category' desktop/src/prefs/PreferencesDialog.tsx | tail -35
