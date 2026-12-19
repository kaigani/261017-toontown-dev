import json
from pathlib import Path
out=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live'
for n in (6,10,13,14,16):
 d=json.loads((out/f'step{n:02}.json').read_text());print('STEP',n)
 for k in ('706','510','713','714','716'):
  if k not in d.get('supplements',{}):continue
  s=d['supplements'][k];print('SUPPLEMENT',k)
  for a in s.get('assertions',[]):print(a)
  if k=='713':
   for key in ('rangeFollowOff','rangeFollowOn'):print(key,[{x:r[x] for x in ('id','text','disabled') if x in r} for r in s.get(key,[]) if r['id'] in ('effectPreview.caption','effectPreview.step','effectPreview.stop')])
  if k=='716':print(s.get('narrowTypeBoxes'))
 d=None
