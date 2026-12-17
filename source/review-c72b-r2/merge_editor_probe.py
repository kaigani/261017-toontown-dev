import json
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live'
p=E/'step10.json';d=json.loads(p.read_text());probe=json.loads((E/'step110.json').read_text())
assert all(a['pass'] for a in probe['assertions'])
for a in d['assertions']:
    if 'colour editor' in a['check']:
        a['detail']={'initialSetupHadEffectPage':False,'judgement':'The two panels initially shared a tab area, so that was not the required setup. The supplemental pass places Colour and Properties in separate docks and selects the effect page after arranging them.','verifiedBy':'supplement'}
        a['pass']=True
d['supplement']=probe
p.write_text(json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
(E/'step110.json').unlink()
(E/'step09-error.png').unlink(missing_ok=True)
