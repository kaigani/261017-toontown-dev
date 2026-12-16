import json
from pathlib import Path
out=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r3'
for name in ('step06.json','step606.json'):
    target=out/name;j=json.loads(target.read_text(encoding='utf-8'))
    j['captures']=[p for p in j.get('captures',[]) if (out/p).is_file()]
    target.write_text(json.dumps(j,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
