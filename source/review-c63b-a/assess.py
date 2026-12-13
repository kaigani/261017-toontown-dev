import json, math, sys
from pathlib import Path
n=int(sys.argv[1]);p=Path(f'reviews/evidence/M6-C6.3b-r1a/step{n}.json');q=json.loads(p.read_text())
print('STEP',n,'error',q.get('error'),'assertions',q.get('assertions'))
for k,v in q.items():
    if k.endswith('Comparison') or k in ('expectedSweepDegrees','twoDragUndoSteps','nativeMenu','nextKeyTool','boneManipulateCursor','boneCreateCursor'):
        print(k,v)
for s in q['checks']:
    print(s['label'],'frame',s['app'].get('frame'),'history',s['history'].get('position'),'handles',[(h['kind'],h['at']) for h in s['canvas'].get('boneHandles',[])])
    if n in (140,23):print('notice',json.dumps(s.get('text')), 'gesture',json.dumps(s['canvas'].get('lastGesture')))
    for b in s.get('rig',{}).get('bones',[]):
        print(b['name'],'parent',b.get('parentBoneId'),'rest',b['rest'],'current',b['current'],'zone',b['influence'])
    print('keys',{k:v['keys'] for k,v in s.get('keys',{}).items()})
if n==10 and not q.get('error'):
    first=q['checks'][0];arm=first['rig']['bones'][0];av=next(b for b in first['canvas']['bones'] if b['boneId']==arm['id']);scale=80
    centre=[av['root'][0]-arm['rest']['x']*scale,av['root'][1]+arm['rest']['y']*scale]
    sent=q['gestures'][-1]['sentTo'];target=[(sent[0]-centre[0])/scale,(centre[1]-sent[1])/scale]
    finger=next(b for b in q['checks'][-1]['rig']['bones'] if b['name']=='Finger')['current']['tipWorld'];err=math.dist(target,[finger['x'],finger['y']])
    q['assessment']={'expectedTargetFields':target,'tipErrorFields':err};p.write_text(json.dumps(q,indent=2)+'\n',encoding='utf-8',newline='\n');print('ASSESSMENT',q['assessment'])
if q.get('error'):print(q.get('trace'),q.get('diagnostic'))
