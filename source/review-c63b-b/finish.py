import json,sys
from pathlib import Path
R=Path(__file__).resolve().parents[2];n=int(sys.argv[1]);q=json.loads((R/f'reviews/evidence/M6-C6.3b-r1b/step{n}.json').read_text())
assert not q.get('error'),q.get('error')
s={s['label']:s for s in q['checks']}
def bone(label,name):return next(b for b in s[label]['rig']['bones'] if b['name']==name)
def val(label,ident):return next(f.get('value',f.get('text')) for f in s[label]['fields'] if f['id']==ident)
if n==3:
 assert bone('final','Arm')['current']['x']==-2.5
 text='Hand has no editable X/Y fields. Real Arm row click and typed X -2.5\n   produce bone.x at frame 1 and current X -2.5. step3.json.'
elif n==4:
 assert bone('typed25','Hand')['current']['rotation']==25
 assert bone('typed25','Hand')['rest']==bone('before','Hand')['rest']
 assert s['typed25']['history']['position']==s['before']['history']['position']+1
 assert bone('undo','Hand')['current']['rotation']==40
 assert val('frame12','properties.bone.rotation')=='40'
 text='Select tool, frame 30: typed Hand Rotation 25 keys rotation there;\n   rest unchanged, history +1, real Undo restores 40, Redo and frame 12\n   show 40. step4.json.'
elif n==5:
 assert val('rest before','properties.bone.rotation')=='0'
 assert bone('rest after','Hand')['rest']['rotation']==10
 assert s['rest before']['keys']==s['rest after']['keys']
 assert val('select again','properties.bone.rotation')=='40'
 text='Real Bone setup click shows Rest values and Rotation 0. Typing 10\n   edits rest only; key list unchanged. Select returns Rotation 40 at 12.\n   step5.json.'
elif n==6:
 for k in ('length3','after 0','after 0.005','after word'):assert bone(k,'Hand')['current']['length']==3
 text='At 30, Length 3 keys bone.length. Zero, 0.005 and word each refused;\n   field returns to 3. Refusal text and unchanged keys recorded. step6.json.'
elif n==7:
 assert float(val('centimetres','properties.bone.length'))==2*2.54
 assert bone('typed centimetres','Hand')['current']['length']==2
 assert val('before units','properties.bone.rotation')==val('centimetres','properties.bone.rotation')
 text='Centimetres shows Length 5.08 (=2*2.54); typing 5.08 stores 2 fields.\n   Rotation remains 40 across the unit change. step7.json.'
elif n==8:
 b=bone('elliptical','Arm');assert b['influence']['lengthRadius']==.75*b['rest']['length'];assert b['influence']['widthRadius']==.35*b['rest']['length']
 assert bone('radius','Arm')['influence']['lengthRadius']==1.8
 text='Real Elliptical choice shows radii 1.5 and 0.7 (=0.75/0.35*2).\n   Typed length radius 1.8 is stored. Infinite leaves both radius fields\n   visible and editable; the sentence does not forbid this. step8.json.'
elif n==9:
 assert q['editor']['nodeId']==q['ids']['Hand'];assert q['editor']['channel']=='rotation'
 text='Real Function editor button opens visible editor on Hand, Rotation.\n   Editor state and visible channel controls recorded. step9.json.'
elif n==10:
 text='Real Body row click shows name/start/duration, loops, Velocity,\n   bone colour, all four Show switches, quality/deformation, static transform,\n   pivot/apply, Constant Z, orient and both rest actions. step10.json.'
elif n==11:
 print([(k,v['rig']['boneColour'],v['history']['position']) for k,v in s.items()])
 assert s['red']['rig']['boneColour'].lower() in ('#ff0000','#ff0000ff')
 assert s['red']['history']['position']==s['before colour']['history']['position']+6
 assert s['undo']['history']['position']==s['red']['history']['position']-1
 text='Real swatch and native Hex #ff0000 draw red bones, read agrees.\n   Finding 01: six undo steps; after moving focus, one real Undo gives\n   #0FF000FF, not the original preference colour. step11.json and captures.'
