import json,sys,subprocess
from pathlib import Path
n=int(sys.argv[1]);note=sys.argv[2]
p=Path('reviews/M6-C6.2b-review-r3-live.md');s=p.read_text();s=s.replace('## Not covered',f'{n}. {note}\n   Evidence: evidence/M6-C6.2b-r3/step{n}.json.\n\n## Not covered')
s=s.replace(f'Steps {n}-15 pending.',f'Steps {n+1}-15 pending.')
for k,step in [('C62B-R2C-01',3),('C62B-R2C-02',4),('C62B-R2C-03',5),('C62B-R2C-04',6),('C62B-R2S-02',7)]:
 if n==step and note.startswith('DONE'):s=s.replace(k+': NOT CLOSED - live recheck pending.',k+f': CLOSED - live step {n}.')
p.write_text(s,encoding='utf-8',newline='\n')
subprocess.run(['git.exe','add',str(p),f'reviews/evidence/M6-C6.2b-r3/step{n}.json','source/review-c62b-r3'],check=True)
subprocess.run(['git.exe','commit','-m',f'review: round 3 step {n} live result'],check=True)
subprocess.run(['git.exe','push','origin','review/m6-c62b-r3'],check=True)
