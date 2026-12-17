import json
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live'
for main,extra,key in ((8,81,'additionalMenuMarks'),(9,99,'playbackSupplement'),(8,82,'paletteAndKeySweep')):
    p=E/f'step{main:02}.json';q=E/f'step{extra:02}.json'
    if not q.exists():continue
    d=json.loads(p.read_text());s=json.loads(q.read_text())
    assert not s.get('error') and all(a['pass'] for a in s['assertions'])
    d[key]=s
    if extra==99:d['initialPlayback']=d['playback'];d['playback']=s['playback']
    encoded=json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n';assert len(encoded.encode())<=200000
    p.write_text(encoded,encoding='utf-8',newline='\n');q.unlink()
