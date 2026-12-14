import json,sys
from pathlib import Path
R=Path(__file__).resolve().parents[2];E=R/'reviews/evidence/M6-C6.3b-r3-live'
for n in sys.argv[1:]:
 q=json.loads((E/f'step{n}.json').read_text());print('STEP',n,'ERROR',q.get('error'))
 for k,v in q.items():
  if k.endswith('Measure') or k.endswith('Difference') or k in ('samples','pointer','firstMoveMs','outcome','failedPayloads','notice','injectionInstalled','baseline','closed','afterAltDrag','nextAlt','afterShiftR','saveHashes','mixedSelection'):
   print(k,json.dumps(v))
  if k in ('Arm','Hand','Background','Both drawings','Background only','extend','empty'):
   print(k,'current',v['state']['element'],'selection',v['staging'],'rows',[r for r in v['rows'] if r['selected']=='true'],'props',[r for r in v['properties'] if r.get('value') or r.get('text')])
 for st in q['checks']:
  print('STATE',st['label'],'history',st['history']['position'],'selection',st['selection']['ids'],'handles',st['canvas'].get('boneHandles'))
 if q.get('error'):print(q.get('trace'),str(q.get('diagnostic'))[:2200])
