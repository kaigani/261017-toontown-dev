import json,sys
from pathlib import Path
from PIL import Image,ImageChops
R=Path(__file__).resolve().parents[2];E=R/'reviews/evidence/M6-C6.3b-r2-live'
n=sys.argv[1];q=json.loads((E/f'step{n}.json').read_text())
print('error',q.get('error'))
for k,v in q.items():
 if k not in ('checks','gestures','diagnostic','trace','ids'):print(k,json.dumps(v)[:1800])
for st in q['checks']:
 print(st['label'],'history',st['history']['position'],'selection',st['selection']['ids'])
 if n=='6':print('app',st['app'],'text',st['text'])
 print('bones',[(b['name'],b['current'],b['rest']) for b in st.get('rig',{}).get('bones',[])])
for a,b in [('before','escaped'),('body-held','body-release'),('tip-held','tip-release'),('top-held','before')]:
 p=E/f'step{n}-{a}.png';r=E/f'step{n}-{b}.png'
 if p.exists() and r.exists():
  d=ImageChops.difference(Image.open(p),Image.open(r));print('image diff',a,b,d.getbbox())
if q.get('error'):print(q.get('trace'),json.dumps(q.get('diagnostic'))[:2400])
