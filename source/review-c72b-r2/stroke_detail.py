import json
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw
R=Path(__file__).resolve().parents[2];W=R/'source/review-c72b-r2/runtime';E=R/'reviews/evidence/M7-C7.2b-r2-live'
for name in ('empty-shake','rectangle-shake-0.5','rectangle-shake-0'):
    a=Image.open(W/(name+'-held.png')).convert('RGB');b=Image.open(W/(name+'-released.png')).convert('RGB')
    aa=np.asarray(a,dtype=np.int16);bb=np.asarray(b,dtype=np.int16);delta=np.abs(aa-bb).max(axis=2);ys,xs=np.where(delta>2)
    box=(max(0,int(xs.min())-8),max(0,int(ys.min())-8),min(a.width,int(xs.max())+9),min(a.height,int(ys.max())+9))
    ca=a.crop(box);cb=b.crop(box);ca=ca.resize((ca.width*3,ca.height*3));cb=cb.resize((cb.width*3,cb.height*3))
    out=Image.new('RGB',(ca.width*2,ca.height+20),'white');out.paste(ca,(0,20));out.paste(cb,(ca.width,20));d=ImageDraw.Draw(out);d.text((3,3),'held',fill='black');d.text((ca.width+3,3),'released',fill='black');out.save(E/(name+'-detail.png'),optimize=True)
    print(name,'box',box,'rawover2',len(xs))
