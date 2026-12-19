import json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live'
p=OUT/'step08-short-blocks.jpg'
assert p.resolve().parent==OUT.resolve();p.unlink(missing_ok=True)
for p in OUT.glob('*.json'):
 d=json.loads(p.read_text())
 if isinstance(d,dict) and isinstance(d.get('captures'),list):
  d['captures']=[n for n in d['captures'] if (OUT/n).exists()];p.write_text(json.dumps(d,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
 print(p.name,p.stat().st_size)
print('FILES',len(list(OUT.iterdir())))
d=json.loads((OUT/'step12.json').read_text())
for k,v in d.get('supplements',{}).items():print('PEG',k,v.get('assertions'))
