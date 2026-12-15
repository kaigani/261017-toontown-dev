import json,sys
from pathlib import Path
p=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r1b'/('step'+sys.argv[1].zfill(2)+'.json')
d=json.loads(p.read_text())
for k,v in d.items():
 if k in ('checks','ids','controls','diagnostic'):continue
 if k=='pixelSamples':v={a:{'rectangles':b.get('rectangles'),'size':b.get('size')} for a,b in v.items()}
 if 'History' in k or k=='before':v={'position':v.get('position'),'last':v.get('entries',[])[-4:]}
 print(k,json.dumps(v)[:7000])
