#!/usr/bin/env bash
set -euo pipefail
timeout 530 python source/review-c71b-b/live.py "$1"
