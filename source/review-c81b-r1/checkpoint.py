import json, subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[2]
out=root/'reviews/evidence/M8-C8.1b-r1-live'
names=['Importing','Timeline clips','Exposure Sheet columns','Properties and palette','Playback in sync','Scrubbing','One-shots','Editor','Edit Sound with edits held','Device and silent notice','Neighbours','Size and text']
lines=['# M8 C8.1b round 1 live review','','Target: afa3639f, handoff f127f80a. Windows diagnostics release. Local commits only.','','## Findings','','No confirmed findings at this checkpoint. This is not a passing review.','','## Coverage','','The fixture uses the permitted repository MP3 in place of the requested generated click track and sine. No effects were synthesized. Music duration and envelope differ from the requested fixture. The checked-in ruling ledger ends at H-15; H-16 through H-22 are supplied only as exclusions in the brief.','']
for n,name in enumerate(names,1):
    p=out/f'step{n:02}.json'
    if p.exists():
        d=json.loads(p.read_text())
        d.pop('trace',None)
        p.write_text(json.dumps(d,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
        why=d.get('notDoneCause') or d.get('remaining') or 'Partial real-input observations only; every sentence of the step has not been established.'
        lines.append(f'{n}. {name}: NOT DONE. {why} Evidence: [step{n:02}.json](evidence/M8-C8.1b-r1-live/step{n:02}.json).')
    else:lines.append(f'{n}. {name}: NOT DONE. Not exercised yet in this checkpoint.')
lines+=['','Listening judgments: NOT DONE, needs a person. macOS and tablet-pen checks: NOT DONE, this session supplies a Windows desktop and pointer only.','','P1: 0; P2: 0; P3: 0.']
(root/'reviews/M8-C8.1b-review-r1-live.md').write_text('\n'.join(lines)+'\n',encoding='utf-8',newline='\n')
subprocess.run(['git','add','source/review-c81b-r1','reviews/M8-C8.1b-review-r1-live.md','reviews/evidence/M8-C8.1b-r1-live'],cwd=root,check=True)
subprocess.run(['git','commit','-m','review: checkpoint C8.1b live observations'],cwd=root,check=True)
