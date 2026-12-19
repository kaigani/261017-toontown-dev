import json,sys
from pathlib import Path
p=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live'
for f in sorted(p.glob('step*.json')):
 if len(sys.argv)>2 and f.stem!='step'+sys.argv[2].zfill(2):continue
 d=json.loads(f.read_text());print(f.name,'bytes',f.stat().st_size,'checks',len(d.get('assertions',[])))
 print(d.get('trace',''))
 for a in d.get('assertions',[]):
  if not a['pass']:print('FAIL',a)
 if len(sys.argv)>1:
  v=d.get(sys.argv[1])
  if sys.argv[1]=='nativeMenu' and v:v=[x for x in v if x['label']=='Element']
  print(json.dumps(v,ensure_ascii=True,indent=1))
