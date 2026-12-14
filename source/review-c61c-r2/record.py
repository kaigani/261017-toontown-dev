import json,subprocess,sys
from pathlib import Path
R=Path(__file__).resolve().parents[2];n=int(sys.argv[1]);text=sys.argv[2]
p=R/'reviews/M6-C6.1c-review-r2-live.md'
if not p.exists():p.write_text('''# M6 C6.1c round 2 live review

Starting review head 2e393a1c; product head 8f58dd36.
Branch review/m6-c61c-r2. Only review and harness additions permitted.
Build: diagnostics frontend; cargo build --release -p tt-desktop
--features m0-diagnostics,tauri/custom-protocol -j 4.
Free disk before build 507 GB. Fresh isolated preferences and attached agent
interface per step; canvas metrics and debugging port 9237.
Physical scan-code keys, foreground checks before input, incremental pointer moves.
Display scaling is recorded as dpr in each step's evidence.

## Findings

No confirmed findings yet. This is an in-progress review, not a clean bill.

## Steps

''',encoding='utf-8',newline='\n')
with p.open('a',encoding='utf-8',newline='\n') as f:f.write(f'{n}. {text}\n\n')
subprocess.run(['git.exe','add','reviews/M6-C6.1c-review-r2-live.md','reviews/evidence/M6-C6.1c-r2','source/review-c61c-r2'],cwd=R,check=True)
subprocess.run(['git.exe','commit','-m',f'Record C6.1c round 2 live step {n}'],cwd=R,check=True)
subprocess.run(['git.exe','push','origin','review/m6-c61c-r2'],cwd=R,check=True)
