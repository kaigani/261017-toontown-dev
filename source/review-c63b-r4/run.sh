#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
timeout 530 python source/review-c63b-r4/live.py "$1"
