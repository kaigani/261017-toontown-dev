import json,sys
from pathlib import Path
p=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r1b'/('step'+sys.argv[1].zfill(2)+'.json')
d=json.loads(p.read_text())
for k,v in d.items():
 if k in ('checks','ids','controls','diagnostic'):continue
 if k=='pixelSamples':v={a:{'rectangles':b.get('rectangles'),'size':b.get('size')} for a,b in v.items()}
 if isinstance(v,dict) and 'entries' in v:v={'position':v.get('position'),'last':v.get('entries',[])[-4:]}
 if isinstance(v,list) and v and isinstance(v[0],dict) and 'rect' in v[0]:v=[{kk:vv for kk,vv in row.items() if kk in ('id','text','value','disabled','rect')} for row in v if row.get('value') is not None or row.get('id','').endswith(('.line','.size'))]
 print(k,json.dumps(v)[:7000])
