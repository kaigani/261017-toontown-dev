import json
from pathlib import Path
R=Path(__file__).resolve().parents[2];P=R/'reviews/evidence/M6-C6.3b-r1b';runs=[]
for n in range(231,236):
 q=json.loads((P/f'step{n}.json').read_text());assert not q.get('error'),q.get('error')
 a=q['afterPointer'];e=next(e for e in a['events'] if e['type']=='click')
 delay=(e['time']-a['firstSeen'])/1000
 assert delay<2
 assert q['cancelledUI']['notice']=='Skin deformation cancelled';assert q['cancelledCanvas']['drawn']>0
 runs.append({'launch':n-230,'domOpened':q['openedByPointer'],'clickRecipient':e.get('id',e.get('tag')),'eventJobsRect':e.get('jobsRect'),'beforeJobsRect':q['beforeClick']['rect'],'clickXY':[e['x'],e['y']],'visibleCancelHit':q['cancelGeometry']['hit'],'clickAfterFirstVisibleJobSeconds':delay,'cancelledNotice':q['cancelledUI']['notice'],'drawn':q['cancelledCanvas']['drawn'],'evidence':f'step{n}.json'})
out={'step':23,'checks':[],'runs':runs,'domOpened':sum(r['domOpened'] for r in runs),'visibleOpened':sum(str(r['visibleCancelHit']).startswith('jobsWindow.cancel.') for r in runs)}
(P/'step23.json').write_text(json.dumps(out,indent=1)+'\n',encoding='utf-8',newline='\n');print(out)
