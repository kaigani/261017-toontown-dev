#!/usr/bin/env bash
set -eu
sed -n '284,290p' spec/A_command_registry.md
rg -n 'mode_set|fn.*mode|app.mode.set' crates/executor/src --glob '*.rs' | head -20
