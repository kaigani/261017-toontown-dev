import json, subprocess, sys
from pathlib import Path
R=Path(__file__).resolve().parents[2]
E=R/'reviews/evidence/M6-C6.3b-r4-live'
P=R/'reviews/M6-C6.3b-review-r4-live.md'
n=int(sys.argv[1]);q=json.loads((E/f'step{n}.json').read_text())
if len(sys.argv)==2:
 for k,v in q.items():
  if k not in ('checks','gestures','diagnostic') and not k.endswith(('Held','Released')):print(k,json.dumps(v)[:4500])
 for st in q['checks']:print('STATE',st['label'],'history',st['history']['position'],'keys',st.get('keys'))
else:
 assert P.exists()
 for p in E.glob('*'):
  assert p.stat().st_size<300000,p
 for args in (['git.exe','add','source/review-c63b-r4','reviews/M6-C6.3b-review-r4-live.md','reviews/evidence/M6-C6.3b-r4-live'],['git.exe','commit','-m',f'review: C6.3b round 4 live step {n}'],['git.exe','push','origin','review/m6-c63b-r4']):subprocess.run(args,cwd=R,check=True)
