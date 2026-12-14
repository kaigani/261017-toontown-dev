import json,subprocess,sys
from pathlib import Path
R=Path(__file__).resolve().parents[2]
P=R/'reviews/M6-C6.3b-review-r3-live.md'
E=R/'reviews/evidence/M6-C6.3b-r3-live'
n=int(sys.argv[1]);q=json.loads((E/f'step{n}.json').read_text())
if len(sys.argv)==2:
 for k,v in q.items():
  if k not in ('checks','gestures','diagnostic'):print(k,json.dumps(v)[:6500])
 for st in q['checks']:print('STATE',st['label'],'history',st['history']['position'],'selection',st['selection'],'app',st['app'],'handles',st['canvas'].get('boneHandles'))
 if q.get('error'):print(q.get('diagnostic'))
else:
 note=json.loads((Path(__file__).parent/'notes.json').read_text())[str(n)] if sys.argv[2]=='commit' else sys.argv[2]
 if not P.exists():P.write_text('''# M6 C6.3b round 3 live review

Head tested: 382ae7a0; product code 153af04d. Branch review/m6-c63b-r3.
Diagnostics frontend and release application rebuilt once for this head.
Launch: target/release/toontown.exe with isolated user directory, agent HTTP,
discovery and canvas metrics; page debugging port 9237. Fresh launch per step.
Only the owned application process is stopped. Git Bash; free disk above 120 GB.
Foreground checked before real input, physical scan-code keys, incremental
pointer moves, twelve-move drags and one-second held endpoints.
Camera scale read from its bone overlay coordinates against Arm's two-field length.
Display DPI and pixel ratio are in each step's evidence.
Evidence: reviews/evidence/M6-C6.3b-r3-live/. Harness: source/review-c63b-r3/.

## Findings

Session in progress.

## Steps

''',encoding='utf-8',newline='\n')
 with P.open('a',encoding='utf-8',newline='\n') as f:f.write(f'{n}. {note}\n   Evidence: step{n}.json and its named captures.\n\n')
 for args in (['git.exe','add','source/review-c63b-r3','reviews/M6-C6.3b-review-r3-live.md','reviews/evidence/M6-C6.3b-r3-live'],['git.exe','commit','-m',f'review: C6.3b round 3 live step {n}'],['git.exe','push','origin','review/m6-c63b-r3']):subprocess.run(args,cwd=R,check=True)
