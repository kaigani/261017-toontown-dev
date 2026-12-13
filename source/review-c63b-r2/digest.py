import json,sys
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M6-C6.3b-r2-live'
for n in sys.argv[1:]:
 q=json.loads((E/f'step{n}.json').read_text());print('STEP',n,'error',q.get('error'))
 for key in ('firstJob','afterJobsClick','finished','renameDuringCancel','maxViewExportDiff','maxOverlapDarkening','overlapCandidates','bentEdgeSamples','maxOutlineDistance','deleteFocus','mixedSelection','skeletonArmSelection','savedCaptureHashes'):
  if key in q:print(key,json.dumps(q[key])[:1400])
 if 'frameKey' in q:print('frames',q['frameKey']['before']['frame'],q['frameKey']['after']['frame'])
 for key in ('beforeElements','afterDelete','restored','afterKeyDelete','keyRestored'):
  if key in q:print(key,[(e['name'],e.get('parentId'),e.get('index')) for e in q[key]['elements']])
 for st in q.get('checks',[]):
  print('state',st['label'],'history',st['history']['position'],'bones',st.get('rig',{}).get('boneCount',len(st.get('rig',{}).get('bones',[]))))
 if q.get('error'):print(q.get('trace'));print('diagnostic',q.get('diagnostic',{}).get('text'))
 if q.get('runs'):
  for r in q['runs']:
   a=r['afterJobsClick'];ev=a['events'][0];print('run',r['run'],'target',ev['id'],'seconds',(ev['t']-a['firstSeen'])/1000,'window',a['window'])
