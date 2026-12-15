import json
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[2];OUT=ROOT/'reviews/evidence/M7-C7.1b-r1b'
a=json.loads((OUT/'step13.json').read_text());b=json.loads((OUT/'step313.json').read_text())
out={'drawingAndCameraSamples':{k:v['samples']['Red'] for d in (a,b) for k,v in d.items() if isinstance(v,dict) and 'samples' in v},'scope':a['afterStyleSwitch'],'restartSwatch':b.get('restartedSwatch')}
im=Image.open(OUT/'step13-export.png').convert('RGB');cs=dict((rgb,count) for count,rgb in im.getcolors(im.width*im.height));out['exportExactColourCounts']={str(rgb):cs.get(rgb,0) for rgb in [(255,40,80),(128,0,0),(112,0,0)]};out['exportImageToCamera']=a['export']['imageToCamera']
(OUT/'step13-style-summary.json').write_text(json.dumps(out,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(out,indent=2))
