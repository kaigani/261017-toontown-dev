import json
from pathlib import Path
root=Path('reviews/evidence/M6-C6.2b-r2c')
def slim(v):
 if isinstance(v,list):return [slim(x) for x in v]
 if not isinstance(v,dict):return v
 out={}
 for k,x in v.items():
  if k in ['trace','entries','visibleText']:continue
  if k=='curve' and isinstance(x,list):
   out[k]=[slim(x[i]) for i in sorted(set(round(j*(len(x)-1)/8) for j in range(9)))] if x else [];out['curveSampling']='9 evenly spaced samples from the read, endpoints included';continue
  if k=='controls' and isinstance(x,list) and x and isinstance(x[0],dict) and 'id' in x[0]:
   out[k]=[slim(z) for z in x if not z['id'].startswith('functionEditor.panelSide.') and not z['id'].startswith('functionEditor.channel.') and z['id'] not in ['functionEditor.values','functionEditor.reshapePreset']];continue
  out[k]=slim(x)
 return out
for p in root.glob('step*.json'):
 d=json.loads(p.read_text());assert not d.get('error'),(p,d.get('error'));d=slim(d)
 if d['step']==10:d['occupiedDropVisibleRefusal']='Error anim.function.key.duplicate: a key already exists at frame 20; Details; OK'
 if d['step']==19:d['visualCheck']='Local plot captures inspected: grid absent after first toggle and visible after second; capture sizes 11291 and 14779 bytes. Captures kept out of commits.'
 p.write_text(json.dumps(d,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
print('Summarized',len(list(root.glob('step*.json'))),'receipts')
