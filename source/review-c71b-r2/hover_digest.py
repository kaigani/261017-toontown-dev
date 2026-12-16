import json
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live/step25.json').read_text())
for r in d['disabledHovers']:print(json.dumps({'state':r['state'],'id':r['id'],'reason':r['title'] or r['shownText'][-300:]},ensure_ascii=True))
