import json
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live'
p=E/'step01.json';d=json.loads(p.read_text());probe=json.loads((E/'step101.json').read_text())
assert not probe.get('error') and all(a['pass'] for a in probe['assertions'])
d['supplement']=probe
encoded=json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n'
assert len(encoded.encode())<=200000
p.write_text(encoded,encoding='utf-8',newline='\n');(E/'step101.json').unlink()
(E/'step101-error.png').unlink(missing_ok=True)
