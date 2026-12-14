import json,sys
from pathlib import Path
R=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(R/'source/review-c63b-a'))
import bootstrap as B
d=B.D.Cdp(B.D.CDP_PORT)
if sys.argv[1]=='colour':
 print(d.js('(()=>{let e=document.querySelector(`[data-tt-id="properties.skeleton.boneColour"]`);let r=e.getBoundingClientRect();return {rect:r.toJSON(),hit:document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)?.outerHTML,active:document.activeElement?.outerHTML}})()'))
 r=d.js('document.querySelector(`[data-tt-id="properties.skeleton.boneColour"]`).getBoundingClientRect().toJSON()')
 actions=[{'click':[r['x']+r['width']/2,r['y']+r['height']/2]}]
else:actions=json.loads(sys.argv[1])
(R/'source/review-c63b-b/runtime/control.json').write_text(json.dumps(actions),encoding='utf-8')
