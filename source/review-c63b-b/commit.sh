#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
git.exe add source/review-c63b-b reviews/M6-C6.3b-review-r1-live-b.md reviews/evidence/M6-C6.3b-r1b
git.exe commit -m "review: C6.3b live B step $1"
git.exe push origin review/m6-c63b-r1
