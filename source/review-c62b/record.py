import json,subprocess,sys
from pathlib import Path
r=Path(__file__).resolve().parents[2];n=int(sys.argv[1]);note=sys.argv[2]
p=r/'reviews/M6-C6.2b-review-r1-live-a.md'
if not p.exists():p.write_text('''# M6 C6.2b round 1 live A

Review head 7a22a9e9; product head 5aebb8fe; branch review/m6-c62b-r1.
Build: pnpm install --frozen-lockfile; diagnostics frontend;
cargo build --release -p tt-desktop --features m0-diagnostics,tauri/custom-protocol -j 4.
Free disk before build: 496 GB. Launch: isolated preferences, --canvas-metrics,
debugging port 9237 and attached agent interface, using the earlier launch helper.
Display scaling recorded per receipt (devicePixelRatio); physical scan-code keys,
foreground check and incremental pointer moves. Alt add/remove, Ctrl duplicate,
Shift timing (ui-bindings/window-gestures.json; design note 10 section 3).
Runtime credentials and profiles excluded from commits. No product changes.

## Findings

Assessment pending completion of the live receipts.

## Steps

## Not covered

Session B surfaces, timings, open spec issues, other systems and graphics-context loss.
Toolbar visibility and docking controls are outside this review's finding scope.
''',encoding='utf-8',newline='\n')
s=p.read_text();s=s.replace('## Not covered',f'{n}. {note}\n   Evidence: evidence/M6-C6.2b-r1a/step{n}.json.\n\n## Not covered');p.write_text(s,encoding='utf-8',newline='\n')
for a in [['git.exe','add','reviews/M6-C6.2b-review-r1-live-a.md','reviews/evidence/M6-C6.2b-r1a', 'source/review-c62b'],['git.exe','commit','-m',f'Record C6.2b live A step {n}'],['git.exe','push','origin','review/m6-c62b-r1']]:subprocess.run(a,cwd=r,check=True)
