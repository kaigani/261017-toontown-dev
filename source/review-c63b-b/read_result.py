import json,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
q=json.loads((root/f'reviews/evidence/M6-C6.3b-r1b/step{sys.argv[1]}.json').read_text())
print('error',q.get('error'))
for k,v in q.items():
 if k not in ('checks','timeline','diagnostic','trace'):print(k,json.dumps(v)[:5000])
for s in q['checks']:
 print(s['label'],'history',s['history']['position'],'selection',s['selection']['ids'])
 print('bones',[(b['name'],b['parentBoneId'],b['rest'],b['current']) for b in s['rig']['bones']])
 print('fields',[(f['id'],f.get('value',f.get('text')),f.get('disabled')) for f in s['fields'] if f.get('tag')!='OPTION'])
 print('keys',s['keys'])
