import json, shutil
from pathlib import Path
root=Path(__file__).resolve().parents[2]
out=root/'reviews/evidence/M8-C8.1b-r1-live'
for p in out.glob('*.json'):
    d=json.loads(p.read_text());d.pop('trace',None)
    p.write_text(json.dumps(d,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
runtime=(root/'source/review-c81b-r1/runtime').resolve()
assert runtime.parent==Path(__file__).resolve().parent and runtime.name=='runtime'
if runtime.exists():shutil.rmtree(runtime)
assert len(list(out.iterdir()))<=40
assert all(p.stat().st_size<300000 for p in out.glob('*.jpg'))
assert all(p.stat().st_size<=200000 for p in out.glob('*.json'))
print('Own runtime removed; evidence size and count limits passed.')
