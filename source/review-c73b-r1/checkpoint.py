import json,sys,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live'
report=ROOT/'reviews/M7-C7.3b-review-r1-live.md'
states=OUT/'coverage.json'
d=json.loads(states.read_text()) if states.exists() else {}
if len(sys.argv)>2:d[sys.argv[1]]=sys.argv[2]
states.write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
lines=['# M7 C7.3b round 1 live review','', 'Commit under review: 420e37d6. Windows desktop, diagnostics release build.', '', 'Findings', '', 'C73B-R1L-01 (P2): Escape does not cancel a held Intensity slider when its committed value is above the slider end. Design note 7 section 6.4 adopts note 5 section 5.1 (line 142): cancellation restores the committed value and sends nothing. Reproduction: select the first nature block at frame 24; enter Intensity 800 (the field permits 999, the slider ends at 300); press its thumb at the right end; drag left in 12 moves to about 79; press and release Escape while holding the pointer; release the pointer. The focused slider receives physical Escape keydown and keyup, but sends fx.params.set with intensity 78.7 and adds one undo step. Repeated with 800 in cases 205, 305 and 505; the same gesture from 100 cancels correctly in case 405. Evidence: step05.json supplements and step505-escape.jpg.', '', 'Coverage', '']
names=['Creating','The picture','In scopes','Custom sprites','The page','Type and presets','The frame and the page','Blocks','Keyframes','Waiting','Playback','Working near particles','The Effect Preview panel','Another project','An unknown type','Size and text','Neighbours']
for n,name in enumerate(names,1):
 result=d.get(str(n),'NOT DONE: awaiting execution at this checkpoint')
 evidence=f'reviews/evidence/M7-C7.3b-r1-live/step{n:02}.json'
 lines.append(f'{n}. {name}: {result}. Evidence: `{evidence}`.' if (OUT/f'step{n:02}.json').exists() else f'{n}. {name}: {result}.')
lines+=['','P1: 0. P2: 1. P3: 0.','']
report.write_text('\n'.join(lines),encoding='utf-8',newline='\n')
