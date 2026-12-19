import json
from pathlib import Path
from PIL import Image,ImageDraw
root=Path(__file__).resolve().parents[2]
out=root/'reviews/evidence/M7-C7.3b-r2-live'
for p in list(out.glob('*-stopped.jpg'))+[out/'step106-follow.jpg']:
    if p.exists():p.unlink()
def shrink(v):
    if isinstance(v,float):return round(v,3)
    if isinstance(v,list):return [shrink(x) for x in v]
    if isinstance(v,dict):
        result={k:shrink(x) for k,x in v.items() if k not in ('controls','tools','timeline','diagnostic','trace')}
        if result.get('pass') is True:result.pop('detail',None)
        return result
    return v
for p in out.glob('step*.json'):
    data=shrink(json.loads(p.read_text()));p.write_text(json.dumps(data,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
for a,b in [(1,101),(2,102),(2,202),(3,103),(4,104),(6,106),(7,107),(8,108),(9,109),(9,209)]:
    base=out/('step%02d.json'%a);extra=out/('step%02d.json'%b)
    if base.exists() and extra.exists():
        data=json.loads(base.read_text());data.setdefault('supplements',{})[str(b)]=json.loads(extra.read_text());text=json.dumps(data,ensure_ascii=True,separators=(',',':'))+'\n'
        if len(text)>200000:raise RuntimeError('merged receipt too large: '+str(a))
        base.write_text(text,encoding='utf-8',newline='\n');extra.unlink()
live_images=sorted(out.glob('step108-*.jpg'))
if live_images:
    target=out/'step08-restarts.jpg';sheet=Image.open(target).convert('RGB') if target.exists() else Image.new('RGB',(1200,1260),'white');draw=ImageDraw.Draw(sheet)
    slots=['visible','far','range','visible-switch','far-switch','range-switch']
    for p in live_images:
        label=p.stem.removeprefix('step108-');i=slots.index(label);x=i%2*600;y=i//2*420;draw.rectangle((x,y,x+599,y+419),fill='white');im=Image.open(p).convert('RGB');im.thumbnail((590,390));sheet.paste(im,(x,y+22));draw.text((x+3,y+3),p.stem,fill='black')
    sheet.save(target,quality=64,optimize=True)
    if target.stat().st_size>=300000:raise RuntimeError('restart sheet too large')
    for p in live_images:p.unlink()
images=[p for p in sorted(out.glob('step08-*.jpg')) if p.name!='step08-restarts.jpg']
if len(images)>1:
    sheet=Image.new('RGB',(1200,3*420),'white');draw=ImageDraw.Draw(sheet)
    for i,p in enumerate(images):
        im=Image.open(p).convert('RGB');im.thumbnail((590,390));x=i%2*600;y=i//2*420;sheet.paste(im,(x,y+22));draw.text((x+3,y+3),p.stem,fill='black')
    target=out/'step08-restarts.jpg';sheet.save(target,quality=64,optimize=True)
    if target.stat().st_size>=300000:raise RuntimeError('restart sheet too large')
    for p in images:
        if p!=target:p.unlink()
images=sorted(out.glob('step209-*.jpg'))+list(out.glob('step12-working.jpg'))
if len(images)>1:
    sheet=Image.new('RGB',(1200,1260),'white');draw=ImageDraw.Draw(sheet)
    for i,p in enumerate(images):
        im=Image.open(p).convert('RGB');im.thumbnail((590,390));x=i%2*600;y=i//2*420;sheet.paste(im,(x,y+22));draw.text((x+3,y+3),p.stem,fill='black')
    target=out/'step09-regression.jpg';sheet.save(target,quality=64,optimize=True)
    if target.stat().st_size>=300000:raise RuntimeError('regression sheet too large')
    for p in images:p.unlink()
files=list(out.iterdir());print('EVIDENCE',len(files),'files; max bytes',max(p.stat().st_size for p in files))
