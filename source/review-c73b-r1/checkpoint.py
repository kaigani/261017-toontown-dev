import json,sys,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live'
report=ROOT/'reviews/M7-C7.3b-review-r1-live.md'
states=OUT/'coverage.json'
d=json.loads(states.read_text()) if states.exists() else {}
if len(sys.argv)>2:d[sys.argv[1]]=sys.argv[2]
states.write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
lines=['# M7 C7.3b round 1 live review','', 'Commit under review: 420e37d6. Windows desktop, diagnostics release build.', '', 'Findings', '', 'No confirmed finding recorded at this checkpoint.', '', 'Coverage', '']
names=['Creating','The picture','In scopes','Custom sprites','The page','Type and presets','The frame and the page','Blocks','Keyframes','Waiting','Playback','Working near particles','The Effect Preview panel','Another project','An unknown type','Size and text','Neighbours']
for n,name in enumerate(names,1):
 result=d.get(str(n),'NOT DONE: awaiting execution at this checkpoint')
 evidence=f'reviews/evidence/M7-C7.3b-r1-live/step{n:02}.json'
 lines.append(f'{n}. {name}: {result}. Evidence: `{evidence}`.' if (OUT/f'step{n:02}.json').exists() else f'{n}. {name}: {result}.')
lines+=['','P1: 0. P2: 0. P3: 0.','']
report.write_text('\n'.join(lines),encoding='utf-8',newline='\n')
