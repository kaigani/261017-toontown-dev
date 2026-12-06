import json
from pathlib import Path
root=Path('.');folder=root/'reviews/evidence/M6-C6.2b-r2d'
data={n:json.loads((folder/f'step{n}.json').read_text()) for n in range(1,27)}
assert all(not q.get('error') for q in data.values())
texts=[
"DONE - Real Motion palette click, P2 selected. Camera capture inspected: filled squares at keys 1, 10, 20; smaller hollow square at the control.",
"DONE - Properties started on Tool options. Real key10 click shows Motion point, Owner P2, Frame 10 and its position (2,1,2).",
"DONE - Pre-drag zoom .25, camera Z16, point Z2: 40 pixels/field at Z0, 45.714286 at Z2. Expected (2.875,.5625,2); observed exactly. Held capture shows preview through the pointer. History 11/12/11.",
"DONE - Click at canvas (290,213) inserts control (0.004957,.457237,1.090483), projected within a pixel of the click. Keys remain 1/10/20. History 11/12/11.",
"DONE - Alternate/add-key modifier is Alt (scene gesture mapping, SI-237). At current frame15, empty-space Alt-click adds key15 at the clicked projection. Two Escapes dismiss native menu mode; GUI-thread menu flag checked.",
"DONE - Real control click then physical Delete removes the control, retains P2; history 11/12/11 after one undo.",
"DONE - Real key10 selection then Select palette click clears point selection (functionEditor ids empty). Delete removes P2, staging selection becomes empty; one undo restores P2.",
"DONE - Page Next from key1 traverses key10/control/key20; Previous returns control/key10/key1. Page follows; frames 10/10/20 then 20/10/1.",
"DONE - Typed X3 is stored. Typed Frame12 moves key10 to12. 12.5 and occupied20 are refused with explanatory lines, field restores12 and history does not advance.",
"DONE - First-key unlock refuses in a message box naming the endpoint reason. Dismissed it, then middle unlock creates control with noneditable derived frame; relock restores integer key10.",
"DONE - Tension scrolled into view. Held Camera capture differs from initial curve; release stores .66, matching slider. History 11/12/11.",
"NOT DONE - Physical two-point selection could not be established: Shift-click replaces selection; Ctrl-click temporarily uses Select and retains the prior point. scene_gesture.rs motion_commands always selects [point]; builder slider rows seed selection by agent. Agent-seeded pair plus real slider applies .66 to both in one step, but does not complete the requested modifier-click sentence.",
"DONE - Control selection disables Constant segment; scale/rotation/pivot rows are absent (unavailable), rather than rendered disabled. Key10 exposes them; typed Rotation45 creates/sets rotation10=45. The quoted requirement says keyframes only, so absence is not a finding.",
"DONE - Page Add keyframe at5 adds key5; Add control at7 adds a control near passage6.989. Selected that new control, then real Remove deletes it.",
"DONE - Centimetres: point X2 displays5.08; typing5.08 retains X2 fields. Camera Z16 displays40.64. Preferences are isolated per launch.",
"DONE - Camera Name and Resolution are text, not editable controls. Z20/Roll15/FOV60 each add one step and camera get agrees. Current camera set before FOV captures; framing visibly shrinks. FOV0/180 retain60 with 1-to-179 refusal lines.",
"DONE - From D and Tool options, real Animation > Select Current Camera selects the scene's current Camera (the default camera, not the additional test camera). Timeline row is selected/current and Element page shows its fields; no history step.",
"DONE - Real Record palette click shows panel. Window menu closes it while tool remains record; Select then Record reopens it.",
"DONE - Inspected capture: bounding box, eight square scale handles, centre cross, rotation disc on a stem. Arc from disc creates rotation only from frame1. One undo restores.",
"DONE - Press 8 pixels right and 8 above top-right corner, arc: rotation keys only. Press corner itself: scale.x/scale.y keys only; every paired value equal. One undo per recording.",
"DONE - Held translate from1 reads22 then44; release60, the last key. Second held recording cancelled with physical Escape: prior 60 keys/history unchanged and frame returns60.",
"DONE - During drag, physical period and Shift+R leave tool record and no extra document steps. Release creates one Record Motion step; post-release period advances45 to46. Initial longer run ended beyond scene range, so repeated within range to exercise post-release stepping.",
"DONE - Key copy and key target: X,Y,Z,tension,continuity,bias,angle,rotation pivot,scale X/Y enabled; scale pivot disabled. Agent node options: pivotAppliesTo=rotation. Control copy: only X/Y/Z/TCB enabled; angle, both pivots and scales disabled.",
"DONE - Fresh Edit menu Paste Special Again disabled. X-only Paste Special changes key10 X2 to-2; real Again on key20 opens no dialog and changes X4 to-2 only. Y/Z/TCB unchanged (derived control passage recomputes).",
"DONE - Person's Cut Special opens Cut Channel Keys. Rotation-only removes rotation1/10, retaining all position keys and P2. Agent staging edit.cutSpecial refuses command.disabled/useChannelCut, names anim.channel.cut; P2 remains.",
"DONE - Translate recording creates position keys at approximately24 fps in one step. Timeline Copy Keys from P2 frames1-10 and Paste Keys at25 adds keys25/34 in one step; undo restores. Real Grabber drag pans Camera frame40px right/20px down, no document/history change."
]
lines=['# M6 C6.2b round 2 live D','',
'Test head b860dcab, product head 900c34b9, branch review/m6-c62b-r2.',
'Existing release from session C reused; no rebuild. Fresh isolated application',
'launch per step, --canvas-metrics, diagnostics/agent connection, port9237.',
'Display scaling100 percent, DPR1. Free disk401 GB at start.',
'Scene rebuilt per launch: D drawing exposed1-5 under P1, P2 keys1/10/20,',
'control between10/20, rotation1/10, camera, scene48 frames/24fps, current1.',
'Default project camera retained; additional camera used for camera field tests.',
'Properties visible. No function editor panel opened or exercised.',
'Foreground checked before every input; keys use physical scan codes, pointer',
'moves in six small increments. Recording moves paced across real time.',
'Only launched application PID stopped. No product/builder files changed.','',
'## Findings','','P1 0, P2 0, P3 0. No established requirement violation.',
'Coverage limitation in step12 is not a pass and is not assigned a severity.','',
'## Round 1 status','']
for ident,reason in [
('C62B-R1A-02','CLOSED - real point click brings its Motion point page forward.'),
('C62B-R1B-01','CLOSED - Record selection shows/reopens options.'),
('C62B-R1B-02','CLOSED - drawn rotation handle records rotation only.'),
('C62B-R1B-03','CLOSED - frame advances22/44 while held.'),
('C62B-R1B-04','CLOSED - frame/tool shortcuts blocked; work after release.'),
('C62B-R1B-05','CLOSED - Again menu exists and repeats X-only without dialog.'),
('C62B-R1B-06','CLOSED - camera staging/Timeline/page all agree.'),
('C62B-R1S-05','CLOSED - leaving Motion clears points; Delete removes selected node.'),
('C62B-R1S-06','CLOSED - point and camera distances convert by2.54.')]:lines.append(ident+': '+reason)
lines+=['','## Steps','']
for n,text in enumerate(texts,1):
 lines += [str(n)+'. '+text,'   Evidence: evidence/M6-C6.2b-r2d/step'+str(n)+'.json.','']
