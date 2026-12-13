import json, sys
from pathlib import Path
p=Path('reviews/evidence/M6-C6.3b-r1a')/('step'+sys.argv[1]+'.json')
q=json.loads(p.read_text())
print('step',q['step'],'error',q.get('error'),'dpr',q.get('dpr'))
for k,v in q.items():
    if k not in ('checks','gestures','trace','diagnostic','keymap'):
        print(k,json.dumps(v)[:2200])
for s in q['checks']:
    cv=s['canvas']
    print('\nSTATE',s['label'],'history',s['history'].get('position'),'selection',s['selection'])
    print('view',json.dumps({k:v for k,v in cv.items() if k in ('zoom','pan','cameraFrame','boneHandles','lastGesture','bones','furniture')})[:5000])
    print('rig',json.dumps(s.get('rig'))[:6000])
    print('keys',json.dumps(s.get('keys'))[:3000])
if q.get('error'):print(q.get('trace'),json.dumps(q.get('diagnostic'))[:2500])
