import json,sys
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live'/f'step{int(sys.argv[1]):02}.json').read_text())
for r in d.get('diagnostic',[]):
 if sys.argv[2] in r['id']:print(json.dumps(r,ensure_ascii=True))
