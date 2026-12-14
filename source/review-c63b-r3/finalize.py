import hashlib,json,subprocess
from pathlib import Path
R=Path(__file__).resolve().parents[2];E=R/'reviews/evidence/M6-C6.3b-r3-live';P=R/'reviews/M6-C6.3b-review-r3-live.md'
notes=json.loads((Path(__file__).parent/'notes.json').read_text())
for p in E.glob('*-boundary.json'):
 q=json.loads(p.read_text());q['points']=[{'x':v['x'],'y':v['y']} for v in q['points']];p.write_text(json.dumps(q,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
app=R/'target/release/toontown.exe'
receipt={'headTested':'382ae7a0','productCode':'153af04d','frontend':'passed','release':'passed','releaseDuration':'4m49s','applicationSha256':hashlib.file_digest(app.open('rb'),'sha256').hexdigest(),'applicationBytes':app.stat().st_size,'scalingPercent':100,'dpi':96,'dpr':1}
(E/'build-summary.json').write_text(json.dumps(receipt,indent=1)+'\n',encoding='utf-8',newline='\n')
text='''# M6 C6.3b round 3 live review

Counts: P1 0, P2 2, P3 0. Steps 1-10 and 12 DONE; step 11 NOT DONE.

Head tested: 382ae7a0; product code 153af04d. Branch review/m6-c63b-r3.
The diagnostics frontend and release application were rebuilt once; release
build passed in 4m49s. Existing packages built successfully without reinstall.
Launch: target/release/toontown.exe, isolated user directory, agent HTTP,
discovery and canvas metrics; page debugging port 9237. Fresh launch per step.
Only the owned application process was stopped. Git Bash; free disk 445 GB.
Display DPI 96, pixel ratio 1, scaling 100 percent. Camera scale comes from
Arm's two-field overlay segment: 160 pixels at zoom 0.5, or 80 pixels/field.
Step 1 used the original window size; subsequent launches were maximized.
View comparisons use visible Camera pixels and its cameraFrame registration;
exports use the full frame at the same pixels/field. At zoom 1, some of the
full frame is outside the visible Camera; only visible view pixels are judged.
Input checked foreground, used scan-code keys and incremental pointer moves;
drags had twelve moves and one-second held endpoints. Native menu state was
read before page access after Alt. The fast first move used unpaused moves.
No product file, builder test or builder script changed. Each step was pushed.

Evidence directory: reviews/evidence/M6-C6.3b-r3-live/.
Harness directory: source/review-c63b-r3/.

## Findings

C63B-R3L-01 - P2 - The dense-boundary acceptance bound still fails near a bend.
Requirement: design note 12 (reviews/M6-design-skinning.md), section 13, the
fill grid, as judged by this session's explicit step-2 bound: "no paper pixel
lies more than 3 pixels inside it". This is the live brief's bound on the
dense deformed boundary, rather than a stronger sampling or grid rule.
Reproduce: make the stated four-bone rig and filled 6 x 0.6 field rectangle,
Hand at 60 degrees at frame 12; hide bones, clear selection, choose Grabber,
set zoom 0.5; capture Camera and export at 960 x 540. Deform the rectangle's
boundary at every 0.02 field through anim.skeleton.deform.get. Map it using
cameraFrame and independently measure pixel-centre distance to its polyline
(resampled every 0.1 pixel; maximum distance overestimate below 0.05 pixel).
Observed: 10 paper pixels in the view and 8 in the export are beyond 3 pixels
inside; no grey outside the tolerance. View pixel (739,298) is RGB 255 at
3.67 pixels inside; export (479,264) is RGB 255 at 3.43 pixels inside.
Expected: zero paper pixels beyond the stated band in either picture.
At zoom 1, the same boundary-local discrepancy grows: opaque 60-degree view
has 225 such paper pixels; translucent alpha-128 30-degree view has 53.
Rest interiors are exact uniform RGB 147 and RGB 201 respectively. No internal
grid lattice was observed; the failure is along the curved boundary near Leg.
Evidence: step2.json, step2-bend.png, step2-bend-export.png,
step2-bend-boundary.json; step3.json and its bend/boundary captures.

C63B-R3L-02 - P2 - Held bone drag leaves the selected outline and box at rest.
Requirement: 05_scene_planning.md:400, "Views update live during a drag";
ruling F-126 applies deformation to the outline form, and design note 12
section 13 (The held drag) says the double application was removed. The
session's step 4 requires the held outline and selection marks at the pose.
Reproduce: stated rig at rest, frame 12, zoom 0.5; show selected outline and
box highlighting, choose Bone manipulator, select Hand, select Bob alongside
it through staging; real-drag Hand's body through about 30 degrees, hold over
one second, capture, release and capture again without moving the pointer.
Observed: the bar and bone are bent while held, without an extra pointer
translation; Bob's outline and box stay straight at the original bar bounds.
Release bends the outline and expands the box to the committed pose. Held
and released images differ at 5,672 pixels, visibly in the selection drawing.
Expected: fill, outline and marks all show the dragged pose while held and
the released capture equals the held one.
Evidence: step4.json, step4-outline-before.png, step4-outline-held.png,
step4-outline-released.png. These were compared visually as well as by pixels.

## Round 2 dispositions

C63B-R2L-01 CLOSED - step 5: bone/Select clicks sync current, rows and page; toggles agree.
C63B-R2L-02 CLOSED - step 7: next Alt alone wakes the menu after the creator Alt drag.
C63B-R2L-03 NOT CLOSED - settled outline/filled edge agrees, but held outline remains stale (-02).
C63B-R2S-01 NOT CLOSED - live rejection not reached; no live closure claimed; named test below.
C63B-R2S-02 CLOSED - step 8: Scale tip at pointer, identical held/released image; -02 is separate.
C63B-R2S-03 CLOSED - step 9: 15.51-ms first move, correct held result without another move.
C63B-R2S-04 CLOSED - step 10: click stays unchanged; crossed-and-returned drag previews its commit.

## Steps

'''
for n in range(1,13):text+=f'{n}. {notes[str(n)]}\n   Evidence: step{n}.json and its named captures.\n\n'
text+='''## Not covered

One machine and the active rendering backend only. No second backend, other
operating system, motion templates, bitmap transport, budgets or timing claim.
Step 11's one attempt wrapped the page's host invocation through the debugging
port, posed the bar and changed Hand's rest length. The wrapper reported
installed, but its rejected-call list stayed empty and no failure notice was
shown. Therefore payload rejection, fallback and old-pose removal were NOT DONE.
The builder's coverage is desktop/src/canvas/skinModel.test.ts (older resident
skin followed by refusal, transport failure or invalid replacement bytes).
No second injection attempt or builder test execution was substituted.
The alpha swatch alone was seeded in a review-owned saved package, with its
manifest digest updated; all geometry and rig construction used agent commands.
No builder raster script, comparison mask or expected-value helper was used.
Some initial harness captures included dock content; those were replaced before
judging step 2 by correctly registered Camera captures. Timeline rows are read
from their selected/current classes; its rows expose no aria-selected attribute.
The canvas summary represents the base scene during a held preview; held pixels
are judged directly, rather than treating base handle coordinates as the preview.
'''
assert len(text.splitlines())<=300
P.write_text(text,encoding='utf-8',newline='\n')
paths=subprocess.check_output(['git.exe','diff','--name-only','382ae7a0'],cwd=R,text=True).splitlines()
allowed=('source/review-c63b-r3/','reviews/evidence/M6-C6.3b-r3-live/')
assert all(p=='reviews/M6-C6.3b-review-r3-live.md' or p.startswith(allowed) for p in paths)
for folder in (R/'source/review-c63b-r3',E):
 for p in folder.iterdir():
  if p.is_dir() or p.suffix not in ('.py','.md','.json','.sh') or p.name=='.gitignore':continue
  data=p.read_bytes();assert not data.startswith(b'\xef\xbb\xbf'),p
  assert b'\r' not in data,p
  if p.suffix=='.json':
   def inspect(v):
    if isinstance(v,dict):
     assert not any(k.lower() in ('token','authorization','password','secret') for k in v),p
     for child in v.values():inspect(child)
    elif isinstance(v,list):
     for child in v:inspect(child)
   inspect(json.loads(data))
print('report lines',len(text.splitlines()))
