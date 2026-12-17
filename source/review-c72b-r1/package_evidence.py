"""Package only this harness's completed evidence; originals remain in local git history."""
from pathlib import Path
import json
from PIL import Image,ImageDraw
ROOT=Path(__file__).resolve().parents[2]
OUT=ROOT/'reviews/evidence/M7-C7.2b-r1-live'
def remove(p):
    if p.resolve().parent!=OUT.resolve():raise RuntimeError('outside evidence folder')
    p.unlink(missing_ok=True)
index={}
for title,pattern in [('step01-creation-menus',['step01-*.png','step16-*.png']),('step03-pages','step03-*.png'),('step04-held-released','step04-*.png'),('step07-comparisons','step07-*.png'),('step08-shadows','step08-*.png'),('step10-presets','step10-presets-*.png'),('step17-pages','step17-*.png')]:
    patterns=pattern if isinstance(pattern,list) else [pattern]
    paths=[p for p in sorted({p for pat in patterns for p in OUT.glob(pat)}) if 'error' not in p.name and p.stem!=title]
    if not paths:continue
    ims=[Image.open(p).convert('RGB') for p in paths];width=max(im.width for im in ims);height=sum(im.height+20 for im in ims);sheet=Image.new('RGB',(width,height),'white');draw=ImageDraw.Draw(sheet);y=0
    for p,im in zip(paths,ims):draw.text((4,y+3),p.name,fill='black');sheet.paste(im,(0,y+20));y+=im.height+20;index[p.name]=title+'.png'
    target=OUT/(title+'.png');sheet.save(target,optimize=True)
    if target.stat().st_size>=300000:raise RuntimeError('contact sheet exceeds capture limit')
    for p in paths:remove(p)
for p in list(OUT.glob('*-error.png'))+list(OUT.glob('step00*'))+list(OUT.glob('step40-*.png'))+[OUT/'step19-switchMenu.png',OUT/'step19-switchMenuTrue.png']:remove(p)
groups={'pages-results':[1,3,6,16,22,33],'pictures-results':[4,5,7,8,9,11,12,40,41,55,77,120],'timeline-results':[2],'other-results':[10,13,15,17,18,19,155],'layout-results':[14,114]}
for name,steps in groups.items():
    records={}
    prior=OUT/(name+'.json')
    if prior.exists():records=json.loads(prior.read_text())
    originals=[]
    for n in steps:
        p=OUT/f'step{n:02}.json'
        if p.exists():records[f'step{n:02}']=json.loads(p.read_text());originals.append(p);index[p.name]=name+'.json#'+f'step{n:02}'
    if not originals:continue
    data=json.dumps(records,ensure_ascii=True,separators=(',',':'))+'\n'
    if len(data)>200000:raise RuntimeError('group exceeds JSON limit '+name+': '+str(len(data)))
    prior.write_text(data,encoding='utf-8',newline='\n')
    for p in originals:remove(p)
mapping=OUT/'evidence-map.json';old=json.loads(mapping.read_text()) if mapping.exists() else {};old.update(index);mapping.write_text(json.dumps(old,indent=2)+'\n',encoding='utf-8',newline='\n')
print('Evidence files',len(list(OUT.iterdir())))
