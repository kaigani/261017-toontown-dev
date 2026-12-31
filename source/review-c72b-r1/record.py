import json,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
n=int(sys.argv[1]);description=sys.argv[2]
p=ROOT/'reviews/M7-C7.2b-review-r1-live.md'
x=json.loads((ROOT/f'reviews/evidence/M7-C7.2b-r1-live/step{n:02}.json').read_text())
failed=[r['check'] for r in x['assertions'] if not r['pass']]
line=f'\n{n}. {description} Evidence: `reviews/evidence/M7-C7.2b-r1-live/step{n:02}.json`. {len(x["assertions"])} assertions; {len(failed)} failed.'
if failed:line+=' Failed checks: '+', '.join(failed)+'.'
if x.get('error'):line+=' Harness stop: '+x['error']+'.'
p.write_text(p.read_text()+line+'\n',encoding='utf-8',newline='\n')
print(line)
