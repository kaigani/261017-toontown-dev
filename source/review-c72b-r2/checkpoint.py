import json, re, subprocess, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
n=int(sys.argv[1]);path=ROOT/'reviews/evidence/M7-C7.2b-r2-live'/f'step{n:02}.json'
d=json.loads(path.read_text(encoding='utf-8'))
failed=[a['check'] for a in d['assertions'] if not a['pass']]
if d.get('error'):
    cause='; '.join(line.strip(' |') for line in d.get('trace','').splitlines() if any(k in line for k in ('RuntimeError:', 'KeyError:', 'TypeError:', 'StopIteration:', 'TimeoutError:', 'AttributeError:')))
    result='NOT DONE. '+(cause or d['error'])
elif failed:result='Exercised with failed checks: '+', '.join(failed)+'.'
else:result=f'Works in {len(d["assertions"])} checks.'
report=ROOT/'reviews/M7-C7.2b-review-r2-live.md'
text=report.read_text(encoding='utf-8')
text=re.sub(r'^'+str(n)+r'\. .*$',str(n)+'. '+result+' Evidence: `step'+str(n).zfill(2)+'.json`.',text,flags=re.M)
report.write_text(text,encoding='utf-8',newline='\n')
subprocess.run(['git','add','reviews/M7-C7.2b-review-r2-live.md','reviews/evidence/M7-C7.2b-r2-live','source/review-c72b-r2'],cwd=ROOT,check=True)
subprocess.run(['git','commit','-m',f'review: C72b round 2 live step {n}'],cwd=ROOT,check=True)
