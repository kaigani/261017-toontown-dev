#!/usr/bin/env bash
set -eu
python source/review-c73b-r1/checkpoint.py "$@"
git add source/review-c73b-r1 reviews/M7-C7.3b-review-r1-live.md reviews/evidence/M7-C7.3b-r1-live
git commit -m "Review C7.3b live step $1"
