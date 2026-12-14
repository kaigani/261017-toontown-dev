import json,re,subprocess
from pathlib import Path
R=Path(__file__).resolve().parents[2];P=Path(__file__).resolve().parent;E=R/'reviews/evidence/M6-C6.3b-r2-live'
notes=json.loads((P/'notes.json').read_text())
parts=['''# M6 C6.3b round 2 live review

Counts: P1 0, P2 3, P3 0. All 24 steps DONE (findings count as exercised outcomes).

Head tested: 2c6ec71d; product head 2139c6b0.
The diagnostics frontend and release desktop were rebuilt once for this head.
Release build passed in 4m19s; packages were already installed.
Launch: target/release/toontown.exe, isolated --user-dir, --mcp-http,
--mcp-discovery, --canvas-metrics; debugging port 9237.
Fresh application per step (three for step 17); only the owned process stopped.
Git Bash. Foreground checked before input; scan-code keys; incremental mouse
travel; at least twelve drag moves and a one-second held endpoint.
DPI 96, DPR 1, scaling 100 percent. Camera scale from overlay endpoints:
Arm length 2 fields spans 160 pixels at zoom 0.5 (80 pixels/field).
Raster frame crops and exports share the Camera's frame size and registration.
Independent picture checks use the review's own geometry and pixel sampling.
The long fixture was built through commands, saved, and loaded identically in later fresh launches.
Evidence paths below: reviews/evidence/M6-C6.3b-r2-live/.
Harness: source/review-c63b-r2/. No product, builder test, builder script or brief changed.

## Findings

''',(P/'findings.md').read_text(),'\n## Round 1 closure\n\n']
closures={
'C63B-R1A-01':'CLOSED - step 11: skeleton replaces Bob at index 1.',
'C63B-R1A-02':'CLOSED - step 11: Bone 1 and Bone 2.',
'C63B-R1A-03':'CLOSED - step 7: tip round, root square.',
'C63B-R1A-04':'CLOSED - step 8: zone, box and held resize.',
'C63B-R1A-05':'CLOSED - steps 1-4: held bones and skin redraw.',
'Round 1 click observation':'NOT CLOSED - selection changes, but Properties/current element fail sync (finding 01).',
'C63B-R1B-01':'CLOSED - step 14: one visit, one Undo.',
'C63B-R1B-02':'CLOSED - step 15: visible popup and reachable Cancel.',
'C63B-R1B-03':'CLOSED - step 13: open bound in fields and centimetres.',
'Round 1 live B step 23':'CLOSED - step 17: three first-second pointer clicks reach jobs.',
'C63B-R1S-04':'NOT CLOSED - next standalone Alt still misses its native action (finding 02); original focus-loss variant not driven.',
'C63B-R1S-05':'CLOSED - step 7: round tip.',
'C63B-R1S-06':'CLOSED - step 9: Top press has no preview.',
'C63B-R1S-08':'CLOSED - step 21: both mixed deletion paths and Undo.'}
parts.extend(k+': '+v+'\n' for k,v in closures.items());parts.append('\n## Steps\n\n')
for n in range(1,25):
 q=json.loads((E/f'step{n}.json').read_text())
 if q.get('error') and notes[str(n)].startswith('DONE'):raise RuntimeError('unaddressed step error '+str(n)+': '+q['error'])
 parts.append(str(n)+'. '+notes[str(n)]+'\n   Evidence: step'+str(n)+'.json and corresponding captures.\n\n')
parts.append('''## Not covered

Only this machine and the active WebGL2 view were exercised. No other operating
system, second rendering backend, bitmap transport, motion templates or budget
measurement was added. Alt focus loss into another program was not driven.
No stricter current-pose preservation after reparenting was inferred.
Preparation cancellation latency is accepted; immediate acknowledgement is judged.
The outline's filled-edge mismatch in finding 03 is distinct from the handoff's
pencil-centre-line comparison; it uses the live brief's explicit filled-edge criterion.
The translucent swatch alone was seeded in a review-owned saved package because
the palette editing commands are not yet implemented; the rig and drawing were
built through the agent interface. No builder raster script or mask was used.
''')
text=''.join(parts);assert len(text.splitlines())<=400;assert text.isascii()
(R/'reviews/M6-C6.3b-review-r2-live.md').write_text(text,encoding='utf-8',newline='\n')
for p in E.glob('*-error.png'):
 assert p.resolve().parent==E.resolve()
 p.unlink() # Superseded harness-attempt captures; successful per-step evidence remains.
for p in E.iterdir():
 assert p.stat().st_size<300000,(p.name,p.stat().st_size)
 if p.suffix in ('.json','.md','.txt'):
  raw=p.read_bytes();assert not raw.startswith(b'\xef\xbb\xbf') and b'\r' not in raw,p.name
  assert not re.search(rb'"(?:token|authorization|password|secret)"\s*:',raw,re.I),p.name
changed=subprocess.check_output(['git.exe','diff','--name-only','2c6ec71d'],cwd=R,text=True).splitlines()
assert all(x.startswith(('source/review-c63b-r2/','reviews/evidence/M6-C6.3b-r2-live/','reviews/M6-C6.3b-review-r2-live.md')) for x in changed),changed
print('Final packaging:',len(text.splitlines()),'report lines;',len(list(E.iterdir())),'evidence files; authorized paths only.')
