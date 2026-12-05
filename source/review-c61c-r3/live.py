import asyncio,base64,ctypes,hashlib,io,json,sys,time,traceback
from pathlib import Path
import bootstrap as B
from PIL import Image,ImageChops
ROOT=B.ROOT; D=B.D; old=B.old; M=B.M
async def test(t,n):
 c=t.cmd; out={'step':n,'checks':[]}
 try:
  q=t.work/'plan.animpkg'
  import shutil
  shutil.copy2(ROOT/'source/review-c61c/plan.animpkg',q)
  await c('project.open',{'path':str(q),'onUnsaved':'discard'})
  await c('anim.display.allPegs.set',{'enabled':True})
  await c('view.active.set',{'viewId':'topView'})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
  await asyncio.sleep(2);t.cdp=D.Cdp(D.CDP_PORT);D.front();out['dpr']=t.cdp.js('devicePixelRatio')
  v='topView'
  def rect():return t.cdp.js("document.querySelector('[data-tt-id=\""+v+".canvas\"]').getBoundingClientRect().toJSON()")
  def move(x,y):
   h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p));x=round(o.x+x*out['dpr']);y=round(o.y+y*out['dpr'])
   for i in range(1,7):D.front();D.u32.SetCursorPos(round(p.x+(x-p.x)*i/6),round(p.y+(y-p.y)*i/6));time.sleep(.015)
  def button(d):D.front();D.e6._send_button(d)
  def hold(vk,d):
   D.front();i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(vk,0),8 if d else 10,0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  def scene():return t.cdp.js("window.__TAURI_INTERNALS__.invoke('canvas_scene',{json:JSON.stringify({viewId:'"+v+"'})}).then(x=>JSON.parse(typeof x==='string'?x:new TextDecoder().decode(x)))")['scene']
  class GUI(ctypes.Structure):
   _fields_=[('cbSize',ctypes.c_uint),('flags',ctypes.c_uint)]+[(k,ctypes.c_void_p) for k in ('active','focus','capture','menu','move','caret')]+[('rect',D.wintypes.RECT)]
  def menu_state():
   q=GUI();q.cbSize=ctypes.sizeof(q)
   if not D.u32.GetGUIThreadInfo(0,ctypes.byref(q)):raise RuntimeError('native menu state unavailable')
   return {'flags':q.flags,'menuActive':bool(q.flags & 0x1c)}
  async def state():return {'view':await c('view.transform.get',{'viewId':v}),'history':await c('edit.history.get',{'limit':5}),'selection':await c('edit.selection.get',{}),'rev':scene().get('documentRev')}
  async def image():
   a=await c('inspect.screenshot',{'target':v});return Image.open(io.BytesIO(base64.b64decode(a.get('png') or a.get('data')))).convert('RGB')
  async def compare():
   a=await image();r=rect();raw=t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data'];b=Image.open(io.BytesIO(base64.b64decode(raw))).convert('RGB');return {'agentSize':a.size,'windowSize':b.size,'agentHash':hashlib.sha256(a.tobytes()).hexdigest(),'windowHash':hashlib.sha256(b.tobytes()).hexdigest(),'difference':ImageChops.difference(a,b).getbbox() if a.size==b.size else 'size mismatch'}
  async def drag(a,b,mid=None):
   move(*a);button(True)
   for i in range(1,9):
    move(a[0]+(b[0]-a[0])*i/8,a[1]+(b[1]-a[1])*i/8)
    if i==4 and mid:await mid()
   button(False);await asyncio.sleep(0 if n==8 else .8)
  def point():
   r=rect();return [r['x']+r['width']*.6,r['y']+r['height']*.6]

  if n in (1,2,3):
   for typ in (('top','side','camera') if n==1 else ('top','side','camera','drawing')):
    if typ=='drawing':
     v='drawingView'
     await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
     await c('view.active.set',{'viewId':v})
    await c('view.type.set',{'viewId':v,'type':typ})
    await c('tool.active.set',{'toolId':'zoom'})
    await asyncio.sleep(.6)
    cases=([(1,0,0),(1.5,1.2,0)]+([(1.5,1.2,37)] if typ=='top' else [])) if n==1 else [(1.5,1.2,0)]
    for z,pan,rot in cases:
     await c('view.zoom.set',{'viewId':v,'zoom':z})
     await c('view.pan.set',{'viewId':v,'centre':{'x':pan,'y':-.7 if pan else 0}})
     await c('view.rotation.set',{'viewId':v,'degrees':rot})
     await asyncio.sleep(.5)
     r=rect();a=[r['x']+r['width']*.48,r['y']+r['height']*.48];b=[a[0]+160,a[1]+100]
     actions=['rectangle'] if n==1 else (['click','alternate click'] if n==2 else ['double above','double below','slow singles'])
     for action in actions:
      if n==3:
       await c('view.zoom.set',{'viewId':v,'zoom':.5 if action=='double below' else 1.5})
       await asyncio.sleep(.3)
      before=await state();sc0=scene();move(*a)
      if action=='rectangle':await drag(a,b)
      else:
       if action=='alternate click':hold(0x12,True)
       button(True);button(False)
       if action.startswith('double') or action=='slow singles':
        await asyncio.sleep(1.3 if action=='slow singles' else .08);button(True);button(False)
       if action=='alternate click':
        hold(0x12,False)
        # A released Alt can activate the native menu. Dismiss before any page read.
        old.key(0x1b);old.key(0x1b)
        out.setdefault('alternateMenuChecks',[]).append(menu_state())
        if menu_state()['menuActive']:raise RuntimeError('menu remained active after alternate input')
      await asyncio.sleep(.7)
      out['checks'].append({'type':typ,'action':action,'start':{'zoom':z,'pan':pan,'rotation':rot},'canvas':r,'from':a,'to':b,'before':before,'after':await state(),'orthoBefore':sc0.get('ortho'),'orthoAfter':scene().get('ortho'),'capture':await compare()})

   if n==3:
    els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501')
    await c('app.context.set',{'elementId':eid,'frame':1})
    for tool in ('text','polyline'):
     await c('tool.active.set',{'toolId':tool});await asyncio.sleep(.4);before=await state();a=point()
     if tool=='polyline':
      move(a[0]-70,a[1]-30);button(True);button(False);await asyncio.sleep(.3)
     move(*a);button(True);button(False);time.sleep(.08);button(True);button(False);await asyncio.sleep(.7)
     out['checks'].append({'action':tool+' double click','before':before,'after':await state(),'ui':t.cdp.js("document.body.innerText.slice(-1600)"),'gesture':t.cdp.js("document.querySelector('[data-tt-id=\""+v+".canvas\"]').getAttribute('data-tt-value')")})
     old.key(0x1b)
  elif n==8:
   els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501');other=next(e['id'] for e in els if e['name']=='G502')
   await c('anim.tool.set',{'tool':'select'});await c('edit.selection.set',{'context':'staging','ids':[eid]})
   def loc():
    sc=scene();pp=next(x for x in sc['segments'] if x['elementId']==eid)['outline'];p=[sum(q[0] for q in pp)/len(pp),sum(q[1] for q in pp)/len(pp)];a,b,cc,d,e,f=sc['ortho']['planeToView'];r=rect();return [r['x']+a*p[0]+cc*p[1]+e,r['y']+b*p[0]+d*p[1]+f]
   for held in (False,True):
    a=loc();before=await state()
    async def edit():await c('anim.transform.set',{'nodeIds':[other],'target':'static','position':{'x':3 if held else 2,'z':1}})
    pending=[]
    async def during():
     pending.append(asyncio.create_task(edit()));await asyncio.sleep(.03)
    await drag(a,[a[0]+24,a[1]+12],during if held else None)
    if not held:await edit()
    else:await asyncio.gather(*pending)
    await asyncio.sleep(.8)
    for typ in ('top','side','camera'):
     await c('view.type.set',{'viewId':v,'type':typ});await asyncio.sleep(.7);out['checks'].append({'case':'edit held' if held else 'edit after release','type':typ,'before':before,'after':await state(),'capture':await compare()})
    await c('view.type.set',{'viewId':v,'type':'top'})
   for key in (0x5a,0x59):
    before=await state()
    for i in range(5):
     old.key(key,0x11)
     if i==2:await c('anim.transform.set',{'nodeIds':[other],'target':'static','position':{'x':4 if key==0x5a else 5,'z':1}})
    await asyncio.sleep(1)
    for typ in ('top','side','camera'):
     await c('view.type.set',{'viewId':v,'type':typ});await asyncio.sleep(.4);out['checks'].append({'case':'rapid undo' if key==0x5a else 'rapid redo','type':typ,'before':before,'after':await state(),'capture':await compare()})
    await c('view.type.set',{'viewId':v,'type':'top'})
   original=(await c('anim.node.get',{'nodeId':eid}))['static']['position'];a=loc();await drag(a,[a[0]+24,a[1]+12]);await c('anim.transform.set',{'nodeIds':[eid],'target':'static','position':original});await asyncio.sleep(1)
   for typ in ('top','side','camera'):
    await c('view.type.set',{'viewId':v,'type':typ});await asyncio.sleep(.4);out['checks'].append({'case':'cancelled move','type':typ,'after':await state(),'capture':await compare()})
   await c('view.type.set',{'viewId':v,'type':'top'})
   await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'topView','corners':'sides','docks':{'right':[{'tabs':['sideView'],'current':'sideView','size':320}],'bottom':[{'tabs':['cameraView'],'current':'cameraView','size':220}]},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}});await asyncio.sleep(1)
   a=loc();await drag(a,[a[0]+24,a[1]+12]);await asyncio.sleep(1)
   for vv in ('topView','sideView','cameraView'):
    shot=await c('inspect.screenshot',{'target':vv});im=Image.open(io.BytesIO(base64.b64decode(shot.get('png') or shot.get('data')))).convert('RGB');r=t.cdp.js("document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getBoundingClientRect().toJSON()"%json.dumps(vv+'.canvas'));raw=t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data'];win=Image.open(io.BytesIO(base64.b64decode(raw))).convert('RGB');out['checks'].append({'case':'simultaneous views','view':vv,'difference':ImageChops.difference(im,win).getbbox() if im.size==win.size else 'size mismatch','history':await c('edit.history.get',{'limit':10})})
   out['notExercised']='Held agent edit is queued behind gesture; landing just before release could not be forced through the normal agent interface.'  
  elif n==5:
   await c('tool.active.set',{'toolId':'grabber'});a=point();await drag(a,[a[0]+48,a[1]+24]);await c('tool.active.set',{'toolId':'zoom'});move(*point());button(True);button(False);await asyncio.sleep(.6);await c('anim.tool.set',{'tool':'select'})
   els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501')
   sc=scene();seg=next(x for x in sc['segments'] if x['elementId']==eid);pp=seg['outline'];p=[sum(q[0] for q in pp)/len(pp),sum(q[1] for q in pp)/len(pp)];a,b,cc,d,e,f=sc['ortho']['planeToView'];r=rect();pt=[r['x']+a*p[0]+cc*p[1]+e,r['y']+b*p[0]+d*p[1]+f]
   move(*pt);button(True);button(False);await asyncio.sleep(.6)
   for offset in (0,2):
    before=await c('anim.node.get',{'nodeId':eid});a=[pt[0],pt[1]-offset];await drag(a,[a[0]+32,a[1]+16]);after=await c('anim.node.get',{'nodeId':eid});out['checks'].append({'offset':offset,'before':before,'after':after,'state':await state(),'capture':await compare()});pt=[pt[0]+32,pt[1]+16]
   before=await state();node=await c('anim.node.get',{'nodeId':eid});a=[pt[0],pt[1]-12];await drag(a,[a[0]+32,a[1]+16]);out['checks'].append({'case':'12 pixels away','before':before,'after':await state(),'nodeBefore':node,'nodeAfter':await c('anim.node.get',{'nodeId':eid})})
   other=next(e['id'] for e in els if e['name']=='G502');pos=node['static']['position'];await c('anim.transform.set',{'nodeIds':[other],'target':'static','position':{'x':pos['x'],'y':pos['y'],'z':pos['z']+6/240}});await c('edit.selection.set',{'context':'staging','ids':[]});a=[pt[0],pt[1]-12];move(*a);button(True);button(False);await asyncio.sleep(.6);out['checks'].append({'case':'two lines six pixels apart, press twelve from nearer','nearer':eid,'other':other,'selection':await c('edit.selection.get',{})})
  elif n==4:
   h=D.front();bar=D.u32.GetMenu(h);labels=D.menu_labels(bar);vi=labels.index('View');menu=D.u32.GetSubMenu(bar,vi);items=D.menu_labels(menu);ci=items.index('Centre on Pointer')
   old.key(0x12)
   for i in range(vi):old.key(0x27)
   old.key(0x28);await asyncio.sleep(.5)
   out['freshMenu']={'state':int(D.u32.GetMenuState(menu,ci,0x400)),'status':await c('ui.statusBar.get',{})}
   old.key(0x1b);old.key(0x1b)
   for typ in ('top','camera'):
    await c('view.type.set',{'viewId':v,'type':typ});await asyncio.sleep(.7);a=point();move(*a);button(True);button(False);await asyncio.sleep(.5);move(*a);await asyncio.sleep(.4);before=await state()
    h=D.front();bar=D.u32.GetMenu(h);labels=D.menu_labels(bar);idx=labels.index('View');menu=D.u32.GetSubMenu(bar,idx);items=D.menu_labels(menu);out['menuItems']=items
    def menu_at(m,i):
     r=D.wintypes.RECT()
     if not D.u32.GetMenuItemRect(h,m,i,ctypes.byref(r)):raise RuntimeError('native menu rectangle unavailable')
     o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move(((r.left+r.right)/2-o.x)/out['dpr'],((r.top+r.bottom)/2-o.y)/out['dpr'])
    menu_at(bar,idx);button(True);button(False);await asyncio.sleep(.3);menu_at(menu,items.index('Centre on Pointer'));await asyncio.sleep(.4);out.setdefault('menuState',[]).append({'type':typ,'state':int(D.u32.GetMenuState(menu,ci,0x400)),'status':await c('ui.statusBar.get',{})});button(True);button(False);await asyncio.sleep(.7);out['checks'].append({'type':typ,'pointer':a,'canvas':rect(),'before':before,'after':await state()})
   out['notExercised']='Fresh-launch menu by keyboard before pointer ever entered view not exercised.'
  elif n in (4,5):
   await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[{'id':'animationTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':['drawAid.grid.set','drawAid.onionSkin.set','drawAid.autoLightTable.set','playback.loop.set','lipsync.panel.open','playStop']}}});await asyncio.sleep(1)
   controls=t.cdp.js("[...document.querySelectorAll('button[data-tt-id]')].filter(e=>e.getBoundingClientRect().width>0).map(e=>({id:e.dataset.ttId,title:e.title,disabled:e.disabled,rect:e.getBoundingClientRect().toJSON()}))")
   out['controls']=controls
   toolbar=[x for x in controls if x['id'].startswith('mainToolbar.')];tools=[x for x in controls if 'tool.' in x['id'] or 'Tools.' in x['id']]
   chosen=toolbar[:6]+tools[:4]
   disabled=next((x for x in toolbar if x['disabled']),None)
   if disabled and disabled not in chosen:chosen.append(disabled)
   async def status(label):
    await asyncio.sleep(2);out['checks'].append({'label':label,'agent':await c('ui.statusBar.get',{}),'drawn':t.cdp.js("document.querySelector('[data-tt-id=\"status.description\"]')?.textContent")})
   for x in (chosen if n==4 else []):
    r=x['rect'];move(r['x']+r['width']/2,r['y']+r['height']/2);await status(x['id']);a=point();move(*a);await status('empty after '+x['id'])
   if n==4:
    for x in toolbar[:4]:
     rr=x['rect'];move(rr['x']+rr['width']/2,rr['y']+rr['height']/2)
    await status('rapid stop last')
    for x in toolbar[:4]:
     rr=x['rect'];move(rr['x']+rr['width']/2,rr['y']+rr['height']/2)
    move(*point());await status('rapid off toolbar')
   if toolbar and n==5:
    x=toolbar[0];r=x['rect'];pt=[r['x']+r['width']/2,r['y']+r['height']/2];move(*pt);await status('source toolbar')
    h=D.front();bar=D.u32.GetMenu(h);vi=D.menu_labels(bar).index('View');menu=D.u32.GetSubMenu(bar,vi)
    def menu_move(m,i):
     q=D.wintypes.RECT();D.u32.GetMenuItemRect(h,m,i,ctypes.byref(q));o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move(((q.left+q.right)/2-o.x)/out['dpr'],((q.top+q.bottom)/2-o.y)/out['dpr'])
    menu_move(bar,vi);button(True);button(False);await asyncio.sleep(.3);menu_move(menu,D.menu_labels(menu).index('Status Bar'));await status('source menu Status Bar');move(*pt);old.key(0x1b);out['checks'].append({'label':'Escape immediate','agent':await c('ui.statusBar.get',{}),'drawn':t.cdp.js("document.querySelector('[data-tt-id=\"status.description\"]')?.textContent")});await status('Escape with pointer over toolbar')
    menu_move(bar,vi);button(True);button(False);await asyncio.sleep(.3)
    menu_move(menu,D.menu_labels(menu).index('Status Bar'));button(True);button(False);await asyncio.sleep(.5)
    await status('chosen harmless Status Bar toggle')
    # Restore status bar with the same harmless menu command.
    menu_move(bar,vi);button(True);button(False);await asyncio.sleep(.3)
    menu_move(menu,D.menu_labels(menu).index('Status Bar'));button(True);button(False);await asyncio.sleep(.5)
    await status('restored Status Bar')
   out['coverage']={'toolbar':len(toolbar),'tools':len(tools),'chosen':[x['id'] for x in chosen]}


  elif n==6:
   els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501')
   for tool in ('grabber','select'):
    await c('tool.active.set',{'toolId':tool});a=point();before=await state()
    if tool=='select':hold(0x20,True)
    await drag(a,[a[0]+48,a[1]+24])
    if tool=='select':hold(0x20,False)
    out['checks'].append({'action':tool+' pan','before':before,'after':await state(),'capture':await compare()})
   await c('anim.tool.set',{'tool':'select'})
   sc=scene();pp=next(x for x in sc['segments'] if x['elementId']==eid)['outline']
   p=[sum(q[0] for q in pp)/len(pp),sum(q[1] for q in pp)/len(pp)]
   aa,bb,cc,dd,ee,ff=sc['ortho']['planeToView'];r=rect();a=[r['x']+aa*p[0]+cc*p[1]+ee,r['y']+bb*p[0]+dd*p[1]+ff]
   move(*a);button(True);button(False);await asyncio.sleep(.5)
   out['checks'].append({'action':'select line','state':await state(),'capture':await compare()})
   node=await c('anim.node.get',{'nodeId':eid});await drag(a,[a[0]+32,a[1]+16])
   out['checks'].append({'action':'move line','before':node,'after':await c('anim.node.get',{'nodeId':eid}),'capture':await compare()})
   old.key(0x5a,0x11);await asyncio.sleep(.8)
   out['checks'].append({'action':'undo move','node':await c('anim.node.get',{'nodeId':eid}),'capture':await compare()})
   v='drawingView'
   await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
   await c('view.active.set',{'viewId':v})
   await c('app.context.set',{'elementId':eid,'frame':1});await c('tool.active.set',{'toolId':'brush'});await asyncio.sleep(.6)
   before=await state();a=point();await drag(a,[a[0]+60,a[1]+30])
   out['checks'].append({'action':'brush stroke','before':before,'after':await state(),'capture':await compare()})
   old.key(0x5a,0x11);await asyncio.sleep(.8)
   out['checks'].append({'action':'undo brush','state':await state(),'capture':await compare()})
  elif n==60:
   els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501')
   await c('anim.transform.set',{'nodeIds':[eid],'target':'static','scale':{'x':1,'y':4}})
   await c('edit.selection.set',{'context':'staging','ids':[eid]});await c('anim.tool.set',{'tool':'scale'})
   for typ,deg in (('top',37),('side',120)):
    await c('view.type.set',{'viewId':v,'type':typ});await c('view.rotation.set',{'viewId':v,'degrees':deg});await asyncio.sleep(1)
    sc=scene();f=sc['staging']['furniture'];out['checks'].append({'type':typ,'degrees':deg,'furniture':f,'capture':await compare()})
   out['notExercised']='Top/Side expose box only: handles empty, pivot null. Handle drag cannot run (spec/05_scene_planning.md:347-349; scene_gesture.rs:478).'

  elif n==7:
   els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501');peg=next(e['id'] for e in els if e['name']=='P100')
   for temporary in (False,True):
    pending=[]
    await c('tool.active.set',{'toolId':'grabber' if not temporary else 'select'});a=point();before=await state()
    if temporary:hold(0x20,True)
    async def edit():
     pending.extend([asyncio.create_task(c('anim.transform.set',{'nodeIds':[eid],'target':'static','position':{'x':3 if temporary else 2,'z':2}})),asyncio.create_task(c('anim.key.add',{'nodeIds':[peg],'frame':11 if temporary else 7,'channels':['position']}))]);await asyncio.sleep(.03)
    await drag(a,[a[0]+48,a[1]+24],edit)
    if temporary:hold(0x20,False)
    out.setdefault('edits',[]).extend(await asyncio.gather(*pending))
    await asyncio.sleep(1);out['checks'].append({'temporary':temporary,'before':before,'after':await state(),'capture':await compare()})
  else:out['notExercised']='No procedure implemented for this step yet.'
 except Exception as e:out['error']=str(e);out['trace']=traceback.format_exc()
 finally:
  try:
   button(False);hold(0x20,False);move(5,5)
  except Exception:pass
  (ROOT/'reviews/evidence/M6-C6.1c-r3'/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved',n,'error:',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
