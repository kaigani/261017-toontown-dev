import json,sys
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live'/f'step{int(sys.argv[1]):02}.json').read_text())
for k,v in d.items():
 if isinstance(v,dict) and 'position' in v:print(k,'position',v['position'],'total',v.get('total'),[(e['label'],e['index']) for e in v.get('entries',[])[-5:]])
 elif isinstance(v,dict) and v.get('swatch'):print(k,{x:v['swatch'].get(x) for x in ('name','kind','deformable','values')})
 elif k.endswith('Target') and isinstance(v,list):print(k,[(r['id'],r.get('value')) for r in v if r['id'].endswith('.name')])
 elif k=='assertions':print(k,[(a['check'],a['pass']) for a in v])
 elif k=='trace':print(v[-1300:])
 elif k.endswith('Comparison'):print(k,{a:v[a] for a in ('maxChannelDifference','changedPixels') if a in v})
 elif k in ('new0','new1'):print(k,[(r['id'],r.get('value')) for r in v if r['id']=='colour.newPalette.value'])
 elif k.lower().endswith(('selection','typed')):print(k,v)
 elif k.endswith('Alpha'):print(k,[(r['id'],r.get('value')) for r in v if r['id'].endswith(('.field.a','.alphaSlider'))])
 elif k in ('drawn-drawingView','filled-drawingView','erased-drawingView','erase-undone-drawingView'):
  g=v['summary'].get('lastGesture',{});print(k,'tool',g.get('tool'),'status',g.get('status'),'code',g.get('code'),'commands',g.get('commands'))
