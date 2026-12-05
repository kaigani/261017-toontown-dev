import json
from pathlib import Path
d=json.loads(Path('reviews/evidence/M6-C6.1c-r3/step6.json').read_text())
for x in d['checks']:
 print(x['action'])
 for k in ['state','before','after','node']:
  y=x.get(k)
  if y:print(k,{a:y[a] for a in ['selection','static','history','rev'] if a in y})