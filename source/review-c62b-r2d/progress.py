import json,sys
from pathlib import Path
n=int(sys.argv[1]);p=Path('reviews/M6-C6.2b-review-r2-live-d.md')
if not p.exists():p.write_text('# M6 C6.2b round 2 live D\n\nHead b860dcab; product 900c34b9; existing release reused.\nFresh isolated launch per step; scan-code keys, incremental pointer moves,\nforeground checked before input. DPR 1 (100 percent). Free disk 401 GB.\n\n## Findings\n\nReview in progress.\n\n## Steps\n',encoding='utf-8')
q=json.loads(Path(f'reviews/evidence/M6-C6.2b-r2d/step{n}.json').read_text())
with p.open('a',encoding='utf-8',newline='\n') as f:f.write(f"\n{n}. {'NOT DONE - '+q['error'] if q.get('error') else 'Exercised; evidence awaiting final assessment'}.\n   Evidence: evidence/M6-C6.2b-r2d/step{n}.json.\n")
