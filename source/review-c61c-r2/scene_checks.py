import asyncio,base64,ctypes,hashlib,io,json,time
from PIL import Image,ImageChops
async def check(t,n,D,old,c,out,move,hold):
 v='topView'
 def rect():return t.cdp.js("document.querySelector('[data-tt-id=\"topView.canvas\"]').getBoundingClientRect().toJSON()")
 def scene():return t.cdp.js("window.__TAURI_INTERNALS__.invoke('canvas_scene',{json:JSON.stringify({viewId:'topView'})}).then(x=>JSON.parse(typeof x==='string'?x:new TextDecoder().decode(x)))")['scene']
 def at(p):
  s=scene();r=rect()
  if 'ortho' not in s:return [r['x']+p[0],r['y']+p[1]]
  a,b,cc,d,e,f=s['ortho']['planeToView'];return [r['x']+a*p[0]+cc*p[1]+e,r['y']+b*p[0]+d*p[1]+f]
 def button(down):D.front();D.e6._send_button(down)
 async def drag(a,b,abort=False,pan=False):
  move(*a)
  if pan:hold(0x20,True)
  button(True)
  for i in range(1,9):
   move(a[0]+(b[0]-a[0])*i/8,a[1]+(b[1]-a[1])*i/8);await asyncio.sleep(.03)
   if i==4 and n==4:
    await asyncio.sleep(.8)
    raw=t.cdp.call('Page.captureScreenshot',{})['result']['data'];out.setdefault('heldCaptureHashes',[]).append(hashlib.sha256(base64.b64decode(raw)).hexdigest())
    out.setdefault('heldStates',[]).append({'preview':t.cdp.js("JSON.parse(document.querySelector('[data-tt-id=\"topView.canvas\"]').getAttribute('data-tt-value')).preview"),'documentRev':scene().get('documentRev')})

  if abort:old.key(0x1b)
  button(False)
  if pan:hold(0x20,False)
  await asyncio.sleep(1)
 async def snap(label):
  await asyncio.sleep(1)
  s=scene();out.setdefault('sceneShape',{'keys':list(s),'stagingKeys':list(s.get('staging',{}))});shot=await c('inspect.screenshot',{'target':v})
  im=Image.open(io.BytesIO(base64.b64decode(shot.get('png') or shot.get('data')))).convert('RGB')
  r=rect();ratio=t.cdp.js('devicePixelRatio')
  raw=t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data']
  real=Image.open(io.BytesIO(base64.b64decode(raw))).convert('RGB')
  item={'label':label,'ortho':s.get('ortho'),'kernelSceneForm':s.get('sceneForm'),'segments':len(s.get('segments',[])),'paths':len(s.get('staging',{}).get('paths',[])),'agentCapture':list(im.size),'windowCapture':list(real.size),'agentHash':hashlib.sha256(im.tobytes()).hexdigest(),'windowHash':hashlib.sha256(real.tobytes()).hexdigest()}
  if im.size==real.size:item['pixelDifferenceBox']=ImageChops.difference(im,real).getbbox()
  g=t.cdp.js("JSON.parse(document.querySelector('[data-tt-id=\"topView.canvas\"]').getAttribute('data-tt-value')).lastGesture");item['lastGesture']={k:g.get(k) for k in ('tool','status','code','commands')} if g else None
  out['checks'].append(item)
  return s
 async def wheel(delta):
  r=rect();move(r['x']+r['width']*.5,r['y']+r['height']*.5);D.front()
  i=D.e6  # Physical wheel through the native input path.
  D.u32.mouse_event(0x0800,0,0,delta,0);await asyncio.sleep(.5)
 async def pan():
  r=rect();a=[r['x']+r['width']*.6,r['y']+r['height']*.6];await drag(a,[a[0]+48,a[1]+24],pan=True)
 found=await c('element.list',{});els=found.get('elements',[])
 eid=next(e['id'] for e in els if e.get('name')==('G5' if n==10 else 'G501'));peg=next(e['id'] for e in els if e.get('name')==('P0' if n==10 else ('P110' if n in (4,5) else 'P100')))
 async def state(label):out.setdefault('states',[]).append({'label':label,'documentRev':scene().get('documentRev'),'node':await c('anim.node.get',{'nodeId':eid}),'peg':await c('anim.node.get',{'nodeId':peg}),'pegKeys':await c('anim.key.list',{'nodeId':peg}),'history':await c('edit.history.get',{'limit':3}),'selection':await c('edit.selection.get',{}),'app':await c('app.state.get',{})})
 if n==2:
  for typ in ('top','side'):
   await c('view.type.set',{'viewId':v,'type':typ})
   for z in (.9,.95,1.05,1.1,1.05,.95,.9,1.9,1.95,2.05,2.1,2.05,1.95,1.9):
    await c('keymap.set',{'commandId':'view.zoom.set','params':{'viewId':v,'zoom':z},'keys':'F6','context':'global','onConflict':'override'});old.key(0x75);await asyncio.sleep(.6);out.setdefault('zoomStops',[]).append(await c('view.transform.get',{'viewId':v}));await snap(typ+' physical F6 '+str(z))
 if n==3:
  await c('view.zoom.set',{'viewId':v,'zoom':.9});await pan();await wheel(120)
  # No document action between navigation and the physical pick.
  s=scene();seg=next(x for x in s['segments'] if x['elementId']==eid);pp=seg['outline'];p=[sum(q[0] for q in pp)/len(pp),sum(q[1] for q in pp)/len(pp)];a=at(p);move(*a);button(True);button(False);await asyncio.sleep(.5);await state('picked')
  await state('before drag');await drag(a,[a[0]+36,a[1]+18]);await state('after drag');await snap('after drag')
 if n in (4,5):
  await c('element.parent.set',{'elementIds':[eid],'parentId':peg});await c('app.context.set',{'elementId':peg,'frame':5});await c('edit.selection.set',{'context':'staging','ids':[peg]});await c('anim.tool.set',{'tool':'transform'});await c('view.zoom.set',{'viewId':v,'zoom':.5});await c('view.pan.set',{'viewId':v,'by':{'x':0,'y':.5}});await asyncio.sleep(1)
  def centre():
   s=scene();box=s['staging']['furniture']['box'];return at([(box[0]+box[2])/2,(box[1]+box[3])/2])
  await state('before escape');a=centre();await drag(a,[a[0]+36,a[1]+18],abort=True);await state('after escape');await snap('escape')
  a=centre();await drag(a,[a[0]+36,a[1]+18]);await state('committed');await snap('release')
  if n==5:
   for action in ('undo','redo','agent undo'):
    if action=='agent undo':await c('edit.undo',{})
    else:old.key(0x5a,0x11) if action=='undo' else old.key(0x59,0x11)
    await state(action)
    for typ in ('top','side','camera'):
     await c('view.type.set',{'viewId':v,'type':typ});await snap(action+' '+typ)
 if n==7:
  for typ in ('top','side','camera','top'):
   await c('view.type.set',{'viewId':v,'type':typ});await snap('plan '+typ)
  await c('project.create',{'name':'SwitchReview','onUnsaved':'discard'});await snap('new document')
  await c('project.open',{'path':str(t.work/'plan.animpkg'),'onUnsaved':'discard'});await snap('back to plan')
 if n==6:
  r=rect();a=[r['x']+r['width']*.6,r['y']+r['height']*.6];move(*a);hold(0x20,True);button(True)
  tasks=[asyncio.create_task(c('anim.transform.set',{'nodeIds':[eid],'target':'static','position':{'x':2,'z':2}})),asyncio.create_task(c('anim.key.add',{'nodeIds':[peg],'frame':7,'channels':['position']}))]
  for k in range(1,17):move(a[0]+k*3,a[1]+k);await asyncio.sleep(.03)
  button(False);hold(0x20,False);out['externalDuringPan']=await asyncio.gather(*tasks);await snap('external changes during pan')
  await c('view.zoom.set',{'viewId':v,'zoom':.9});r=rect();move(r['x']+r['width']/2,r['y']+r['height']/2);D.front();D.u32.mouse_event(0x0800,0,0,120,0)
  out['externalAfterZoom']=await c('anim.transform.set',{'nodeIds':[eid],'target':'static','position':{'x':3,'z':1}});await c('anim.key.add',{'nodeIds':[peg],'frame':11,'channels':['position']});await snap('external immediately after bucket zoom')

 if n==10:
  await c('view.type.set',{'viewId':v,'type':'camera'});await c('view.zoom.set',{'viewId':v,'zoom':.5});await c('edit.selection.set',{'context':'staging','ids':[eid]});await asyncio.sleep(1)
  def middle():
   f=scene()['staging']['furniture'];b=f.get('box');return at([(b[0]+b[2])/2,(b[1]+b[3])/2] if b else [sum(p[0] for p in f['corners'])/4,sum(p[1] for p in f['corners'])/4])
  a=middle();await c('edit.selection.set',{'context':'staging','ids':[]});move(*a);button(True);button(False);await asyncio.sleep(.5);await state('camera pick')
  for tool in ('select','rotate','scale','nudge','coarse nudge','side move'):
   if tool=='side move':await c('view.type.set',{'viewId':v,'type':'side'})
   await c('anim.tool.set',{'tool':tool if tool in ('rotate','scale') else 'select'});await asyncio.sleep(.6);await state(tool+' before')
   f=scene()['staging']['furniture']
   if tool=='rotate':
    cc=f['circle'];a=at([cc['centre'][0]+cc['radius'],cc['centre'][1]]);b=at([cc['centre'][0],cc['centre'][1]-cc['radius']]);await drag(a,b)
   elif tool=='scale':
    a=at(next(h['at'] for h in f['handles'] if h['kind']=='corner'));await drag(a,[a[0]+20,a[1]+20])
   elif 'nudge' in tool:
    if tool=='coarse nudge':old.key(0x27,0x10)
    else:old.key(0x27)
   else:a=middle();await drag(a,[a[0]+32,a[1]+16])
   await state(tool+' after');await snap(tool);old.key(0x5a,0x11);await asyncio.sleep(.6);await state(tool+' undone');await snap(tool+' undo')
  await c('view.type.set',{'viewId':v,'type':'top'});await c('view.zoom.set',{'viewId':v,'zoom':.5});await c('view.pan.set',{'viewId':v,'centre':{'x':0,'y':0}});await c('anim.tool.set',{'tool':'select'});await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.8)
  wanted=[e['id'] for e in els if e.get('name') in ('G4','G5','G6')];sc=scene();pts=[at(p) for seg in sc['segments'] if seg['elementId'] in wanted for p in seg['outline']];lo=[min(p[0] for p in pts)-2,min(p[1] for p in pts)-8];hi=[max(p[0] for p in pts)+2,max(p[1] for p in pts)+8];await drag(lo,hi);out['marquee']={'wanted':wanted,'selection':await c('edit.selection.get',{}),'from':lo,'to':hi};await snap('marquee three')
