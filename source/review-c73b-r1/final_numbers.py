import json
from pathlib import Path
OUT=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live'
d=json.loads((OUT/'step11.json').read_text())
for n in ('211','311','411'):
 s=d.get('supplements',{}).get(n,{})
 for r in s.get('playbackRuns',[]):print(n,r['case'],{k:v for k,v in r.get('figures',{}).items() if k!='frames'},r.get('frameIntervalsMs'))
print('16 overflow',json.loads((OUT/'step16.json').read_text()).get('supplements',{}).get('616',{}).get('properties160scrollports'))
