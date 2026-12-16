#!/usr/bin/env bash
set -euo pipefail
git.exe add source/review-c71b-r3 reviews/M7-C7.1b-review-r3.md reviews/evidence/M7-C7.1b-r3
git.exe commit -m "review: C7.1b closure step $1"
git.exe push origin review/m7-c71b-r3
