import json
from pathlib import Path
for p in Path('reviews/evidence/M6-C6.2b-r3').glob('step*.json'):
 d=json.loads(p.read_text())
 def trim(x):
  if isinstance(x,list):return [trim(v) for v in x]
  if not isinstance(x,dict):return x
  r={}
  for k,v in x.items():
   if k in ['visibleText','trace','text','metrics','events','samples']:continue
   if k=='history':v={**{a:b for a,b in v.items() if a!='entries'},'entries':[{'index':z['index'],'label':z['label']} for z in v.get('entries',[])]}
   if k=='timeline':v={a:b for a,b in v.items() if a!='rows'}
   if k=='app':v={a:b for a,b in v.items() if a in ['selection','currentFrame','currentElementId','currentCell','frame','context','current','element','focusedPanel','activeView','modal']}
   if k=='canvas':v={a:b for a,b in v.items() if a in ['motionPoints','view','zoom','currentFrame','recording','recordDots','recordingHeld','lastGesture','gesture','preview']}
   if k=='controls':v=[{a:b for a,b in z.items() if a!='text' or z['id']=='functionEditor.header'} for z in v if z['id'] in ['functionEditor.header','functionEditor.channel','functionEditor.frame','functionEditor.value','functionEditor.pivotProjection','functionEditor.deleteKey']]
   if k=='plot' and isinstance(v,dict):v={a:b for a,b in v.items() if a!='mids'}
   r[k]=trim(v) if k!='controls' else v
  return r
 p.write_text(json.dumps(trim(d),ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
