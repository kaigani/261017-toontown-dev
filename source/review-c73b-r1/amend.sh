#!/usr/bin/env bash
set -eu
git rm -r --cached --quiet -- source/review-c73b-r1/runtime
git add source/review-c73b-r1/.gitignore
git commit --amend --no-edit --quiet
git status --short
