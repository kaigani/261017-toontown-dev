import json,sys
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live'/f'step{int(sys.argv[1]):02}.json').read_text())
for a in d.get('assertions',[]):
 if not a['pass']:
  print(a['check']);details=a.get('detail');print(json.dumps([r for r in details if not r.get('pass')] if isinstance(details,list) else details,indent=1))