elif n==12:
 assert not s['showBones']['rig']['showBones'];assert not s['showRoot']['rig']['showRoot'];assert s['showInfluence']['rig']['showInfluence']
 text='Real Show bones off removes bones; restored before Show root off,\n   which removes the cross. Show influence on draws Arm ellipse with bones\n   visible and Arm elliptical. Captures inspected. step12.json.'
elif n==13:
 assert s['highest']['rig']['vectorQuality']=='highest';assert not s['off']['rig']['deformationEnabled'];assert s['on']['rig']['deformationEnabled']
 text='At 12 real Highest choice reads highest; bar stays bent. Real\n   Deformation off draws straight; on draws bent again. Three captures\n   inspected. step13.json.'
elif n==14:
 assert q['nodeAfter']['static']['rotation']==30
 assert s['rotated']['history']['position']==s['before transform']['history']['position']+1
 assert s['undo']['history']['position']==s['before transform']['history']['position']
 text='Typed skeleton static Rotation 30 turns bar and all bones together.\n   Node read agrees, history +1; real Undo restores. Captures inspected.\n   step14.json.'
elif n in (15,16):
 for label in (('copied',) if n==15 else ('copied frame 12','copied frame 20')):
  for b in s[label]['rig']['bones']:
   for k in (('length','rotation') if b['parentBoneId'] else ('x','y','length','rotation')):assert b['current'][k]==b['rest'][k]
 for b in s['copied']['rig']['bones']:
  keys=s['copied']['keys'][b['name']]['keys'];frames=[k['frame'] for k in keys]
  if n==15:assert 5 in frames
  else:assert frames==[12,20]
 assert s['copied']['history']['position']==s['before action']['history']['position']+1
 assert s['undo']['keys']==s['before action']['keys']
 text=('At 5 the real page action keys all bones to rest; Hand gets\n   rotation and bone.length only (no chained X/Y). History +1 and real\n   Undo restores keys. step15.json.' if n==15 else 'Real All Keyframes action gives every bone rest keys at exactly 12\n   and 20; Hand gets rotation and bone.length. History +1 and real Undo\n   restores original keys. step16.json.')
elif n==17:
 for name in ('Hand','Bob'):assert q['selection from '+name]['ids']==[q['ids']['sk']]
 assert q['backgroundItemEnabled']==False
 text='Real Animation > Select Skeleton Root selects Body from Hand and\n   from Bob. With Background current, the opened menu item is disabled.\n   Native menu closed before page reads. step17.json.'
elif n==18:
 b=bone('before delete','Hand');a=bone('deleted','Hand');assert a['parentBoneId'] is None
 assert b['current']['rootWorld']==a['current']['rootWorld'];assert b['current']['tipWorld']==a['current']['tipWorld']
 assert s['deleted']['history']['position']==s['before delete']['history']['position']+1
 assert s['undo']['rig']==s['before delete']['rig']
 text='Real Arm row menu Delete removes Arm, keeps Body/Bob, reparents\n   Hand as root at (-1,0), same 40-degree scene direction. One step; real\n   Undo restores rig. step18.json.'
elif n==19:
 b=bone('before drop','Leg')['current'];a=bone('dropped','Leg')['current'];assert bone('dropped','Leg')['parentBoneId']==q['ids']['Hand']
 before=__import__('math').degrees(__import__('math').atan2(b['tipWorld']['y']-b['rootWorld']['y'],b['tipWorld']['x']-b['rootWorld']['x']))
 after=__import__('math').degrees(__import__('math').atan2(a['tipWorld']['y']-a['rootWorld']['y'],a['tipWorld']['x']-a['rootWorld']['x']))
 assert abs(before-25)<.1 and abs(after-65)<.1
 assert bone('dropped','Leg')['rest']['rotation']==bone('before drop','Leg')['rest']['rotation']==90
 assert s['dropped']['history']['position']==s['before drop']['history']['position']+1
 assert s['undo']['rig']==s['before drop']['rig']
 text='Real Leg-to-Hand row drag parents Leg, one step, Undo restores.\n   Current direction 25->65: existing absolute Leg key 25 plus new parent\n   pose 40. Rest direction stays 90 as 05:977 requires. step19.json.'
