#!/usr/bin/env bash
set -euo pipefail
git.exe add source/review-c71b-r2 reviews/M7-C7.1b-review-r2-live.md reviews/evidence/M7-C7.1b-r2-live
git.exe commit -m "review: C7.1b round 2 live step $1"
git.exe push origin review/m7-c71b-r2
