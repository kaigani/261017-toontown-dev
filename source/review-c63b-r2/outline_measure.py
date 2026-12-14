import json,math
from pathlib import Path
from PIL import Image
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M6-C6.3b-r2-live'
a=Image.open(E/'step20-outline-on.png').convert('RGB');b=Image.open(E/'step20-outline-off.png').convert('RGB');k=Image.open(E/'step20-export.png').convert('RGBA');w,h=k.size
outline=[(x,y) for y in range(h) for x in range(w) if max(abs(a.getpixel((x,y))[v]-b.getpixel((x,y))[v]) for v in range(3))>32]
edge=[]
for x in range(w//2-20,w-5):
 ys=[y for y in range(3,h-3) if k.getpixel((x,y))[3]>200 and min(k.getpixel((x,y))[:3])<240]
 if ys and min(ys)>8:edge.append((x,min(ys)))
chosen=[edge[round(i*(len(edge)-1)/9)] for i in range(10)]
samples=[{'at':p,'distance':min(math.dist(p,t) for t in outline)} for p in chosen]
q=json.loads((E/'step20.json').read_text());q.update(bentEdgeSamples=samples,maxOutlineDistance=max(p['distance'] for p in samples),outlinePixelCount=len(outline));(E/'step20.json').write_text(json.dumps(q,indent=1,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print(samples)
