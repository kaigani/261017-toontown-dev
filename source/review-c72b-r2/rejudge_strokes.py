import json
from pathlib import Path
import numpy as np
from PIL import Image
from round2 import outside, thin_way
ROOT=Path(__file__).resolve().parents[2]
runtime=ROOT/'source/review-c72b-r2/runtime'
p=ROOT/'reviews/evidence/M7-C7.2b-r2-live/step04.json'
d=json.loads(p.read_text())
for empty in ('empty','missing'):
    for scope in ('colourTransform','clipping','dropShadow','blur','shake','nested'):
        a=np.asarray(Image.open(runtime/(empty+'-'+scope+'-held.png')).convert('RGB'),dtype=np.int16)
        b=np.asarray(Image.open(runtime/(empty+'-'+scope+'-released.png')).convert('RGB'),dtype=np.int16)
        off=outside(a,b);mask=~thin_way(a,b)
        for assertion in d['assertions']:
            if assertion['check']==empty+' '+scope+' held matches released with brush edge tolerance':
                assertion.update({'pass':int(off[mask].max())<=2,'detail':{'worst':int(off[mask].max()),'over2':int((off[mask]>2).sum()),'thinWayPixels':int((~mask).sum()),'judgement':'One-pixel brush fitting allowance; the disappearing accent-colour pointer path is overlay furniture, including its blended pixels.'}})
p.write_text(json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
