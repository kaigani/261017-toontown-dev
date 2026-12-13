#!/usr/bin/env bash
set -euo pipefail
cd /c/Users/kaiga/work/review/m6-c63b-r1
for step in "$@"; do
 timeout 530 /c/Python313/python.exe source/review-c63b-b/live.py "$step"
 /c/Python313/python.exe source/review-c63b-b/finish.py "$step"
 bash source/review-c63b-b/commit.sh "$step"
done
