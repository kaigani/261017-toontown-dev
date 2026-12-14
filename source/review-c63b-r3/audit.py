import json,sys
from pathlib import Path
import numpy as np
from PIL import Image
from scipy.ndimage import binary_fill_holes
R=Path(__file__).resolve().parents[2];E=R/'reviews/evidence/M6-C6.3b-r3-live'
def get(n):return json.loads((E/f'step{n}.json').read_text())
def diff(a,b):
 aa=np.array(Image.open(E/a)).astype(int);bb=np.array(Image.open(E/b)).astype(int);d=np.max(abs(aa-bb),axis=2)
 return {'changedPixels':int((d>0).sum()),'max':int(d.max())}
out={}
if (E/'step10.json').exists():
 q=get(10);out['clickBeforeHeld']=diff('step10-slop-before.png','step10-slop-held.png');out['returnHeldReleased']=diff('step10-return-held.png','step10-return-released.png')
 a,b=q['checks'][1:3];out['clickKeysEqual']=a['keys']==b['keys'];out['clickHistoryEqual']=a['history']['position']==b['history']['position']
if (E/'step5.json').exists():
 q=get(5);out['boneClickHistory']=[q[k]['history']['position'] for k in ('Arm','Hand')];out['drawingClickHistory']=[q[k]['history']['position'] for k in ('Background','Both drawings','Background only')];out['boneHistoryStart']=q['clickHistoryStart'];out['drawingHistoryStart']=q['drawingClickHistoryStart']
 for k in ('Arm','Hand','Background','Both drawings','Background only'):
  out['sync '+k]=sorted(q[k]['staging']['ids'])==sorted(r['id'][len('timeline.row.'):] for r in q[k]['rows'] if r['selected']=='true')
if (E/'step8.json').exists():
 q=get(8);out['scale']={'pointer':q['pointer'],'heldCaptureEqualsRelease':q['scaleDifference']['changedPixels']==0,'baseSceneHandleDuringHold':q['scaleHeld']['boneHandles'],'releasedHandle':q['scaleReleased']['boneHandles'],'note':'The canvas summary describes the base scene during a held preview. The held image shows the preview handle at the pointer and equals the released image.'}
if (E/'step9.json').exists():out['fastHeldReleased']=diff('step9-fast-held.png','step9-fast-released.png')
if (E/'step12.json').exists():
 q=get(12);out['escapeBeforeRestored']=diff('step12-escape-before.png','step12-escape-escaped.png');out['saveReopen']=diff('step12-saved-camera.png','step12-reopened-camera.png');out['mixedDeleteRestores']=q['beforeDelete']==q['undoRestored']
 out['creatorChangedWhileHeld']=diff('step12-creator-before.png','step12-creator-held.png');out['inverseChangedWhileHeld']=diff('step12-inverse-before.png','step12-inverse-held.png')
 out['playback']=[]
 for k in range(4):
  a=np.array(Image.open(E/f'step12-playing{k}.png').convert('RGB'));cf=q['playing'+str(k)]['cameraFrame'];a=a[round(cf[0][1])+2:round(cf[1][1])-2,round(cf[0][0])+2:round(cf[1][0])-2];ink=np.max(a,axis=2)<240;filled=binary_fill_holes(ink);paper=np.min(a,axis=2)>=250;grey=np.max(abs(a.astype(int)-147),axis=2)<=2
  out['playback'].append({'capture':k,'greyPixels':int(grey.sum()),'enclosedPaperPixels':int((filled&paper).sum())})
 out['cancel']={'firstJob':q.get('firstJob'),'cancelHit':q.get('cancelHit'),'acknowledgement':q.get('acknowledgement'),'finished':q.get('finished')}
out['evidenceFiles']=len(list(E.glob('*')));out['oversized']=[{'name':p.name,'bytes':p.stat().st_size} for p in E.glob('*') if p.stat().st_size>=300000]
for p in E.glob('*.json'):
 if p.name=='audit.json':continue
 text=p.read_text(encoding='utf-8');assert not text.startswith('\ufeff');assert '\r' not in text
 q=json.loads(text)
 if p.name.startswith('step') and p.stem[4:].isdigit():assert not q.get('error'),(p.name,q.get('error'))
print(json.dumps(out,indent=1));(E/'audit.json').write_text(json.dumps(out,indent=1)+'\n',encoding='utf-8',newline='\n')
