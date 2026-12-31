import json
from pathlib import Path
OUT=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r1b'
def compact(v):
 if isinstance(v,list):return [compact(x) for x in v]
 if not isinstance(v,dict):return v
 v={k:compact(x) for k,x in v.items() if k!='metrics'}
 if isinstance(v.get('lastGesture'),dict):
  g=v['lastGesture'];ev=g.pop('events',[])
  if ev:g['firstEvent']=ev[0];g['lastEvent']=ev[-1]
 return v
for p in OUT.glob('*.json'):
 d=json.loads(p.read_text());s=json.dumps(compact(d),indent=2)+'\n';p.write_text(s,encoding='utf-8',newline='\n')
d=json.loads((OUT/'step26.json').read_text())
print({name:len(d[name+'Summary'].get('fillHandles',[])) for name in ('Fade','Glow','Tex','Red')});print('empty',len(d['emptySummary'].get('fillHandles',[])))
