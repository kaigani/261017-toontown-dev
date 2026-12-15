#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m7-c71b-r1
git.exe add source/review-c71b-a reviews/M7-C7.1b-review-r1-live-a.md reviews/evidence/M7-C7.1b-r1a
git.exe commit -m "review: C7.1b live A step $1"
git.exe push origin review/m7-c71b-r1
