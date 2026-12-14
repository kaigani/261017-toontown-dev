import json
from pathlib import Path
p=Path('reviews/evidence/M6-C6.1c-r3/step1.json');d=json.loads(p.read_text())
for x in d['checks']:
 def mat(state):
  q=state['view'];z=160*q['zoom'];return [z,0,0,-z,640-z*q['centre']['x'],343.5+z*q['centre']['y']]
 b=x['orthoBefore']['planeToView'] if x['orthoBefore'] else mat(x['before']);a=x['orthoAfter']['planeToView'] if x['orthoAfter'] else mat(x['after'])
 r=x['canvas'];u=(round(x['from'][0])+round(x['to'][0]))/2-r['x'];v=(round(x['from'][1])+round(x['to'][1]))/2-r['y']
 det=b[0]*b[3]-b[1]*b[2];px=(b[3]*(u-b[4])-b[2]*(v-b[5]))/det;py=(-b[1]*(u-b[4])+b[0]*(v-b[5]))/det
 mapped=[a[0]*px+a[2]*py+a[4],a[1]*px+a[3]*py+a[5]]
 x['fitCheck']={'rectangleSceneMiddleInFinalPixels':mapped,'viewMiddle':[r['width']/2,r['height']/2],'fittedRegionSize':[160*x['after']['view']['zoom']/x['before']['view']['zoom'],100*x['after']['view']['zoom']/x['before']['view']['zoom']]}
 if x['type']=='top' and x['start']['zoom']==1:x['namedEnclosedElements']=['G500','G501']
 print(x['type'],x['fitCheck'])
p.write_text(json.dumps(d,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')