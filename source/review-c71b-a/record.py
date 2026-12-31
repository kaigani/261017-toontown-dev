import json, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];HERE=Path(__file__).parent
p=HERE/'assessments.json'
data=json.loads(p.read_text()) if p.exists() else {'steps':{},'findings':[]}
if len(sys.argv)>2:data['steps'][sys.argv[1]]={'status':sys.argv[2],'note':sys.argv[3]};p.write_text(json.dumps(data,indent=2)+'\n',encoding='utf-8',newline='\n')
out=['# M7 C7.1b review round 1: live A','','Product head: `18f05442`; review base: `713fc899`. Windows diagnostics release built with `m0-diagnostics,tauri/custom-protocol`, four build jobs. Frontend installed from frozen lockfile and diagnostics build passed. No debug build or tests.','','Each numbered step starts a fresh isolated process and constructs the specified fixture through the attached agent interface. Step 3 also relaunches with the saved project and the same preference directory. Controls are located by their rendered `data-tt-id`, measured, centre hit-tested and driven with physical pointer input or scan-code keys. Foreground ownership is checked before each input; pointer moves have six increments and drags twelve waypoints. Page reads and captures use the diagnostics port; document reads use the attached agent interface. No product or builder test/script was changed.','','Display scaling: 96 DPI, devicePixelRatio 1 (100%), recorded per launch in the step JSON. Evidence is in `reviews/evidence/M7-C7.1b-r1a/`; each summary/capture is under 300 kB. Raw runtime files and credentials are ignored under the harness runtime directory.','','## Findings','']
out += [f"P1: {sum(' - P1:' in f for f in data['findings'])}. P2: {sum(' - P2:' in f for f in data['findings'])}. P3: {sum(' - P3:' in f for f in data['findings'])}. {sum(s['status']=='DONE' for s in data['steps'].values())} of 27 steps DONE.",'']
if data['findings']:
    for finding in data['findings']:out += [finding,'']
else:out += ['None established yet.']
out+=['','## Steps','']
for n in range(1,28):
    s=data['steps'].get(str(n),{'status':'NOT DONE','note':'Awaiting this step; no result claimed.'})
    out += [f"{n}. **{s['status']}**. {s['note']}",f"   Evidence: `reviews/evidence/M7-C7.1b-r1a/step{n:02}.json`.",'']
out+=['## Not covered','','Session B controls, timing/budget claims, palettes over 300 swatches, other operating systems, and deferred/open spec issues are outside this session.']
(ROOT/'reviews/M7-C7.1b-review-r1-live-a.md').write_text('\n'.join(out)+'\n',encoding='utf-8',newline='\n')
