import json,sys
from pathlib import Path
p=Path('reviews/evidence/M6-C6.1c-r3')/('step'+sys.argv[1]+'.json');d=json.loads(p.read_text());print('ERROR',d.get('error'),'DPR',d.get('dpr'))
for x in d.get('checks',[]):
 print(x.get('type'),x.get('action',x.get('label')), 'before',x.get('before',{}).get('view'), 'after',x.get('after',{}).get('view'),'capture',x.get('capture',{}).get('difference'))
 if 'agent' in x:print('status',x['agent'].get('description'),repr(x.get('drawn')))