lines+=['## Recording drag durations','']
for n in [19,20,21,22,26]:
 for d in data[n].get('durations',[]):lines.append(f"- Step{n}, {d['label']}: {d['seconds']:.3f} seconds.")
lines+=['','## Not covered','',
'Step12 physical modifier-click multi-selection. Its cause was established by',
'real Shift/Ctrl attempts and the gesture command mapping; multi-target slider',
'behavior was separately verified with agent selection. No claim that the',
'written keyframes-only rule requires hidden rows to be rendered disabled.',
'Excluded function-editor findings, budgets/timing requirements, smoothing,',
'Top/Side recording refusal, bones/skeletons, open spec issues, provisional',
'keys and other platforms were not tested.',
'',
'Captures inspected locally and kept in ignored runtime folders; committed',
'evidence contains reduced text/JSON only. Harness retries repaired wrong',
'paths, modal dismissal, selected-point setup, view refresh and offscreen',
'Timeline coordinates before the final assessment. Each step committed/pushed.',
'',
'P1 0, P2 0, P3 0. 25 steps DONE; step12 NOT DONE as specified above.']
(root/'reviews/M6-C6.2b-review-r2-live-d.md').write_text('\n'.join(lines)+'\n',encoding='utf-8',newline='\n')
# Reduce receipts to facts needed to audit actions; no raw logs or credentials.
for n,q in data.items():
 q.pop('bindings',None);q.pop('gestures',None);q.pop('trace',None)
 for x in q.get('checks',[]):
  h=x['history'];x['history']={k:h[k] for k in ['position','total']}
  app=x['app'];x['app']={k:app[k] for k in ['frame','element','scene','selection','focusedPanel','modal']}
  cv=x['canvas'];x['canvas']={k:v for k,v in cv.items() if k in ['motionPoints','furniture','gesture','camera','selection']}
  x['fields']=[f for f in x['fields'] if any(f['id'].startswith(p) for p in ['properties.motionPoint','properties.camera','properties.page'])]
 for r in q.get('recorded',[]):
  r['history']={k:r['history'][k] for k in ['position','total','entries']}
  r['state']={k:r['state'][k] for k in ['frame','scene']}
  for f in r['functions']:
   f['keys']=[{'frame':k['frame'],'value':k['value']} for k in f['keys']]
 q.pop('timelineMenus',None)
 (folder/f'step{n}.json').write_text(json.dumps(q,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
print('report lines',len(lines),'largest receipt',max(p.stat().st_size for p in folder.glob('*.json')))
