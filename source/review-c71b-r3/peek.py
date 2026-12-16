import json,sys
from pathlib import Path
p=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r3'/('step'+sys.argv[1].zfill(2)+'.json')
j=json.loads(p.read_text())
if len(sys.argv)>2:
    for k in sys.argv[2:]:print(k,json.dumps(j.get(k),ensure_ascii=True))
else:
    print('error',j.get('error'));print('failed',[r for r in j.get('assertions',[]) if not r['pass']]);print('keys',list(j));print('trace',str(j.get('trace',''))[-2600:])
