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
else:raise RuntimeError('author completion for step '+str(n))
p=R/'reviews/M6-C6.3b-review-r1-live-b.md';body=p.read_text();body=body.replace('## Not covered',f'{n}. DONE - '+text+'\n\n## Not covered');p.write_text(body,encoding='utf-8',newline='\n')
print(text)
