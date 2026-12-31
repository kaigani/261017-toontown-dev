import json,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];HERE=Path(__file__).parent
p=HERE/'assessments.json';d=json.loads(p.read_text()) if p.exists() else {'steps':{},'findings':[]}
if len(sys.argv)>2:d['steps'][sys.argv[1]]={'status':sys.argv[2],'note':sys.argv[3]}
p.write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
out=['# M7 C7.1b review round 2: live','','Product head f267204f; review base 6ebab249. Rebuilt frozen frontend, diagnostics bundle and release desktop (m0-diagnostics, tauri/custom-protocol, -j 4). Windows, 96 DPI / devicePixelRatio 1. Canvas backend recorded in each step summary. Each step launches an isolated process and constructs the fixture through the attached agent interface.','','Main window is selected by its menu bar; editor by its exact OS handle. Every physical input verifies foreground, keys use scan codes, moves use six increments, drags twelve waypoints. Diagnostics reads locate/hit-test controls and capture pixels. Runtime credentials and projects are ignored. No product or builder file changed.','','## Findings','',f"P1: {sum(f['severity']=='P1' for f in d['findings'])}. P2: {sum(f['severity']=='P2' for f in d['findings'])}. P3: {sum(f['severity']=='P3' for f in d['findings'])}.",'']
for k,f in enumerate(d['findings'],1):out += [f"### C71B-R2L-{k:02} - {f['severity']}: {f['title']}",'',f['body'],'']
out+=['## Steps','']
for n in range(1,27):
 s=d['steps'].get(str(n),{'status':'NOT DONE','note':'Execution pending; no result claimed.'})
 out += [f"{n}. **{s['status']}**. {s['note']}",f"   Evidence: `reviews/evidence/M7-C7.1b-r2-live/step{n:02}.json`.",'']
out+=['## Round 1 findings','','| Finding | Result |','|---|---|']
for name in ['R1S-'+str(n).zfill(2) for n in range(1,11)]+['R1A-'+str(n).zfill(2) for n in range(1,6)]+['R1B-'+str(n).zfill(2) for n in range(1,5)]:out.append('| '+name+' | '+d.get('closure',{}).get(name,'not checked here')+' |')
out+=['','## Not covered','',d.get('notCovered','Other operating systems and deferred/open spec issues. Pending steps are listed above without a result claim.')]
(ROOT/'reviews/M7-C7.1b-review-r2-live.md').write_text('\n'.join(out)+'\n',encoding='utf-8',newline='\n')
