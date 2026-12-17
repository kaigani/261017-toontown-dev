import hashlib, json, py_compile, shutil, subprocess, time
from pathlib import Path

ROOT=Path(__file__).resolve().parents[2]
HERE=Path(__file__).resolve().parent
E=ROOT/'reviews/evidence/M7-C7.2b-r2-live'
REPORT=ROOT/'reviews/M7-C7.2b-review-r2-live.md'

def write(p,text):p.write_text(text,encoding='utf-8',newline='\n')
steps={n:json.loads((E/f'step{n:02}.json').read_text()) for n in range(1,11)}
assert all(not d.get('error') for d in steps.values())
for n,d in steps.items():
    if n!=4:assert all(a['pass'] for a in d['assertions']),n
assert all(a['pass'] for a in steps[8]['paletteAndKeySweep']['assertions'])
assert all(a['pass'] for a in steps[9]['playbackSupplement']['assertions'])

# Captures superseded during harness diagnosis are not current evidence.
for p in E.glob('*-error.png'):p.unlink()
for n,d in steps.items():
    d['captures']=[p.name for p in E.glob(f'step{n:02}-*.png')]
    write(E/f'step{n:02}.json',json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n')

old=REPORT.read_text()
finding=old.split('## Findings\n\n',1)[1].split('\n## Steps',1)[0].strip()
large=steps[9]['largeResponsiveness'];play=steps[9]['playback']
rates=[s['state']['measuredFps'] for s in play['samples']]
drops=[s['state']['droppedFrames'] for s in play['samples']]
frames=play['displayCallbackMs']

lines=[
'# M7 C7.2b round 2 live review',
'',
'Branch: review/m7-c72b-r2. Starting head: 39b2d71ff80df5ac3f5f1c55dd469ea6863be6ec. Local commits only; no push, sign-in, credential change or remote change.',
'',
'One P2 finding. Steps 1-7, 9 and 10 are DONE. Step 8 is NOT DONE in its literal every-item-by-a-palette-button clause: the playback-rate radio items have no palette buttons. All implemented native marks were exercised through agent calls and physical keys; existing palette routes and configurable toggle buttons were exercised. No product file was changed to invent a missing route.',
'',
'## Findings',
'',finding,'',
'## Steps',
'',
'1. DONE - works. Four views, effects on/off, A/B reopen at lower revisions, new project and checkpoint, frame changes and undo: 80 checks. The Camera also agrees with the final renderer; the other projections agree with their freshly mounted view (the final renderer does not produce those projections). Supplemental Cells thumbnails agree with renderer thumbnails, Sheet pictures agree with a fresh panel, current fields and preset pictures agree with agent reads: 34 checks, including repeated same-id ink changes. Evidence: `step01.json`, including `supplement`.',
'2. DONE - works. Held brush (fail and save), shadow, slider, drawing, Timeline cell and just-released brush: 45 checks. Each engine answer is retained. The held brush waits, then fail returns project.unsavedChanges; save opens B with zero steps. Successful openings leave no preview in any of the four views, and the next stroke works. Evidence: `step02.json`.',
'3. DONE - works. Immediate/delayed same-effect conflict, change and undo, another effect, consecutive drags, typed value then slider, arrow hold/release and Escape: 16 checks. Conflicting releases preserve the other value and show the refusal. Evidence: `step03.json`.',
'4. DONE - finding C72B-R2L-01. Empty cell and missing drawing, each of five effects and their nest, every display callback around release: 48 checks. No missing/double/uneffected intermediate interior frame. Shake changes held width; rectangle and zero-amplitude controls confirm it. Small nested-blur edge differences remain observations under the allowed release fitting. Evidence: `step04.json` and `supplement`, the two frame sheets and the three enlarged finding captures.',
'5. DONE - works. Five ranges/steps, typed values outside slider ranges, nonzero scales, held/released pictures, every shadow handle and a drawing cancelled by secondary press, subsequent menu, brush continuing: 89 checks. Each cancelled drag really moved before cancellation and restored its picture without a step. Evidence: `step05.json`, `step05-shadow-fields.png`.',
'6. DONE - works. Fallback sampled at display callbacks, picture hashes at the held value: updating while behind, reason restored, no unlabelled older picture. Every Properties page and all five effect pages inspected at 340 and 160 pixels, populated Cells and Motion Point pages, expanded Pen options, top/bottom: 21 checks plus visual inspection. Labels whole, boxes beside words, no sideways controls. Evidence: `step06.json`, `supplement`, and six page sheets.',
'7. DONE - works. All available Timeline Add types and quick-adds, all effect palette/menu/row/batch routes, both sheet menus; docked and floating Properties, agent page exception, drawing-mode tooltip/status and named menu: 154 checks. Evidence: `step07.json`.',
'8. NOT DONE in full - no palette buttons exist for the playback-rate radio items, so that requested route cannot be exercised without changing product files. The completed work passes: built-in Rename disabled with reason, own Rename enabled, slider endpoints/padding inspected; all 65 implemented native marked items through agent changes and physical default/temporary keys; available palettes, workspace list, gap-closing list and configurable toggle buttons. The two sound marks name their later owner. Evidence: `step08.json`, `supplement`, `additionalMenuMarks`, `paletteAndKeySweep`, endpoint and native-menu captures.',
f'9. DONE - works. An 8000x4500 render overlaps B opening through a second agent session, then returns B: zero interior difference against its renderer control. Longest display-frame gap {large["longestFrameMs"]:.1f} ms; {large["samples"]} concurrent state reads, slowest {large["longestStateReadSeconds"]*1000:.1f} ms. Animated Blur, three-loop Shake and following Shadow change the picture while the effect page stays still and reads no per-frame values. {min(rates):.1f}-{max(rates):.1f} fps at 24 fps, drops {max(drops)}; display callbacks p50 {frames["p50"]:.1f}, p95 {frames["p95"]:.1f}, max {frames["max"]:.1f} ms, n={frames["n"]}. All timing figures are indicative: another checkout may compile on this machine. Evidence: `step09.json`, `playbackSupplement`.',
'10. DONE - works. Each effect created, dragged and undone; presets clicked; save/reopen gives the same picture; colour editor opened with the effect page visible in a separate dock and closed. The clipping bar was moved horizontally, avoiding a prohibited drop into its own descendant. Evidence: `step10.json`, `supplement`.',
'',
'## Round 1 findings',
'',
'C72B-R1L-01: closed - project pictures and visible caches follow openings.',
'C72B-R1L-02: closed - withdrawn by G-47 item 2; an attached screenshot includes the hold.',
'C72B-R1L-03: closed - five shadow sliders and previews verified.',
'C72B-R1L-04: closed - amended updating-label behavior verified.',
'C72B-R1L-05: closed - Timeline Add and effect quick-add verified.',
'C72B-R1L-06: closed - both required sheet menus create Drop Shadow.',
'C72B-R1L-07: closed - tooltip and status explain View > Staging Mode.',
'C72B-R1L-08: closed - built-in Rename disabled with its reason.',
'C72B-R1L-09: closed - native marks follow state changes in the completed routes; the absent palette route is the step 8 limit above.',
'C72B-R1L-10: closed - all creation routes relay the Element page, including floating Properties.',
'C72B-R1L-11: closed - channel and general labels fit at 160 pixels.',
'C72B-R1S-01: closed - kernel refuses the stale release and accepts undo/other-effect cases.',
'C72B-R1S-02: closed for its original Blur/Clipping/Colour reproduction; the adjacent Shake failure is new finding C72B-R2L-01.',
'C72B-R1S-03: closed - shadow fields have sliders with the ruled ranges.',
'C72B-R1S-04: closed - replacement large picture runs while another caller and the window remain responsive.',
'C72B-R1S-05: closed - secondary cancellation verified on every shadow handle.',
'G-49 item 1: live row closed - all launches omit --canvas-metrics; delayed/refused and saved brush openings were judged as the handoff requires.',
'',
'## Method and limits',
'',
'Prescribed dependency install, diagnostics bundle and release build completed. Binary SHA-256: 90c095332d80b1ce936d09e87b15888cee4681c6cd117f73eb0c24f478c05644. It was checked again at closure. Real input verifies the foreground window; keys use scan codes, drags use twelve moves. No DOM input is injected. Readback and passive display-callback captures use the diagnostic interface. No application launch uses --canvas-metrics.',
'',
'The saved 24-frame, 1920x1080 fixture has a filled background, outlined/translucent Bob on an animated peg, Ann at another depth and five effects. Save As produces shared ids in A/B, with other ink, shadow position/colour, swatch and cell in B and a lower revision than changed A. The cache supplement also makes Ann cast the changed shadow. The frame sheets are reduced contact sheets; layout sheets may use an indexed palette to satisfy the capture bound. Numeric picture measurements use the original pixels. The enlarged finding crops were inspected.',
'',
'A virtualized palette was judged by its visible prefix, not by demanding offscreen rows in the DOM. The initial 200 ms Full Screen sample is not a specified acceptance budget; settled F11 retests pass both directions. Temporary assigned keys, custom toolbar entries, projects and preferences belong only to this review runtime. The colour-editor supplement explicitly arranges both panels before selecting the effect page. These harness corrections preserve their original observations in the packets.',
'',
'No product, builder, spec or earlier review file changed. Runtime projects, logs and user/cache folders were removed; no other program was stopped. Artifact bounds, binary hash, disk and path checks are in `validation-receipt.json`. No new finding is inferred from an absent route which the design does not promise.',
'',
'Counts: P1 = 0, P2 = 1, P3 = 0. NOT DONE: step 8, the absent palette-button route only.',
]
write(REPORT,'\n'.join(lines)+'\n')

write(HERE/'README.md','''# C7.2b round 2 live review harness

Run from this worktree in Git Bash after the prescribed diagnostics release build:

    timeout 530 python source/review-c72b-r2/run.py 1

Cases 1-10 are the brief steps. Cases 44, 66, 81, 82, 88, 99, 101 and 110 are the focused controls recorded in the report. They use the same real foreground-checked pointer and scan-code input. The launcher deliberately omits --canvas-metrics, including the forced fallback of case 6. Requires Python, its image/numeric/MCP dependencies and an exclusive desktop.

The runtime is isolated under ignored runtime/. It contains all temporary projects, user preferences, service discovery, captures and logs and is removed at closure. No credential, remote or installed preference is changed. No sound source or unrelated service is touched. No product file is changed.

The prior harness is copied here so earlier review files remain untouched. cases.py supplies reusable input/capture helpers. round2.py defines this round. Supplemental merge helpers retain original observations and place their focused results in the main step packets. compact.py combines field captures and step supplements. finalize.py validates files, writes the report/receipt and removes only the verified runtime path. Run the merge helpers only after their supplemental cases have finished.

The source retains focused diagnostics so the finding can be reproduced. A failed historical timing sample or a corrected setup is explained in the report; it is not silently treated as a product finding. Full native marks without an existing palette button are recorded as the step 8 limit. No push or sign-in is performed.
''')

for p in HERE.glob('*.py'):
    value=p.read_text(encoding='utf-8').lstrip('\ufeff')
    write(p,value.encode('ascii','backslashreplace').decode('ascii'))
    py_compile.compile(str(p),doraise=True)

runtime=(HERE/'runtime').resolve()
assert runtime.parent==HERE.resolve() and runtime.name=='runtime'
assert ROOT.resolve() in runtime.parents
print('Verified cleanup target:',runtime)
for attempt in range(6):
    try:
        if runtime.exists():shutil.rmtree(runtime)
        break
    except PermissionError:
        if attempt==5:raise
        time.sleep(1)
assert not runtime.exists()

allowed=('reviews/M7-C7.2b-review-r2-live.md','reviews/evidence/M7-C7.2b-r2-live/','source/review-c72b-r2/')
changed=subprocess.check_output(['git','diff','--name-only','39b2d71f'],cwd=ROOT,text=True).splitlines()
assert all(any(n==p or n.startswith(p) for p in allowed) for n in changed),changed
assert not subprocess.check_output(['git','ls-files','source/review-c72b-r2/runtime'],cwd=ROOT,text=True).strip()
sha=hashlib.sha256((ROOT/'target/release/toontown.exe').read_bytes()).hexdigest()
assert sha=='90c095332d80b1ce936d09e87b15888cee4681c6cd117f73eb0c24f478c05644'
free=shutil.disk_usage(ROOT).free/2**30
assert free>160
files=sorted(E.iterdir());assert len(files)+1<=30
inventory=[]
for p in files:
    data=p.read_bytes()
    assert p.suffix in ('.json','.png')
    assert len(data)<(300000 if p.suffix=='.png' else 200000),(p.name,len(data))
    if p.suffix=='.json':
        assert not data.startswith(b'\xef\xbb\xbf') and b'\r' not in data
        assert b'"token":' not in data and b'Bearer ' not in data
        json.loads(data)
    inventory.append({'file':p.name,'bytes':len(data),'sha256':hashlib.sha256(data).hexdigest()})
receipt={'kind':'toontown.c72b.r2.live.validation','startingHead':'39b2d71ff80df5ac3f5f1c55dd469ea6863be6ec','binarySha256':sha,'build':[{'command':c,'exitCode':0} for c in ['pnpm install --frozen-lockfile','npm --prefix desktop run build:diagnostics','cargo build --release -p tt-desktop --features m0-diagnostics,tauri/custom-protocol -j 4']],'canvasMetrics':False,'runtimeRemoved':True,'runtimeTrackedFiles':0,'scopeOnlyAllowedFiles':True,'freeDiskGiB':round(free,1),'timingsIndicative':True,'findings':{'P1':0,'P2':1,'P3':0},'notDone':[{'step':8,'cause':'The playback-rate radio items have no palette buttons; product files must not be changed.'}],'fileCountIncludingReceipt':len(files)+1,'files':inventory}
write(E/'validation-receipt.json',json.dumps(receipt,indent=2,ensure_ascii=True)+'\n')
print('Validated',len(files)+1,'evidence files; free disk',round(free,1),'GiB; P1 0, P2 1, P3 0')
