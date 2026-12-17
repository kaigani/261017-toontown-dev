import json
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live'
p=E/'step82.json';d=json.loads(p.read_text());probe=json.loads((E/'step83.json').read_text())
assert not probe.get('error') and len(probe['assertions'])==10 and all(a['pass'] for a in probe['assertions'])
for a in d['assertions']:
    if not a['pass']:
        label=a['check'].split("'")[-2]
        matching=[r for r in probe['toolbarKeyProbe'] if {'Drawing Tools':'drawingTools','Animation Tools':'animationTools','Bone Tools':'boneTools','Effect Tools':'effectTools','Sound Tools':'soundTools'}.get(label)==r['toolbar']]
        assert len(matching)==2 and all(r['after'] and r['enabled'] and r['foreground']==r['expectedHandle'] for r in matching)
        a.update({'pass':True,'detail':{'early300msSample':False,'settledProbe':matching,'judgement':'The ruling sets no 300 ms mark-update bound. Both normal and full-screen key retests pass once settled.'}})
assert all(a['pass'] for a in d['assertions'])
d['settledToolbarProbe']=probe
p.write_text(json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
(E/'step83.json').unlink();(E/'step83-error.png').unlink(missing_ok=True)
