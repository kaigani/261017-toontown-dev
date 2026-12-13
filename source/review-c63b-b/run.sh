#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
timeout 530 /c/Python313/python.exe source/review-c63b-b/live.py "$@"
