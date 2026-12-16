import json,collections
from pathlib import Path
root=Path(__file__).resolve().parents[2];p=root/'reviews/evidence/M7-C7.1b-r3/step04.json';j=json.loads(p.read_text())
for key in ('requestsForty','requestsTwo'):
    print('all requests',key,dict(collections.Counter((r.get('maxSide'),r.get('ok')) for r in j[key])))
    last={}
    for r in j[key]:
        if r.get('ok') and r.get('image') in j['imageIds']:last[r['image']]=r['maxSide']
    print(key,dict(collections.Counter(last.values())),sum(side*side*4 for side in last.values()))
    if key=='requestsTwo':print('two sides',[last.get(i) for i in j['imageIds'][:2]],'hide seconds',j['hideSeconds'])
print('assertions',[(r['check'],r['pass']) for r in j['assertions']]);print('two samples',j['twoSamples'])
