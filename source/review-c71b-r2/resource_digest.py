import json,collections
from pathlib import Path
p=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live/step19.json';d=json.loads(p.read_text())
print('requests by side',dict(collections.Counter(r['maxSide'] for r in d['imageLoads'] if 'image' in r)))
for view in ('drawingView','cameraView'):
 v=d.get(view+'Usability',{});print(view,v.get('lastGesture',{}).get('status'),v.get('selection'))
