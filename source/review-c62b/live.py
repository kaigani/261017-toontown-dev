import asyncio,ctypes,json,sys,time,traceback
from pathlib import Path
import bootstrap as B
D=B.D;old=B.old;ROOT=B.ROOT
async def test(t,n):
 c=t.cmd;out={'step':n,'checks':[]}
 try:
  await c('project.create',{'name':'Live A','onUnsaved':'discard'})
  el=(await c('element.create',{'type':'drawing','name':'Live drawing'}))['elementIds'][0]
  await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':40})
  pg=(await c('element.create',{'type':'peg','name':'Live peg'}))['elementIds'][0]
  await c('element.parent.set',{'elementIds':[el],'parentId':pg})
  cam=await c('anim.camera.create',{'name':'Live camera'});out['cameraCreate']=cam
  for f,v in [(1,0),(10,30),(20,10)]:await c('anim.function.key.add',{'nodeId':pg,'channel':'rotation','frame':f,'value':v})
  await c('anim.path.set',{'nodeId':pg,'points':[{'kind':'key','frame':1,'x':-2,'y':0,'z':0},{'kind':'control','frame':5,'x':0,'y':2,'z':1},{'kind':'key','frame':10,'x':2,'y':1,'z':2},{'kind':'key','frame':20,'x':4,'y':0,'z':3}]})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{'bottom':[{'tabs':['timeline'],'current':'timeline','size':220}]},'floating':[],'toolPalettes':[{'id':'animationTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]}}})
  await asyncio.sleep(1);t.cdp=D.Cdp(D.CDP_PORT);out['dpr']=t.cdp.js('devicePixelRatio')
  def js(s):return t.cdp.js(s)
  def rect(i):return js('document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').getBoundingClientRect().toJSON()')
  def move(x,y):
   h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p));x=round(o.x+x*out['dpr']);y=round(o.y+y*out['dpr'])
   for k in range(1,7):D.front();D.u32.SetCursorPos(round(p.x+(x-p.x)*k/6),round(p.y+(y-p.y)*k/6));time.sleep(.012)
  def button(d):D.front();D.e6._send_button(d)
  def hold(v,d):
   D.front();i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(v,0),8 if d else 10,0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  def click(i):
   js('document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').scrollIntoView({block:"nearest"})');time.sleep(.15)
   r=rect(i);move(r['x']+r['width']/2,r['y']+r['height']/2);button(True);button(False);time.sleep(.3)
  async def drag(a,b,mod=None,cancel=False):
   move(*a)
   if mod:hold(mod,True)
   button(True)
   for k in range(1,9):move(a[0]+(b[0]-a[0])*k/8,a[1]+(b[1]-a[1])*k/8)
   if cancel:old.key(0x1b)
   button(False)
   if mod:hold(mod,False)
   if mod==0x12:old.key(0x1b);old.key(0x1b)
   await asyncio.sleep(.6)
  def controls():return js("[...document.querySelectorAll('[data-tt-id^=\"functionEditor\"]')].map(e=>({id:e.dataset.ttId,text:e.tagName==='CANVAS'?'':e.textContent,value:e.value,disabled:e.disabled})).filter(e=>e.id!=='functionEditor')")
  def summary():return json.loads(js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')?.getAttribute('data-tt-value')||'null'"))
  def fullplot():
   r=rect('functionEditor.plot');req=json.dumps({'generation':0,'width':round(r['width']),'height':round(r['height'])})
   return js("window.__TAURI_INTERNALS__.invoke('function_plot',{json:"+json.dumps(req)+"}).then(x=>JSON.parse(typeof x==='string'?x:new TextDecoder().decode(x)))")
  def point(f):
   k=next(k for k in summary()['keys'] if k['frame']==f);r=rect('functionEditor.plot');return [r['x']+k['at'][0],r['y']+k['at'][1]]
  async def state(label):
   q={'label':label,'editor':await c('anim.functionEditor.get',{}),'function':None if label=='deleted' else await c('anim.function.get',{'nodeId':pg,'channel':'rotation'}),'history':await c('edit.history.get',{'limit':4}),'plot':summary(),'controls':controls()};out['checks'].append(q);return q
  async def openrot():
   await c('edit.selection.set',{'context':'staging','ids':[pg]});await c('anim.functionEditor.open',{'nodeId':pg,'channel':'rotation'});await c('window.panel.set',{'panelId':'functionEditor','visible':True,'focus':True});await asyncio.sleep(.8)
  async def choose(i,value):
   opts=js('Array.from(document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').options).map(e=>({value:e.value,disabled:e.disabled,text:e.textContent}))');out.setdefault('options',[]).append({'id':i,'options':opts})
   idx=next(j for j,x in enumerate(opts) if x['value']==value);click(i);old.key(0x24)
   for x in opts[:idx]:
    if not x['disabled']:old.key(0x28)
   old.key(0x0d);await asyncio.sleep(.5)
  if n==1:
   await c('edit.selection.set',{'context':'staging','ids':[]})
   def screen_click(x,y):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
   D.click_screen=screen_click
   D.choose_menu(['Window','Panels','Function Editor']);await asyncio.sleep(.7);await state('nothing selected')
   for node in [pg,el,pg]:
    rows=js("[...document.querySelectorAll('[data-tt-id^=\"timeline.row.\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent}))");out['rows']=rows
    target=next(x['id'] for x in rows if node in x['id']);click(target);await asyncio.sleep(.5);await state('click '+node)
   await c('element.rename',{'elementId':pg,'name':'Renamed live peg'});await asyncio.sleep(.5);await state('renamed')
   await c('element.delete',{'elementIds':[pg]});await asyncio.sleep(.5);await state('deleted')
  else:
   await openrot()
   if n==2:
    channels=js("Array.from(document.querySelector('[data-tt-id=\"functionEditor.channel\"]').options).map(e=>e.value)")
    for channel in channels:
     await choose('functionEditor.channel',channel);out['checks'].append({'channel':channel,'plot':summary(),'agent':await c('anim.function.get',{'nodeId':pg,'channel':channel+'.x' if channel in ['position','pivot'] else channel})})
    for channel in ['rotation','position']:
     await choose('functionEditor.channel',channel);await choose('functionEditor.curveType','spline');out['checks'].append({'typeAfter':await c('anim.function.get',{'nodeId':pg,'channel':channel+'.x' if channel=='position' else channel})})
   elif n in [3,9,16]:
    if n==9:
     for ident in ['zoomX.in','zoomX.out','zoomY.in','zoomY.out','fit','grid','grid']:
      click('functionEditor.'+ident);await state(ident)
    if n==16:await c('anim.function.key.set',{'nodeId':pg,'channel':'rotation','frame':10,'value':42});await asyncio.sleep(.5);await state('agent edit')
    before=await state('before drag');p=fullplot();out['scaleBefore']=p['rulers'];ticks=p['rulers']['values'];u,v=ticks[:2];out['expectedDragValue']=next(k['value'] for k in p['keys'] if k['frame']==10)-40*(v['value']-u['value'])/(v['y']-u['y']);a=point(10);b=[a[0],a[1]-40];await drag(a,b);await state('after drag')
    a=point(10);await drag(a,[a[0],a[1]-20],cancel=True);await state('escape drag');old.key(0x5a,0x11);await asyncio.sleep(.5);await state('undo')
    if n==16:
     a=point(10);move(*a);button(True);move(a[0],a[1]+10)
     task=asyncio.create_task(c('anim.function.key.remove',{'nodeId':pg,'channel':'rotation','frames':[20]}));await asyncio.sleep(.3);move(a[0],a[1]+30);button(False);out['concurrentResult']=await task;await asyncio.sleep(.5);await state('concurrent release')
   elif n==4:
    p=summary();a=point(10);b=point(20);x=round((a[0]+b[0])/2);r=rect('functionEditor.plot');mid=next(x for x in p['mids'] if x['x']>a[0]-r['x']);y=r['y']+mid['y'];f=15
    out['evalBefore']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[f],'include':['animated']});await state('before add');await drag([x,y],[x,y],0x12);await state('added');a=point(15);await drag(a,a,0x12);await state('removed');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo remove');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo add')
   elif n==5:
    a=point(10);z=point(20);dx=(z[0]-a[0])/10
    await drag(a,[a[0]+4*dx,a[1]],0x11);await state('duplicate 14');a=point(14);await drag(a,[a[0]+20*dx,a[1]],0x10);await state('right stop');a=point(19);await drag(a,[a[0]-20*dx,a[1]],0x10);await state('left stop');a=point(11);z=point(10);await drag(a,[z[0],a[1]],0x11);await state('duplicate occupied')
   elif n==6:
    a=point(10);await drag(a,a);await choose('functionEditor.curveType','spline');await state('spline selected');p=fullplot();k=next(k for k in p['keys'] if k['frame']==10);r=rect('functionEditor.plot');a=[r['x']+k['right'][0],r['y']+k['right'][1]];await drag(a,[a[0]+20,a[1]+20]);await state('handle dragged');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo handle')
    await choose('functionEditor.curveType','interpolation');await state('interpolation')
   elif n==7:
    a=point(10);await drag(a,a)
    for val,finish in [('55','enter'),('65','blur'),('75','escape'),('abc','enter')]:
     click('functionEditor.value');old.key(0x41,0x11);old.text(val)
     if finish=='blur':click('functionEditor.header')
     else:old.key(0x1b if finish=='escape' else 0x0d)
     await asyncio.sleep(.4);await state(val+' '+finish)
    click('functionEditor.frame');old.key(0x41,0x11);old.text('20');old.key(0x0d);await asyncio.sleep(.4);await state('occupied frame');click('functionEditor.constant');await asyncio.sleep(.4);await state('constant');out['midEval']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[15],'include':['animated']})
   elif n==8:
    async def syncstate(label):
     await state(label);out['checks'][-1]['app']=await c('app.state.get',{});out['checks'][-1]['indicator']=fullplot()['currentFrame']
    async def ruler(f):
     r=rect('timeline.ruler');a=[r['x']+(f-1)*16+8,r['y']+r['height']/2];await drag(a,a)
    click('functionEditor.syncFrame');a=point(20);await drag(a,a);await syncstate('sync click20');await ruler(10);await syncstate('sync ruler10');click('functionEditor.syncFrame');a=point(20);await drag(a,a);await syncstate('off click20');await ruler(1);await syncstate('off ruler1')
   elif n==10:
    await choose('functionEditor.channel','position')
    for axis in ['x','y','z']:
     await choose('functionEditor.projection',axis);out['checks'].append({'axis':axis,'controls':controls(),'plot':summary(),'before':await c('anim.path.get',{'nodeId':pg})});a=point(10);await drag(a,[a[0],a[1]-20]);out['checks'].append({'after':await c('anim.path.get',{'nodeId':pg})})
   elif n in [13,14,15]:
    await c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});await asyncio.sleep(.5)
    async def fields(label):
     out['checks'].append({'label':label,'path':await c('anim.path.get',{'nodeId':pg}),'history':await c('edit.history.get',{'limit':4}),'ui':js("[...document.querySelectorAll('[data-tt-id^=\"properties.\"]')].map(e=>({id:e.dataset.ttId,text:e.tagName==='INPUT'?'':e.textContent,value:e.value,disabled:e.disabled,readOnly:e.readOnly}))")})
    async def typed(i,v):
     js('document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').scrollIntoView({block:"center"})');await asyncio.sleep(.2);click(i);old.key(0x41,0x11);old.text(v);old.key(0x0d);await asyncio.sleep(.5)
    if n==13:
     pts=(await c('anim.path.get',{'nodeId':pg}))['points'];await c('anim.path.point.select',{'pointIds':[pts[2]['id']],'moveCurrentFrame':False});await asyncio.sleep(.4);click('properties.page.motionPoint');await fields('selected middle')
     for i,v in [('x','3'),('frame','11'),('frame','11.5'),('frame','20')]:await typed('properties.motionPoint.'+i,v);await fields(i+' '+v)
     await c('anim.path.point.select',{'pointIds':[pts[0]['id']],'moveCurrentFrame':False});await asyncio.sleep(.4);click('properties.motionPoint.lockInTime');await fields('unlock first')
     await c('anim.path.point.select',{'pointIds':[pts[2]['id']],'moveCurrentFrame':False});await asyncio.sleep(.4);click('properties.motionPoint.lockInTime');await fields('unlock middle')
     for ids in [[pts[1]['id']],[pts[1]['id'],pts[2]['id']]]:
      await c('anim.path.point.select',{'pointIds':ids,'moveCurrentFrame':False});await asyncio.sleep(.4);i='properties.motionPoint.tension';js('document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').scrollIntoView({block:"center"})');await asyncio.sleep(.2);r=rect(i);await drag([r['x']+r['width']*.5,r['y']+r['height']/2],[r['x']+r['width']*.8,r['y']+r['height']/2]);await fields('tension '+str(len(ids)))
    elif n==14:
     cid=cam.get('cameraId') or cam.get('elementIds',[None])[0];out['cameraId']=cid
     await c('app.context.set',{'elementId':cid,'frame':1});await c('xsheet.currentCell.set',{'elementId':cid,'frame':1});await asyncio.sleep(.4);click('properties.page.element');await fields('camera before')
     for i,v in [('offsetZ','20'),('roll','15'),('fov','60'),('fov','0'),('fov','180')]:
      await typed('properties.camera.'+i,v);await fields(i+' '+v);out['checks'][-1]['camera']=await c('anim.camera.get',{'cameraId':cid})
     await choose('properties.camera.fovMode','dynamic');await fields('dynamic');await c('anim.functionEditor.open',{'nodeId':cid,'channel':'rotation'});await asyncio.sleep(.4);out['dynamicPicker']=controls();await choose('properties.camera.fovMode','static');await fields('static')
    else:
     cid=cam.get('cameraId') or cam.get('elementIds',[None])[0]
     for node,page,prefix in [(pg,'element','peg'),(el,'element','element'),(cid,'element','camera')]:
      await c('app.context.set',{'elementId':node,'frame':1});await c('xsheet.currentCell.set',{'elementId':node,'frame':1});await asyncio.sleep(.4);click('properties.page.'+page);click('properties.'+prefix+'.velocity');await asyncio.sleep(.4);await state('velocity '+prefix)
   elif n in [11,12]:
    await c('window.panel.set',{'panelId':'functionEditor','visible':False});await c('window.panel.set',{'panelId':'properties','visible':True});await c('edit.selection.set',{'context':'staging','ids':[pg]});await c('view.active.set',{'viewId':'cameraView'});await c('view.zoom.set',{'viewId':'cameraView','zoom':0.25});await asyncio.sleep(.5);click('animationTools.motion');await asyncio.sleep(.6)
    def canvas():return json.loads(js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value')"))
    out['canvasBefore']=canvas()
    async def pathstate(label):
     out['checks'].append({'label':label,'path':await c('anim.path.get',{'nodeId':pg}),'selection':await c('edit.selection.get',{'context':'functionEditor'}),'app':await c('app.state.get',{}),'ui':js('document.body.innerText.slice(-3500)'),'history':await c('edit.history.get',{'limit':4})})
    pts=canvas()['motionPoints'];r=rect('cameraView.canvas');k=next(q for q in pts if q['frame']==10);a=[r['x']+k['at'][0],r['y']+k['at'][1]];await drag(a,a);await pathstate('click key')
    if n==11:
     import base64
     shot=t.cdp.call('Page.captureScreenshot',{'format':'png'})['result']['data'];(t.work/'motion.png').write_bytes(base64.b64decode(shot));out['captureRuntime']=str(t.work/'motion.png')
     await drag(a,[a[0]+32,a[1]+16]);await pathstate('drag point');old.key(0x2e);await asyncio.sleep(.5);await pathstate('delete point');out['elementsAfterDelete']=await c('element.list',{})
    else:
     for item in ['next','previous','previous','previous','next','next','next']:
      r=rect('cameraView.canvas');move(r['x']+r['width']*.4,r['y']+r['height']*.4);D.front();D.u32.mouse_event(8,0,0,0,0);D.u32.mouse_event(16,0,0,0,0);await asyncio.sleep(.3);click('cameraView.sceneMenu.motionPoint.'+item);await asyncio.sleep(.4);await pathstate(item)
 except Exception as e:out['error']=str(e);out['trace']=traceback.format_exc()
 finally:
  try:button(False)
  except Exception:pass
  folder=ROOT/'reviews/evidence/M6-C6.2b-r1a';folder.mkdir(parents=True,exist_ok=True);(folder/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved step',n,'error',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
