import json
from pathlib import Path
out=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r2-live'
for n in (4,6):
    d=json.loads((out/('step%02d.json'%n)).read_text())
    for x in [d]+list(d.get('supplements',{}).values()):
        if n==4:
            r=x['memoryCases'][0];m=r['memory'];print('MEMORY',x['step'],m,'resident',r['summary']['residentBytes'],'effects',r['summary'].get('effects'))
        else:print('FOLLOW',x['step'],x['race'])
for n in (1,2,3,5,7,8,9):
    d=json.loads((out/('step%02d.json'%n)).read_text());print('STEP',n,'root checks',len(d.get('assertions',[])),'supplements',[(k,len(v.get('assertions',[]))) for k,v in d.get('supplements',{}).items()])
    if n==1:print('ESCAPE VALUES',d['escapes'])
