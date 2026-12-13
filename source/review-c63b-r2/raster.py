import asyncio,base64,hashlib,io,json,math,zipfile
from PIL import Image,ImageChops,ImageDraw

async def run_raster(s,rec):
 c=s.c;ids=s.ids;n=s.n
 # Seed only a review-owned palette value; all rig and geometry use commands.
 if n==19:
  p=s.t.work/'PaletteSeed.animpkg';q=s.t.work/'Translucent.animpkg';await c('project.saveAs',{'path':str(p),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'discard'})
  with zipfile.ZipFile(p) as z:infos=z.infolist();data={i:z.read(i) for i in z.namelist()}
  key=next(i for i in data if i.startswith('palettes/') and i.endswith('.json'));pal=json.loads(data[key]);sw=next(v for v in pal['swatches'] if v['name']=='Colour 4')
  for v in sw['values'].values():v['rgba']='#2050A080'
  data[key]=(json.dumps(pal,ensure_ascii=True)+'\n').encode();man=json.loads(data['manifest.json'])
  for e in man['entries']:
   if e['path']==key:e.update(size=len(data[key]),sha256=hashlib.sha256(data[key]).hexdigest())
  data['manifest.json']=(json.dumps(man,ensure_ascii=True)+'\n').encode()
  with zipfile.ZipFile(q,'w') as z:
   for info in infos:z.writestr(info,data[info.filename])
  rec('seedOpenResult',await c('project.open',{'path':str(q),'onUnsaved':'discard'}));fresh=s.D.Cdp(s.D.CDP_PORT);s.t.cdp.call=fresh.call;rec('paletteSeed',{'swatch':sw['colourId'],'rgba':'#2050A080','source':'review-owned saved package palette only'})
 drawing=await c('draw.drawing.get',{'elementId':ids['Bob'],'frame':1});rec('oldDrawingKeys',list(drawing))
 await c('draw.object.delete',{'elementId':ids['Bob'],'frame':1,'ids':[x['id'] for x in drawing['nodes']]})
 await c('app.context.set',{'elementId':ids['Bob'],'frame':12})
 await c('draw.rectangle.add',{'elementId':ids['Bob'],'frame':1,'from':{'x':-300,'y':-30},'to':{'x':300,'y':30},'layer':'new','thickness':0 if n==19 else 2,'colourId':'palette:"Default"/swatch:"Colour 2"'})
 await c('colour.paint.apply',{'elementId':ids['Bob'],'frame':1,'points':[{'x':0,'y':0}],'colourId':'palette:"Default"/swatch:"Colour 4"' if n==19 else 'palette:"Default"/swatch:"Colour 14"'})
 await c('anim.bone.pose.set',{'frame':12,'bones':[{'boneId':ids['Hand'],'rotation':130 if n==19 else 60}]})
 await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False});await c('edit.selection.set',{'context':'staging','ids':[]});await c('tool.active.set',{'toolId':'grabber'});await c('view.zoom.set',{'viewId':'cameraView','zoom':.25});await asyncio.sleep(1)
 async def cap(label):return await s.shot(label,True)
 vp=await cap('filled');im=Image.open(io.BytesIO(vp)).convert('RGBA');w,h=im.size
 ans=await c('render.frame.run',{'frame':12,'width':w,'height':h,'output':'inline'});kp=base64.b64decode(ans['data']);(s.OUT/f'step{n}-export.png').write_bytes(kp);ki=Image.open(io.BytesIO(kp)).convert('RGBA')
 rec('imageSize',[w,h]);rec('renderResultKeys',list(ans))
 if n==19:
  # Independently triangulate a regular rest grid and locate overlapping mapped
  # triangles. No builder raster code, edge masks or comparison helpers are used.
  rest=[{'x':-3+6*i/120,'y':y} for y in (-.3,0,.3) for i in range(121)]
  posed=(await c('anim.skeleton.deform.get',{'skeletonId':ids['sk'],'frame':12,'points':rest}))['points']
  # Camera's default width is 12 fields; the frame crop is the export registration.
  pts=[(w/2+p['x']*w/12,h/2-p['y']*w/12) for p in posed];counts={}
  def inside(p,a,b,c):
   def cross(u,v,z):return (v[0]-u[0])*(z[1]-u[1])-(v[1]-u[1])*(z[0]-u[0])
   v=[cross(a,b,p),cross(b,c,p),cross(c,a,p)];return min(v)>1e-5 or max(v)<-1e-5
  for row in range(2):
   for i in range(120):
    a=row*121+i;b=a+1;d=a+121;e=d+1
    for tri in ((a,b,e),(a,e,d)):
     pp=[pts[k] for k in tri]
     for y in range(max(0,math.floor(min(p[1] for p in pp))),min(h,math.ceil(max(p[1] for p in pp)))):
      for x in range(max(0,math.floor(min(p[0] for p in pp))),min(w,math.ceil(max(p[0] for p in pp)))):
       if inside((x+.5,y+.5),*pp):counts[(x,y)]=counts.get((x,y),0)+1
  def solid(p):
   x,y=p
   return 2<x<w-2 and 2<y<h-2 and all(ki.getpixel((x+dx,y+dy))[3]>120 and min(ki.getpixel((x+dx,y+dy))[:3])<230 for dx,dy in ((0,0),(2,0),(-2,0),(0,2),(0,-2)))
  overlap=[p for p,v in counts.items() if v>=2 and solid(p)];single=[p for p,v in counts.items() if v==1 and solid(p)]
  rec('overlapCandidates',len(overlap));rec('singleCandidates',len(single))
  if len(overlap)<10:raise RuntimeError('fewer than ten interior overlap pixels established from mapped geometry')
  chosen=[overlap[round(i*(len(overlap)-1)/9)] for i in range(10)];reference=single[len(single)//2]
  def white(px):return tuple(round(px[k]*px[3]/255+255*(1-px[3]/255)) for k in range(3))
  samples=[{'at':p,'view':white(im.getpixel(p)),'export':white(ki.getpixel(p))} for p in chosen];ref=white(im.getpixel(reference));rec('overlapSamples',samples);rec('singleReference',{'at':reference,'view':ref});rec('maxViewExportDiff',max(abs(v['view'][k]-v['export'][k]) for v in samples for k in range(3)));rec('maxOverlapDarkening',max(ref[k]-v['view'][k] for v in samples for k in range(3)))
 else:
  await c('edit.selection.set',{'context':'staging','ids':[ids['Bob']]});await c('drawAid.selectionDisplay.set',{'boxHighlighting':True,'outlineOnSelection':True})
  for _ in range(60):
   if any('#outline:' in d['id'] for d in s.canvas().get('drawings',[])):break
   await asyncio.sleep(.1)
  await asyncio.sleep(.5);rec('outlineOnCanvas',s.canvas());on=await cap('outline-on')
  await c('drawAid.selectionDisplay.set',{'outlineOnSelection':False});await asyncio.sleep(.5);off=await cap('outline-off')
  a=Image.open(io.BytesIO(on)).convert('RGB');b=Image.open(io.BytesIO(off)).convert('RGB');outline=[]
  for y in range(h):
   for x in range(w):
    if max(abs(a.getpixel((x,y))[k]-b.getpixel((x,y))[k]) for k in range(3))>32:outline.append((x,y))
  # Export boundary is independently the transition from nonzero skin alpha to
  # empty pixels. Choose ten spaced points on the upper bent boundary, away from joint.
  edge=[]
  for x in range(w//2-20,w-5):
   ys=[y for y in range(3,h-3) if ki.getpixel((x,y))[3]>200 and min(ki.getpixel((x,y))[:3])<240]
   if ys and min(ys)>8:edge.append((x,min(ys)))
  chosen=[edge[round(i*(len(edge)-1)/9)] for i in range(10)] if len(edge)>=10 else []
  distances=[{'at':p,'distance':min((math.dist(p,q) for q in outline),default=9999)} for p in chosen];rec('outlinePixelCount',len(outline));rec('bentEdgeSamples',distances);rec('maxOutlineDistance',max((v['distance'] for v in distances),default=9999))
  await c('drawAid.selectionDisplay.set',{'outlineOnSelection':True});await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':True});await s.tool('boneManipulate');await s.select('Hand')
  # The outline belongs to selected Bob; select it alongside Hand before dragging.
  await c('edit.selection.set',{'context':'staging','ids':[ids['Hand'],ids['Bob']]});await asyncio.sleep(.5);p=s.body('Hand');await s.shot('outline-before-held')
  async def mid():await asyncio.sleep(1.05);await s.shot('outline-held');rec('outlineHeldCanvas',s.canvas())
  await s.drag(p,[p[0]+10,p[1]-20],during=mid);await s.shot('outline-released')
