import json, sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
for arg in sys.argv[1:]:
    p=root/'reviews/evidence/M7-C7.2b-r2-live'/('step'+arg.zfill(2)+'.json')
    if not p.exists():
        print(arg,'RUNNING');continue
    d=json.loads(p.read_text())
    print('STEP',arg,'CHECKS',len(d['assertions']),'FAILURES',[x for x in d['assertions'] if not x['pass']])
    if d.get('error'):print(d.get('trace'))
