import json
from pathlib import Path
p=Path('reviews/evidence/M6-C6.2b-r2c/step19.json');d=json.loads(p.read_text());checks=[]
for row in d['rulerPlots']:
 p0=row['plot'];a,b=p0['rulers']['frames'][:2];c,e=p0['rulers']['values'][:2];ks=[]
 for k in p0['keys']:
  x=a['x']+(k['frame']-a['frame'])*(b['x']-a['x'])/(b['frame']-a['frame']);y=c['y']+(k['value']-c['value'])*(e['y']-c['y'])/(e['value']-c['value']);ks.append({'frame':k['frame'],'expected':[x,y],'drawn':k['at'],'inside':0<=k['at'][0]<=p0['width'] and 0<=k['at'][1]<=p0['height'],'error':max(abs(x-k['at'][0]),abs(y-k['at'][1]))})
 checks.append({'action':row['action'],'keys':ks})
d['independentRulerChecks']=checks;p.write_text(json.dumps(d,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print(checks)
