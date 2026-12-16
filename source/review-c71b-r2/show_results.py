import json,sys
from pathlib import Path
p=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live'/('step'+sys.argv[1].zfill(2)+'.json')
d=json.loads(p.read_text())
for k,v in d.items():
 if k in ('trace','error') or (k=='assertions' and len(sys.argv)==2) or (len(sys.argv)>2 and sys.argv[2] in k):print(k,json.dumps(v,indent=1))
