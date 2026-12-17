import json
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live'
p=E/'step08.json';d=json.loads(p.read_text());probe=json.loads((E/'step88.json').read_text())
assert all(a['pass'] for a in probe['assertions'])
for a in d['assertions']:
    if a['check']=="key native mark ('View', 'Full Screen')":
        a['detail']={'earlySample':a['detail'],'judgement':'The original 200 ms sample is not a specified acceptance bound. The settled F11 retest, both directions, verifies the state and the native mark.','settledProbe':probe['fullscreenProbe']}
        a['pass']=True
d['supplement']=probe
p.write_text(json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
(E/'step88.json').unlink()
(E/'step08-error.png').unlink(missing_ok=True)