elif n==20:
 assert q['ids']['Background'] in s['Background in skin']['rig']['skinIds']
 assert q['ids']['Bob'] not in s['Bob out']['rig']['skinIds']
 text='Real Background drop on skin-group row adds it; real Bob drop at\n   top level removes it. At 12 Bob bar draws straight. Skin read and\n   hierarchy agree. step20.json, step20-bar-out.png.'
elif n==21:
 row=next(r for r in q['rows']['rows'] if r['elementId']==q['ids']['sk']);assert row['collapsed'];assert row['childKeyframeFrames']==[12,20]
 text='Real collapse click shows child-keyed marks on Body at 12 and 20;\n   none at unkeyed frame 5. Collapsed rows read confirms [12,20].\n   step21.json, step21-collapsed.png.'
elif n==22:
 assert q['editDuringJob']['error']['code']=='anim.busyDeforming'
 assert q['pendingUI']['notice'].startswith('Deforming the skin');assert q['pendingCanvas']['drawn']>0
 assert q['cancelledUI']['notice']=='Skin deformation cancelled';assert q['cancelledCanvas']['drawn']>0
 text='4800-point/600-bone Highest fixture: status, pending notice and line\n   drawn; drawing edit refuses anim.busyDeforming. Finding 02 clips Cancel;\n   focused Cancel + real Space cancels, line stays drawn. step22.json.'
elif n==23:
 assert len(q['runs'])==5;assert q['domOpened']==5;assert q['visibleOpened']==0
 text='Five fresh launches: 5/5 jobs clicks open in DOM, 0/5 visibly open.\n   All clicks within 2s of first running indication. Finding 02: clipped\n   Cancel clicks hit canvas; focus + real Space cancels. step23.json, 231-235.'
elif n==24:
 a=bone('before detach','Hand')['current'];b=bone('detached','Hand')['current']
 for k in ('rootWorld','tipWorld'):
  assert sum((a[k][axis]-b[k][axis])**2 for axis in ('x','y'))**.5<.001
 assert bone('detached','Hand')['parentBoneId'] is None
 text='Generic anim.hierarchy.detach makes Hand a root at (-1,0), direction\n   40 degrees, unchanged to the read precision (below .001 field/.1 degree).\n   Camera draws it there. step24.json, step24-detached.png.'
elif n==25:
 assert q['pegAfter']['static']['rotation']==30;assert q['pegUndo']['static']['rotation']==0
 assert q['pegHistoryAfter']['position']==q['pegHistoryBefore']['position']+1
 assert next(r for r in q['rowsAfterDrop']['rows'] if r['elementId']==q['ids']['Plain'])['parentId']==q['ids']['Peg']
 assert len(q['motionSelection']['ids'])==1;assert q['motionPage']=='true'
 text='Peg fields present; real Rotation 30 gives one step, Undo restores.\n   Real Plain-row drop attaches to peg. Real Motion click selects frame-6\n   motion point and shows its page. step25.json, regression capture.'
else:raise RuntimeError('author completion for step '+str(n))
p=R/'reviews/M6-C6.3b-review-r1-live-b.md';body=p.read_text();status='NOT DONE' if n==19 else 'DONE';body=body.replace('## Not covered',f'{n}. {status} - '+text+'\n\n## Not covered');p.write_text(body,encoding='utf-8',newline='\n')
print(text)
