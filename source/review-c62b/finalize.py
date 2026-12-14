import json,re,subprocess
from pathlib import Path
r=Path(__file__).resolve().parents[2];p=r/'reviews/M6-C6.2b-review-r1-live-a.md';s=p.read_text()
s=s.replace('Assessment pending completion of the live receipts.','''Counts: P1 0, P2 2, P3 0. Coverage is partial; NOT DONE steps are not passes.

### C62B-R1A-01 - P2 - Escape does not cancel a held value drag

Requirement: spec/01_application_shell.md:495: "Cancelling an interaction
(for example Escape during a drag) records nothing."

Fresh scene with rotation keys (1,0), (10,30), (20,10). Open the peg's rotation
editor. Drag key 10 upward 40 pixels: ruler slope gives expected 32; observed
32, history 9 to 10. Begin another upward drag of 20 pixels; press physical
Escape while left button remains down, then release. Observed 33.06666666666667
and history 11. Expected value 32 and history 10. Physical Ctrl+Z returns to
32/history 10, undoing the unwanted second commit. Repeated in step 16 at
different values. Foreground verified before moves, Escape and release.
Evidence: evidence/M6-C6.2b-r1a/step3.json and step16.json.

### C62B-R1A-02 - P2 - Selecting a motion point does not show its properties

Requirement: spec/05_scene_planning.md:449: "Click a motion point -> select it
(its properties are shown, section 9.4)." (ASCII transcription.)

Fresh test scene, Properties visible on Tool options, Camera view zoom 0.25.
Click Motion on Animation tools; physically click the frame-10 key square at
the canvas summary's point coordinates. Agent selection confirms the exact
motionPoint ID; current frame becomes 10. Properties remains Tool options,
showing rectangle selection controls, with Motion point only an inactive tab.
Expected the selected point's properties to be shown. The inspected capture
also shows filled key squares and the smaller hollow control square, so this
is not an off-canvas click. Repeated during Previous/Next traversal.
Evidence: evidence/M6-C6.2b-r1a/step11.json (click key UI/selection) and step12.json.
The screenshot was inspected locally and excluded from committed evidence.
''')
# Keep the latest assessment of repeated steps and remove inaccurate earlier wording.
start=s.index('## Steps');end=s.index('## Not covered');block=s[start:end]
entries={}
for m in re.finditer(r'(?m)^(\d+)\. (.*?)(?=^\d+\. |\Z)',block,re.S):entries[int(m[1])]=m[2].strip()
entries[1]=entries[1].replace('DONE -','NOT DONE -',1).replace('Empty-selection interpretation remains under assessment.','The empty-selection precondition was not separately verified through the selection query; no header finding claimed.')
entries[7]=entries[7].replace('37.5 rather than 65','37.5 rather than 65')
entries[8]=entries[8].replace('DONE (follow-up)','NOT DONE (follow-up)').replace('see receipt for direction-by-direction outcomes.','Sync-on reached 20 then 10; off ruler1 kept editor at 10 and indicator reached 1. Off key20 did not change editor selection; a successful off key selection remains unestablished.')
s=s[:start]+'## Steps\n\n'+'\n\n'.join(str(n)+'. '+entries[n] for n in sorted(entries))+'\n\n'+s[end:]
s=s.replace('Display scaling recorded per receipt (devicePixelRatio);','Display scaling: 100 percent, devicePixelRatio 1 in every receipt;')
s+='''
Unexercised sentences are identified per step above. Missing path curve-type
control, unresolved control clicks and incomplete ruler/preview checks prevent
full sign-off. Handle fields/docking visibility are not reported as findings;
the simple-channel exception and the excluded layout checks are respected.
No other application was closed; every launch was stopped through its own PID.

P1 0, P2 2, P3 0.
C62B-R1A-01: Escape during a held function-value drag commits on release.
C62B-R1A-02: Selected motion point does not bring its Properties page forward.
'''
p.write_text(s,encoding='utf-8',newline='\n')
# Small structured receipts: retain state and field facts, omit redundant group text.
for f in (r/'reviews/evidence/M6-C6.2b-r1a').glob('step*.json'):
 d=json.loads(f.read_text());d.pop('trace',None)
 def trim(x):
  if isinstance(x,dict):
   for k in list(x):
    if k=='text' and isinstance(x[k],str) and len(x[k])>300:x[k]=x[k][:300]
    else:trim(x[k])
  elif isinstance(x,list):
   for q in x:trim(q)
 trim(d);f.write_text(json.dumps(d,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
assert len(s.splitlines())<=400
for a in [['git.exe','add','reviews/M6-C6.2b-review-r1-live-a.md','reviews/evidence/M6-C6.2b-r1a','source/review-c62b'],['git.exe','commit','-m','Finalize partial C6.2b live A review and two confirmed defects'],['git.exe','push','origin','review/m6-c62b-r1']]:subprocess.run(a,cwd=r,check=True)
