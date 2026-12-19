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
d=json.loads((out/'step10.json').read_text());print('WAIT KEYS',list(d));print('BOB',[(k,v) for k,v in d.items() if 'bob' in k.lower()]);print('WAIT SAMPLE',d.get('waitingSamples',[])[:3])
d=json.loads((out/'step06.json').read_text());print('TYPE KEYS',list(d));print('NATURE SAMPLE',str(d.get('nature'))[:1500])
print('TYPES',str(d.get('types'))[:3500]);print('FACTS',str(d.get('facts'))[:1000])
d10=json.loads((out/'step10.json').read_text());clock=d10['BobEditClock'];rows=[r for r in d10['waitingSamples'] if r['t']>=clock['at']];print('AFTER BOB',rows[:4])
d=json.loads((out/'step14.json').read_text());print('CLOSED PREVIEW',[(r['id'],r.get('disabled'),r.get('title'),r.get('text')) for r in d['supplements']['714'].get('closedPreview',[]) if r['id'] in ('effectPreview.render','effectPreview.caption','effectPreview.clear')])
