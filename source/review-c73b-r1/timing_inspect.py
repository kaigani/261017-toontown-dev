import json
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live/step11.json').read_text())
for r in d['playbackRuns']:
 print(r['case']);print('CLOCK',r.get('clock',[])[:15]);print('SHOWN',[(s[0],s[1]) for s in r['samples'][:18]])
 print('LATE',[x for x in r['figures'].get('frames',[]) if x['framesLate']])
