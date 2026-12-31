import json,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
d=json.loads((root/'reviews/evidence/M7-C7.2b-r2-live'/('step'+sys.argv[1].zfill(2)+'.json')).read_text())
if len(sys.argv)>2 and sys.argv[2]=='presets':
    for r in d.get('diagnostic',[]):
        if 'presets' in r['id']:print(json.dumps({k:r.get(k) for k in ('id','text','rect')},ensure_ascii=True))
    raise SystemExit
if len(sys.argv)>2:
    for key in sys.argv[2:]:print(key,json.dumps(d.get(key),ensure_ascii=True)[:14000])
else:
    for x in d.get('checks',[]):
        print(x['label'], 'shown',[(r['id'],r['text']) for r in x['panel'] if r['id'].startswith('colour.swatch.')])
        print('expected',[(r['colourId'],r['name']) for r in x['swatches'].get('swatches',[])])
