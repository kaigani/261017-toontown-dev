import json
from pathlib import Path
from PIL import Image,ImageDraw
ROOT=Path(__file__).resolve().parents[2]
E=ROOT/'reviews/evidence/M7-C7.2b-r2-live'
for main,extra in ((4,44),(6,66)):
    a=E/f'step{main:02}.json';b=E/f'step{extra:02}.json'
    if b.exists():
        data=json.loads(a.read_text());data['supplement']=json.loads(b.read_text())
        encoded=json.dumps(data,separators=(',',':'),ensure_ascii=True)+'\n'
        if len(encoded.encode())>200000:raise RuntimeError('packet exceeds limit')
        a.write_text(encoded,encoding='utf-8',newline='\n');b.unlink()
parts=[]
for part in ('x','y','scaleX','scaleY','skew'):
    p=E/('step05-'+part+'.png')
    if p.exists():
        im=Image.open(p).convert('RGB');im.thumbnail((600,420));parts.append((part,im,p))
if parts:
    out=Image.new('RGB',(1200,3*440),'white');draw=ImageDraw.Draw(out)
    for i,(name,im,p) in enumerate(parts):
        x=i%2*600;y=i//2*440;out.paste(im,(x,y+20));draw.text((x+2,y+2),name+' held / released',fill='black')
    target=E/'step05-shadow-fields.png';out.save(target,optimize=True)
    if target.stat().st_size>300000:raise RuntimeError('capture exceeds limit')
    for _,_,p in parts:p.unlink()
report=ROOT/'reviews/M7-C7.2b-review-r2-live.md'
text=report.read_text().replace('`step44.json`','`step04.json#supplement`').replace('`step66.json`','`step06.json#supplement`')
report.write_text(text,encoding='utf-8',newline='\n')
