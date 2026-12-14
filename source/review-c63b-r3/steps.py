import asyncio,base64,ctypes,hashlib,io,json,math,time,zipfile
from types import SimpleNamespace
import numpy as np
from PIL import Image,ImageDraw,ImageChops
from scipy.spatial import cKDTree

async def run(env):
 s=SimpleNamespace(**env);c=s.c;ids=s.ids;n=s.n
 def rec(k,v):s.out[k]=v;return v
 def el(i):return 'document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+')'
 def menu():
  b=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(b).value=72
  ok=s.D.u32.GetGUIThreadInfo(0,ctypes.byref(b))
  return {'ok':bool(ok),'active':bool(ctypes.c_uint.from_buffer(b,4).value&4)}
 def key(v,*mods):
  s.old.key(v,*mods)
  if v==0x12 or 0x12 in mods:rec('menuAfterKey'+str(len(s.out)),menu())
 def expand():
  for _ in range(12):
   a=s.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("timeline.")&&e.getAttribute("aria-expanded")==="false").map(e=>e.dataset.ttId)')
   if not a:return
   s.click(a[0])
 async def selection(label):
  expand()
  rec(label,{'state':await c('app.state.get',{}),'staging':await c('edit.selection.get',{'context':'staging'}),'history':await c('edit.history.get',{'limit':1}),'rows':s.js('[...document.querySelectorAll(".timeline-row[data-tt-id]")].map(e=>({id:e.dataset.ttId,selected:String(e.classList.contains("selected")),current:e.classList.contains("current"),className:e.className}))'),'properties':s.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("properties.")).map(e=>({id:e.dataset.ttId,text:e.children.length?null:e.textContent,value:e.value}))')})
  await s.shot(label)
 async def pose(angle):
  await c('anim.bone.pose.set',{'frame':12,'bones':[{'boneId':ids['Hand'],'rotation':angle}]});await asyncio.sleep(.7)
 async def bare(zoom=.5):
  await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False})
  await c('edit.selection.set',{'context':'staging','ids':[]})
  await c('tool.active.set',{'toolId':'grabber'})
  await c('view.zoom.set',{'viewId':'cameraView','zoom':zoom});await asyncio.sleep(.8)
 async def dense():
  p=[]
  for a,b in [((-3,-.3),(3,-.3)),((3,-.3),(3,.3)),((3,.3),(-3,.3)),((-3,.3),(-3,-.3))]:
   count=round(math.dist(a,b)/.02)
   p.extend({'x':a[0]+(b[0]-a[0])*j/count,'y':a[1]+(b[1]-a[1])*j/count} for j in range(count))
  ans=await c('anim.skeleton.deform.get',{'skeletonId':ids['sk'],'frame':12,'points':p})
  return [{'x':p['x'],'y':p['y']} for p in ans['points']]
 def pixels(raw):
  a=np.array(Image.open(io.BytesIO(raw)).convert('RGBA')).astype(float)
  return np.rint(a[:,:,:3]*a[:,:,3:]/255+255*(1-a[:,:,3:]/255)).astype(np.int16)
 async def raster(label,colour=None,export=True):
  raw=await s.shot(label);im=pixels(raw);h,w=im.shape[:2]
  points=await dense();cf=s.canvas()['cameraFrame'];fw=round(cf[1][0]-cf[0][0]);fh=round(cf[1][1]-cf[0][1]);scale=fw/12
  (s.OUT/f'step{n}-{label}-boundary.json').write_text(json.dumps({'points':points,'cameraFrame':cf,'frameSize':[fw,fh]},separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
  def regions(shape,centre):
   hh,ww=shape[:2];poly=np.array([(centre[0]+p['x']*scale,centre[1]-p['y']*scale) for p in points])
   mask=Image.new('1',(ww,hh));ImageDraw.Draw(mask).polygon([tuple(p) for p in poly],fill=1)
   edge=[]
   for a,b in zip(poly,np.roll(poly,-1,axis=0)):
    count=max(1,math.ceil(np.linalg.norm(b-a)/.1));edge.extend(a+(b-a)*j/count for j in range(count))
   inside=np.array(mask,dtype=bool);yy,xx=np.indices((hh,ww));distance=cKDTree(edge).query(np.c_[xx.ravel()+.5,yy.ravel()+.5])[0].reshape(hh,ww)
   return inside&(distance>3),(~inside)&(distance>3),distance
  centre=[(cf[0][0]+cf[1][0])/2,(cf[0][1]+cf[1][1])/2];core,outside,dist=regions(im.shape,centre)
  if colour is None:colour=np.median(im[core],axis=0).astype(int)
  def judge(a,core,outside,dist):
   diff=np.max(abs(a-colour),axis=2);grey=diff<=2;paper=np.min(a,axis=2)>=250
   yy,xx=np.where(core&paper)
   return {'insidePixels':int(core.sum()),'outsideGrey':int((outside&grey).sum()),'insidePaper':int((core&paper).sum()),'insideNotFill':int((core&(diff>2)).sum()),'worstInteriorDifference':int(diff[core].max()),'colour':colour.tolist(),'paperSamples':[{'at':[int(x),int(y)],'distance':float(dist[y,x]),'rgb':a[y,x].tolist()} for y,x in list(zip(yy,xx))[:20]]}
  result={'view':judge(im,core,outside,dist),'boundaryPoints':len(points),'size':[w,h],'frameSize':[fw,fh],'cameraFrame':cf}
  if export:
   ans=await c('render.frame.run',{'frame':12,'width':fw,'height':fh,'output':'inline'});raw2=base64.b64decode(ans['data']);(s.OUT/f'step{n}-{label}-export.png').write_bytes(raw2);s.out.setdefault('captures',[]).append(f'step{n}-{label}-export.png');a=pixels(raw2);core,outside,dist=regions(a.shape,[fw/2,fh/2]);result['export']=judge(a,core,outside,dist)
  rec(label+'Measure',result);return colour
 async def held(a,b,label,escape=False,arc=None):
  await s.shot(label+'-before')
  async def mid():
   await asyncio.sleep(1.05);await s.shot(label+'-held');rec(label+'Held',s.canvas())
   if escape:key(0x1b);await asyncio.sleep(.5);await s.shot(label+'-escaped')
  await s.drag(a,b,during=mid,arcRoot=arc)
  await s.shot(label+'-released');rec(label+'Released',s.canvas())
  a1=Image.open(s.OUT/f'step{n}-{label}-held.png');a2=Image.open(s.OUT/f'step{n}-{label}-released.png')
  diff=np.max(abs(np.array(a1).astype(int)-np.array(a2).astype(int)),axis=2)
  rec(label+'Difference',{'changedPixels':int((diff>0).sum()),'max':int(diff.max())})
 async def translucent():
  p=s.t.work/'Opaque.animpkg';q=s.t.work/'Alpha.animpkg';await c('project.saveAs',{'path':str(p),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'discard'})
  with zipfile.ZipFile(p) as z:infos=z.infolist();data={i:z.read(i) for i in z.namelist()}
  k=next(i for i in data if i.startswith('palettes/') and i.endswith('.json'));pal=json.loads(data[k]);sw=next(v for v in pal['swatches'] if v['name']=='Colour 14')
  for v in sw['values'].values():v['rgba']=v['rgba'][:7]+'80'
  data[k]=(json.dumps(pal,ensure_ascii=True)+'\n').encode();man=json.loads(data['manifest.json'])
  for e in man['entries']:
   if e['path']==k:e.update(size=len(data[k]),sha256=hashlib.sha256(data[k]).hexdigest())
  data['manifest.json']=(json.dumps(man,ensure_ascii=True)+'\n').encode()
  with zipfile.ZipFile(q,'w') as z:
   for info in infos:z.writestr(info,data[info.filename])
  await c('project.open',{'path':str(q),'onUnsaved':'discard'});fresh=s.D.Cdp(s.D.CDP_PORT);s.t.cdp.call=fresh.call
  rec('alphaSeed',{'swatch':'Colour 14','rgba':[v['rgba'] for v in sw['values'].values()]})
 if n==1:
  await pose(60);await bare(.25)
  raw=await s.shot('filled',True);w,h=Image.open(io.BytesIO(raw)).size
  ans=await c('render.frame.run',{'frame':12,'width':w,'height':h,'output':'inline'});raw2=base64.b64decode(ans['data']);(s.OUT/'step1-export.png').write_bytes(raw2);rec('imageSize',[w,h])
  await c('edit.selection.set',{'context':'staging','ids':[ids['Bob']]});await c('drawAid.selectionDisplay.set',{'boxHighlighting':True,'outlineOnSelection':True});await asyncio.sleep(1.5)
  on=pixels(await s.shot('outline-on',True));rec('outlineCanvas',s.canvas())
  await c('drawAid.selectionDisplay.set',{'outlineOnSelection':False});await asyncio.sleep(.6);off=pixels(await s.shot('outline-off',True))
  yy,xx=np.where(np.max(abs(on-off),axis=2)>16);tree=cKDTree(np.c_[xx,yy]);ex=pixels(raw2)
  samples=[]
  for x in (220,224,228,231,235,239,243,246,250,254):
   ys=np.where(np.min(ex[:,:,],axis=2)[:,x]<240)[0];y=int(ys.min());samples.append({'at':[x,y],'previousAt':[x,next(v['at'][1] for v in json.loads((s.ROOT/'reviews/evidence/M6-C6.3b-r2-live/step20.json').read_text())['bentEdgeSamples'] if v['at'][0]==x)],'distance':float(tree.query([x,y])[0])})
  rec('samples',samples);rec('maxOutlineDistance',max(v['distance'] for v in samples))
 elif n==2:
  await pose(60);await bare(.5);await raster('bend')
 elif n==3:
  await bare(1);await pose(0);col=await raster('rest');await pose(60);await raster('bend',col)
  await translucent();await bare(1);await pose(0);col=await raster('alpha-rest');await pose(30);await raster('alpha-bend',col)
 elif n==4:
  await c('drawAid.selectionDisplay.set',{'boxHighlighting':True,'outlineOnSelection':True})
  await s.tool('boneManipulate');await s.select('Hand');await c('edit.selection.set',{'context':'staging','ids':[ids['Hand'],ids['Bob']]});await asyncio.sleep(.6)
  a=s.body('Hand');r=s.bone('Hand')['root'];b=[r[0]+math.dist(a,r)*math.cos(math.pi/6),r[1]-math.dist(a,r)*math.sin(math.pi/6)]
  await held(a,b,'outline',arc=r);await s.state('after held outline')
 elif n==5:
  await s.tool('boneSetup');h=(await c('edit.history.get',{'limit':1}))['position']
  for name in ('Arm','Hand'):await s.select(name);await selection(name)
  await c('element.drawing.create',{'elementId':ids['Background'],'name':'1','exposeFrom':1,'exposeTo':48})
  await c('draw.rectangle.add',{'elementId':ids['Background'],'frame':1,'from':{'x':-80,'y':-150},'to':{'x':80,'y':-110},'layer':'new','thickness':10,'colourId':'palette:"Default"/swatch:"Colour 2"'})
  rec('drawingClickHistoryStart',(await c('edit.history.get',{'limit':1}))['position'])
  await s.tool('select');await asyncio.sleep(.4);q=s.canvas();r=s.rect('cameraView.canvas');p=[r['width']/2,r['height']/2+88];await s.drag(p,p);await selection('Background')
  # Add Bob using the extend modifier, then toggle Bob out again.
  p=[r['width']/2-160,r['height']/2]
  await s.drag(p,p,0x10);await selection('Both drawings')
  await s.drag(p,p,0x10);await selection('Background only')
  rec('finalHistory',(await c('edit.history.get',{'limit':1}))['position']);rec('clickHistoryStart',h)
 elif n==6:
  await s.tool('boneManipulate');await s.select('Arm');p=s.body('Hand');await s.drag(p,p,0x10);await selection('extend')
  await s.drag([20,20],[20,20]);await selection('empty')
 elif n==7:
  key(0x12);rec('baseline',menu());key(0x1b);rec('closed',menu())
  await s.tool('boneCreate');a=s.body('Leg');a=[a[0]+45,a[1]+30]
  # The native menu is inspected immediately after releasing Alt, before a page read.
  aa=s.local(a);bb=s.local([a[0]+50,a[1]-30]);s.move(*aa);s.hold(0x12,True);s.button(True)
  for k in range(1,13):s.move(aa[0]+(bb[0]-aa[0])*k/12,aa[1]+(bb[1]-aa[1])*k/12)
  await asyncio.sleep(1.05);s.button(False);s.hold(0x12,False);rec('afterAltDrag',menu());await asyncio.sleep(.5)
  rec('createdBones',s.canvas()['bones']);key(0x12);rec('nextAlt',menu());key(0x1b);rec('nextClosed',menu());key(0x52,0x10);rec('afterShiftR',await c('anim.tool.get',{}));await s.shot('result')
 elif n==8:
  await s.tool('boneSetup');await s.select('Hand');await s.tool('scale');a=s.handle('boneTip');b=[a[0]+80,a[1]];rec('pointer',b);await held(a,b,'scale')
 elif n==9:
  await s.tool('boneManipulate');await s.select('Hand');a=s.body('Hand');b=[a[0],a[1]-60];aa=s.local(a);bb=s.local(b);s.move(*aa)
  origin=s.D.wintypes.POINT();s.D.u32.ClientToScreen(s.D.front(),ctypes.byref(origin));start=time.perf_counter();s.button(True)
  for k in range(1,13):s.D.front();s.D.u32.SetCursorPos(round(origin.x+(aa[0]+(bb[0]-aa[0])*k/12)*s.ratio),round(origin.y+(aa[1]+(bb[1]-aa[1])*k/12)*s.ratio))
  rec('firstMoveMs',1000*(time.perf_counter()-start));await asyncio.sleep(1.05);await s.shot('fast-held');rec('held',s.canvas());s.button(False);await asyncio.sleep(.6);await s.shot('fast-released');rec('released',s.canvas())
 elif n==10:
  await s.tool('boneManipulate');await s.select('Arm');await s.state('before click');a=s.handle('boneRoot');await held(a,[a[0]+2,a[1]],'slop');await s.state('after click')
  a=s.handle('boneRoot');aa=s.local(a);s.move(*aa);s.button(True)
  for k in range(1,13):s.move(aa[0]+30*k/12,aa[1])
  for k in range(1,13):s.move(aa[0]+30-28*k/12,aa[1])
  await asyncio.sleep(1.05);await s.shot('return-held');rec('returnHeld',s.canvas());s.button(False);await asyncio.sleep(.6);await s.shot('return-released');await s.state('after return')
 elif n==11:
  await pose(60);await bare(.5);await s.shot('before')
  # A single debugging-port attempt at the page's host invocation boundary.
  rec('debugPortAvailable',True)
  installed=s.js('(()=>{let t=window.__TAURI_INTERNALS__;if(!t||typeof t.invoke!=="function")return false;window.reviewFailedPayloads=[];let original=t.invoke;t.invoke=function(command,args,...rest){if(command==="canvas_skin"&&window.reviewFailedPayloads.length===0){window.reviewFailedPayloads.push({command,json:args.json});return Promise.reject({code:"review.transport",message:"review one-stamp rejection"})}return original.call(this,command,args,...rest)};return true})()');rec('injectionInstalled',installed)
  if installed:
   await c('anim.bone.rest.set',{'boneId':ids['Hand'],'length':2.2});await asyncio.sleep(2);rec('failedPayloads',s.js('window.reviewFailedPayloads'));rec('notice',s.js(el('cameraView.skinNotice')+'?.textContent'));rec('fallbackCanvas',s.canvas());await s.shot('failed')
   rec('outcome','DONE' if s.out['failedPayloads'] else 'NOT DONE: the one page invocation injection did not intercept canvas_skin. Builder coverage: desktop/src/canvas/skinModel.test.ts.')
  else:rec('outcome','NOT DONE: page debugging works but no writable host invocation boundary was exposed for the one-stamp rejection attempt. Builder coverage: desktop/src/canvas/skinModel.test.ts.')
 elif n==12:
  from regression import run_regression
  await run_regression(s,rec,held,raster,pose,bare,expand,key)
 else:raise ValueError(n)
