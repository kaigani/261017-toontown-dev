import json
from pathlib import Path
p=Path('reviews/evidence/M6-C6.1c-r3/step3.json');d=json.loads(p.read_text())
for x in d['checks']:
 if isinstance(x.get('gesture'),str):
  g=json.loads(x['gesture']).get('lastGesture',{})
  x['gesture']={'tool':g.get('tool'),'status':g.get('status'),'eventTypes':[e['type'] for e in g.get('events',[])],'commands':[c['commandId'] for c in g.get('commands',[])]}
  print(x['action'],x['gesture'],'ui',x.get('ui','')[-250:])
p.write_text(json.dumps(d,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
p=Path('source/review-c61c-r3/live.py');s=p.read_text()
s=s.replace("  (ROOT/'reviews/evidence", """  for x in out.get('checks',[]):
   if isinstance(x.get('gesture'),str):
    g=json.loads(x['gesture']).get('lastGesture',{})
    x['gesture']={'tool':g.get('tool'),'status':g.get('status'),'eventTypes':[e['type'] for e in g.get('events',[])],'commands':[cc['commandId'] for cc in g.get('commands',[])]}
  (ROOT/'reviews/evidence""")
p.write_text(s,encoding='utf-8',newline='\n')