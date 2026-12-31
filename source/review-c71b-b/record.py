import json,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];HERE=Path(__file__).parent
p=HERE/'assessments.json';data=json.loads(p.read_text()) if p.exists() else {'steps':{},'findings':[]}
if len(sys.argv)>2:data['steps'][sys.argv[1]]={'status':sys.argv[2],'note':sys.argv[3]}
if (HERE/'layout_finding.md').exists():
 fm=json.loads((HERE/'findings.json').read_text());data['findings']=[(HERE/'layout_finding.md').read_text().strip()]+[f for n,f in sorted(fm.items(),key=lambda p:int(p[0])) if data['steps'].get(n,{}).get('status')=='DONE']
p.write_text(json.dumps(data,indent=2)+'\n',encoding='utf-8',newline='\n')
out=['# M7 C7.1b review round 1: live B','','Product head `18f05442`; review base `e95e26ed`. Existing diagnostics release in target/release, no rebuild. Each step uses a fresh process and the specified six-swatch, five-rectangle fixture built through the attached agent interface; step 13 also restarts with its saved project (step313 evidence). Display: 96 DPI, devicePixelRatio 1.','','Main and Colour Editor are separate OS windows, each driven by its exact retained handle. Before every physical input the harness verifies foreground ownership. Keys use scan codes; pointer moves have six increments and drags twelve waypoints. Diagnostics reads locate controls and capture pixels; document reads use the attached agent interface. Tint comparisons read next-frame canvas PNGs before the modal backdrop dims them; composited screenshots are also included. No product or builder file changed. Runtime data and credentials are ignored.','','## Findings','',f"P1: {sum(' - P1:' in f for f in data['findings'])}. P2: {sum(' - P2:' in f for f in data['findings'])}. P3: {sum(' - P3:' in f for f in data['findings'])}. {sum(s['status']=='DONE' for s in data['steps'].values())} of 30 steps DONE.",'']
for f in data['findings']:out += [f,'']
out+=['## Steps','']
for n in range(1,31):
 s=data['steps'].get(str(n),{'status':'NOT DONE','note':'Awaiting execution; no result claimed.'})
 out += [f"{n}. **{s['status']}**. {s['note']}",f"   Evidence: `reviews/evidence/M7-C7.1b-r1b/step{n:02}.json`.",'']
out+=['## Not covered','','Known defects listed in the brief are recorded as known and are not reported again; their specified input workarounds were used. Timing budgets, other operating systems, high DPI, other handle/modifier combinations, deferred work and open spec issues are outside this session.']
(ROOT/'reviews/M7-C7.1b-review-r1-live-b.md').write_text('\n'.join(out)+'\n',encoding='utf-8',newline='\n')
