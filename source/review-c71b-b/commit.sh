#!/usr/bin/env bash
set -euo pipefail
git.exe add source/review-c71b-b reviews/M7-C7.1b-review-r1-live-b.md reviews/evidence/M7-C7.1b-r1b
git.exe commit -m "review: C7.1b live B step $1"
git.exe push origin review/m7-c71b-r1
