import json
from pathlib import Path
import numpy as np
from PIL import Image
R=Path(__file__).resolve().parents[2];E=R/'reviews/evidence/M6-C6.3b-r4-live'
q={n:json.loads((E/f'step{n}.json').read_text()) for n in range(1,5)}
def pixels(name):return np.array(Image.open(E/name).convert('RGB')).astype(int)
def bounds(mask):
 y,x=np.where(mask);return [int(x.min()),int(y.min()),int(x.max()),int(y.max())]
def masks(name):
 a=pixels(name)
 return {'fill':bounds(np.max(abs(a-147),axis=2)<=3),'selectionInk':bounds((a[:,:,0]<100)&(a[:,:,1]>100)&(a[:,:,2]>220))}
a=masks('step4-select-before.png');b=masks('step4-select-held.png')
out={'counts':{'P1':0,'P2':0,'P3':0},'manipulatorHeldReleased':q[1]['manipulatorDifference'],'manipulatorTenPointMax':q[1]['manipulatorEdge']['maximumDistance'],'selectBefore':a,'selectHeld':b,'selectBoundsDelta':{k:[y-x for x,y in zip(a[k],b[k])] for k in a},'selectHeldReleased':q[4]['selectDifference']}
states={s['label']:s for s in q[2]['checks']};base=states['before escape']
out['escapeAndUndo']={k:{'keysEqual':states[k]['keys']==base['keys'],'history':states[k]['history']['position']} for k in ('before escape','escape escaped while held','after escape','after second','after undo')}
out['escapePixels']=q[2]['escapeRestoration'];out['undoPixels']=q[2]['undoRestoration']
out['otherDrags']={k:q[3][k] for k in ('setupDifference','setupEdge','setup-afterEdge','inverseDifference','inverseEdge','forwardDifference','forwardEdge')}
held=q[4]['bone-onlyHeld'];released=q[4]['bone-onlyReleased']
out['boneOnly']={'selection':next(s['selection'] for s in q[4]['checks'] if s['label']=='bone only committed'),'heldOutlineEntries':[d['id'] for d in held['drawings'] if '#outline:' in d['id']],'releasedOutlineEntries':[d['id'] for d in released['drawings'] if '#outline:' in d['id']],'heldReleased':q[4]['bone-onlyDifference'],'visual':'Black boundary stroke only on Bob, no blue contour or Bob-sized box. The selected Hand retains its own box.'}
out['motion']={'changedHeldPixels':q[4]['motionPreviewChange'],'releasedPoint':next(p for p in q[4]['pathAfter']['points'] if p['frame']==12),'visual':'Held middle point at (785,361), 45 pixels right and 25 up; path segments preview it before release. Release resamples the curve; exact picture equality was not required.'}
out['boxVisual']='Manipulator held box encloses the bent bar; inverse and forward boxes follow their bent poses. Setup uses the section 11 last-drawing rule.'
for n in q:assert not q[n].get('error'),q[n].get('error')
assert out['manipulatorHeldReleased']['changedPixels']==0
assert out['manipulatorTenPointMax']<=3
assert all(d==[60,0,60,0] for d in out['selectBoundsDelta'].values())
assert out['escapePixels']['changedPixels']==out['undoPixels']['changedPixels']==0
assert not out['boneOnly']['heldOutlineEntries']
for k in ('setupEdge','setup-afterEdge','inverseEdge','forwardEdge'):assert q[3][k]['maximumDistance']<=3
for k in ('inverseDifference','forwardDifference'):assert q[3][k]['changedPixels']==0
out['evidenceFiles']=len(list(E.glob('*')))
out['largestEvidenceBytes']=max(p.stat().st_size for p in E.glob('*'))
assert out['largestEvidenceBytes']<300000
(E/'audit.json').write_text(json.dumps(out,indent=1,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
# All review-owned text uses the required byte format, including helper files.
paths=list((R/'source/review-c63b-r4').glob('*.py'))+list((R/'source/review-c63b-r4').glob('*.sh'))+[R/'source/review-c63b-r4/.gitignore',R/'source/review-c63b-r4/README.md',R/'reviews/M6-C6.3b-review-r4-live.md']+list(E.glob('*.json'))
for p in paths:
 data=p.read_text(encoding='utf-8-sig');p.write_text(data,encoding='utf-8',newline='\n')
 assert b'\r' not in p.read_bytes(),p
 assert all(ord(c)<128 for c in data),p
print(json.dumps({k:v for k,v in out.items() if k not in ('otherDrags',)},indent=1))
