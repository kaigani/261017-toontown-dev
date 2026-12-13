import json, sys
from pathlib import Path
p=Path('reviews/evidence/M6-C6.3b-r1a')/('step'+sys.argv[1]+'.json')
q=json.loads(p.read_text())
print('step',q['step'],'error',q.get('error'),'dpr',q.get('dpr'))
for k,v in q.items():
    if k not in ('checks','gestures','trace','diagnostic','keymap','selectionMisses'):
        print(k,json.dumps(v)[:2200])
for s in q['checks']:
    cv=s['canvas']
    print('\nSTATE',s['label'],'history',s['history'].get('position'),'selection',s['selection'])
    print('handles',json.dumps(cv.get('boneHandles')),'gesture',json.dumps(cv.get('lastGesture',{}).get('commands')))
    print('rig',json.dumps([{k:b[k] for k in ('name','parentBoneId','rest','current','influence')} for b in s.get('rig',{}).get('bones',[])])[:4000])
    print('keys',json.dumps(s.get('keys'))[:3000])
if q.get('error'):print(q.get('trace'),json.dumps(q.get('diagnostic'))[:2500])
