#!/usr/bin/env bash
set -eu
cp source/review-c72b-r2/input.py source/review-c73b-r1/input.py
python - <<'PY'
from pathlib import Path
p=Path('source/review-c73b-r1/input.py')
s=p.read_text().replace('M7-C7.2b-r2-live','M7-C7.3b-r1-live').replace('source/review-c72b-r2/runtime','source/review-c73b-r1/runtime')
p.write_text(s,encoding='utf-8',newline='\n')
PY
sed -n '10103,10190p' scripts/c43-d39-bindings.py
sed -n '1,100p' scripts/c73b-captures.py
sed -n '1,100p' scripts/c73b-particle-views.py
