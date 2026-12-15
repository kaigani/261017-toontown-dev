import json,sys,subprocess
from pathlib import Path
HERE=Path(__file__).parent;ROOT=HERE.parents[1];n=sys.argv[1]
d=json.loads((ROOT/f'reviews/evidence/M7-C7.1b-r1b/step{int(n):02}.json').read_text())
if d.get('error'):raise SystemExit(d['error'])
notes=json.loads((HERE/'notes.json').read_text());print('RECORD',n,notes[n]);print('FAILED',[x for x in d['assertions'] if not x['pass']])
f=json.loads((HERE/'findings.json').read_text()).get(n)
if f:
 p=HERE/'assessments.json';a=json.loads(p.read_text())
 if f not in a['findings']:a['findings'].append(f)
 p.write_text(json.dumps(a,indent=2)+'\n',encoding='utf-8',newline='\n')
subprocess.run([sys.executable,str(HERE/'record.py'),n,'DONE',notes[n]],check=True)
