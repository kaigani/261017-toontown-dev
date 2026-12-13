import importlib.util, json, math, sys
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
if n==23 and not q.get('error'):
    held=next(s for s in q['checks'] if s['label']=='deleted-held');released=next(s for s in q['checks'] if s['label']=='released')
    if q.get('deleteSucceeded'):
        q['assessment']={'rigUnchangedByRelease':held['rig']==released['rig'],'keysUnchangedByRelease':held['keys']==released['keys'],'historyUnchangedByRelease':held['history']['position']==released['history']['position'],'answersAfterRelease':bool(released['app'])}
    else:
        q['assessment']={'deletionScenarioExecuted':False,'cause':q['deleteAttempt']['error'],'answersAfterRelease':bool(released['app']),'otherBoneKeysUnchanged':all(held['keys'][k]==released['keys'][k] for k in ('Arm','Finger','Leg'))}
    p.write_text(json.dumps(q,indent=2)+'\n',encoding='utf-8',newline='\n');print('ASSESSMENT',q['assessment'])
if n in (19,20,22) and not q.get('error'):
    root=Path(__file__).resolve().parents[2]
    sp=importlib.util.spec_from_file_location('raster',root/'scripts/c63b-skin-raster.py');m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m)
    for key,result in list(q.items()):
        if not key.endswith('Comparison'):continue
        if result.get('cameraGuideExcludedPx')==1:
            print('EDGE',key,result['edgeHausdorffChebyshevPx']);continue
        label=key[:-10];vp=p.parent/f'step{n}-{label}.png';kp=p.parent/f'step{n}-{label}-export.png'
        w,h,vr=m.decode_png(vp.read_bytes());_,_,kr=m.decode_png(kp.read_bytes());vm,_=m.coverage(w,h,vr);km,_=m.coverage(w,h,kr)
        if result['kernelOnBorder']==0:
            for y in range(h):
                for x in range(w):
                    if x in (0,w-1) or y in (0,h-1):vm[y][x]=False
        vd=m.edge_distance(vm);kd=m.edge_distance(km)
        result['edgeHausdorffChebyshevPx']=max(max((kd[y][x] for y in range(h) for x in range(w) if vd[y][x]==0),default=0),max((vd[y][x] for y in range(h) for x in range(w) if kd[y][x]==0),default=0))
        print('EDGE',label,result['edgeHausdorffChebyshevPx'])
    p.write_text(json.dumps(q,indent=2)+'\n',encoding='utf-8',newline='\n')
