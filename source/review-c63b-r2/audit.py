import json,math
from pathlib import Path
from PIL import Image,ImageChops
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M6-C6.3b-r2-live'
def q(n):return json.loads((E/f'step{n}.json').read_text())
def same(n,a,b):return ImageChops.difference(Image.open(E/f'step{n}-{a}.png').convert('RGB'),Image.open(E/f'step{n}-{b}.png').convert('RGB')).getbbox() is None
checks={
 'held equals release':same(1,'body-held','body-release'),
 'escape restores':same(2,'before','escaped') and same(2,'before','body-release') and q(2)['historyDelta']==0,
 'tip held equals release':same(3,'tip-held','tip-release'),
 'Top press no preview':same(9,'before','top-held') and same(9,'before','top-release'),
 'colour one step':next(s for s in q(14)['checks'] if s['label']=='colour closed')['history']['position']-next(s for s in q(14)['checks'] if s['label']=='before colour')['history']['position']==1,
 'cancel responsive':q(16)['frameKey']['after']['frame']==q(16)['frameKey']['before']['frame']+1 and q(16)['renameDuringCancel']['name']=='Background renamed',
 'three first-second clicks':all(r['afterJobsClick']['window'] and r['afterJobsClick']['events'][0]['id']=='status.jobs' and 0<r['afterJobsClick']['events'][0]['t']-r['afterJobsClick']['firstSeen']<1000 for r in q(17)['runs']),
 'large-skin frame key':q(18)['frameKey']['after']['frame']==q(18)['frameKey']['before']['frame']+1,
 'ten fold samples':len(q(19).get('overlapSamples',[]))==10 and q(19).get('maxViewExportDiff',999)<=4 and q(19).get('maxOverlapDarkening',999)<=4,
 'ten outline points':len(q(20).get('bentEdgeSamples',[]))==10 and q(20).get('maxOutlineDistance',999)<=3,
 'five deletion captures in second':all(q(23)['captureTime'+str(i)]<1 for i in range(5)),
 'regression one undo':q(24)['historyDelta']==1,
 'save reopen image':q(24)['savedCaptureHashes'][0]==q(24)['savedCaptureHashes'][1]
}
for name,ok in checks.items():print('PASS' if ok else 'FAIL',name)
(E/'audit.json').write_text(json.dumps(checks,indent=1)+'\n',encoding='utf-8',newline='\n')
