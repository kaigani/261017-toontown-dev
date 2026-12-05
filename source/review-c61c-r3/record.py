import json,sys,subprocess
from pathlib import Path
r=Path(__file__).resolve().parents[2];n=int(sys.argv[1]);note=sys.argv[2] if len(sys.argv)>2 else 'Recorded live checks; final assessment below.'
p=r/'reviews/M6-C6.1c-review-r3-live.md'
s=p.read_text();s=s.replace('## Not covered',f'{n}. {note}\n   Evidence: evidence/M6-C6.1c-r3/step{n}.json.\n\n## Not covered')
p.write_text(s,encoding='utf-8',newline='\n')
for a in [['git.exe','add','reviews/M6-C6.1c-review-r3-live.md','reviews/evidence/M6-C6.1c-r3','source/review-c61c-r3'],['git.exe','commit','-m',f'Record C6.1c round 3 live step {n}'],['git.exe','push','origin','review/m6-c61c-r3']]:subprocess.run(a,cwd=r,check=True)