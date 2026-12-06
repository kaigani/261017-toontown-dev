import json,sys
from pathlib import Path
r=Path(__file__).resolve().parents[2];n=int(sys.argv[1])
p=r/f'reviews/evidence/M6-C6.2b-r4/step{n}.json'
d=json.loads(p.read_text())
def trim(v):
 if isinstance(v,list):return [trim(x) for x in v]
 if not isinstance(v,dict):return v
 if 'rulers' in v and 'keys' in v:
  return {k:trim(v[k]) for k in ['keys','rulers','controlPoints','frames','values'] if k in v}
 return {k:trim(x) for k,x in v.items() if k not in ['visibleText','trace','history','app','mids']}
d=trim(d);p.write_text(json.dumps(d,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
print('ERROR',d.get('error'))
for q in d.get('checks',[]):
 print(q['label'],q['editor'].get('selectedFrames'),[(v['id'],v.get('value')) for v in q['controls'] if v['id'] in ['functionEditor.frame','functionEditor.value']],q.get('plot'))
for q in d.get('zooms',[]):
 def zooms(z):return {k:v.get('view',{}).get('zoomX') if k=='editor' else v.get('zoomLevel') if k=='timeline' else v.get('zoom') for k,v in z.items()}
 print(q['label'],zooms(q['before']),zooms(q['after']))
print('PAN',d.get('panBefore'),d.get('panAfter'))
print('TABS',d.get('panelTabs'))
for q in d.get('checks',[]):
 print('HIGHLIGHT',q['label'],q.get('fullplot',{}).get('keys'))
