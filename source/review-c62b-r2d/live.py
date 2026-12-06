import asyncio,ctypes,json,sys,time,traceback
from pathlib import Path
import bootstrap as B
D=B.D;old=B.old;ROOT=B.ROOT
async def test(t,n):
 c=t.cmd;out={'step':n,'checks':[]}
 try:
  await c('project.create',{'name':'R2D','onUnsaved':'discard'})
  el=(await c('element.create',{'type':'drawing','name':'D'}))['elementIds'][0]
  await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':5})
  pg=(await c('element.create',{'type':'peg','name':'P1'}))['elementIds'][0]
  await c('element.parent.set',{'elementIds':[el],'parentId':pg})
  pg2=(await c('element.create',{'type':'peg','name':'P2'}))['elementIds'][0]
  await c('element.timing.set',{'elementIds':[pg,pg2],'start':1,'duration':48})
  await c('app.context.set',{'elementId':el,'frame':1})
  await c('draw.rectangle.add',{'from':{'x':-60,'y':-40},'to':{'x':60,'y':40},'layer':'new'})
  cam=await c('anim.camera.create',{'name':'Live camera'});out['cameraCreate']=cam
  for f,v in [(1,0),(10,30)]:await c('anim.function.key.add',{'nodeId':pg2,'channel':'rotation','frame':f,'value':v})
  await c('anim.path.set',{'nodeId':pg2,'points':[{'kind':'key','frame':1,'x':-2,'y':0,'z':0,'tension':0.2,'continuity':0.3,'bias':0.4},{'kind':'key','frame':10,'x':2,'y':1,'z':2},{'kind':'control','frame':15,'x':3,'y':2,'z':1},{'kind':'key','frame':20,'x':4,'y':0,'z':3}]})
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
   out.setdefault('clicks',[]).append(i)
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
  def canvas():
   q=json.loads(js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value')"));q.pop('metrics',None);return q
  def fields():return js("[...document.querySelectorAll('[data-tt-id^=\"properties.\"]')].map(e=>({id:e.dataset.ttId,text:e.children.length?'':e.textContent,value:e.value,checked:e.checked,disabled:e.disabled,readOnly:e.readOnly}))")
  async def state(label):
   q={'label':label,'path':None if label=='node deleted' else await c('anim.path.get',{'nodeId':pg2}),'pointSelection':await c('edit.selection.get',{'context':'functionEditor'}),'selection':await c('edit.selection.get',{'context':'staging'}),'app':await c('app.state.get',{}),'history':await c('edit.history.get',{'limit':3}),'tool':await c('anim.tool.get',{}),'fields':fields(),'canvas':canvas(),'text':js('document.body.innerText.slice(-1800)')};out['checks'].append(q);return q
  def point(f=None,control=False):
   q=next(q for q in canvas()['motionPoints'] if (q['kind']=='control' if control else q['frame']==f));r=rect('cameraView.canvas');return [r['x']+q['at'][0],r['y']+q['at'][1]]
  async def select(f=None,control=False,mod=None):
   a=point(f,control);await drag(a,a,mod)
  async def typed(i,v):
   click(i);old.key(0x41,0x11);old.text(str(v));old.key(0x0d);await asyncio.sleep(.4)
  async def shot(label):
   import base64
   r=rect('cameraView.canvas');p=t.work/(label+'.png');p.write_bytes(base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data']));out.setdefault('captures',[]).append(str(p));print('CAPTURE',p,flush=True)
  async def undo():
   await c('edit.undo',{});await asyncio.sleep(.4);await state('undo')
  def screen_click(x,y):
   h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
  D.click_screen=screen_click
  await c('window.panel.set',{'panelId':'properties','visible':True})
  await c('edit.selection.set',{'context':'staging','ids':[pg2]})
  await c('view.active.set',{'viewId':'cameraView'});await c('view.zoom.set',{'viewId':'cameraView','zoom':0.25});await asyncio.sleep(.5)
  if n<=15 or n in [23,24,25]:
   click('animationTools.motion');await asyncio.sleep(.4)
  await state('initial')
  if n==1:await shot('points')
  elif n==2:
   click('properties.page.toolOptions');await select(10);await state('clicked10')
  elif n==3:
   await select(10);await state('before');a=point(10);move(*a);button(True);move(a[0]+20,a[1]+10);await shot('mid-drag');await state('held');move(a[0]+40,a[1]+20);button(False);await asyncio.sleep(.5);await state('released');await undo()
  elif n==4:
   q=canvas();out['curveBefore']=q;r=rect('cameraView.canvas');out['canvasKeys']=list(q)
   # Polyline coordinates are read from the rendered path summary.
   a=[r['x']+290,r['y']+213];out['click']=a;await drag(a,a);await state('inserted');await undo()
  elif n==5:
   out['bindings']=await c('keymap.list',{});out['gestures']=json.loads((ROOT/'desktop/src/ui-bindings/window-gestures.json').read_text());await c('timeline.currentFrame.set',{'frame':15});r=rect('cameraView.canvas');a=[r['x']+r['width']*.7,r['y']+r['height']*.7];await drag(a,a,0x12);await state('alt added');info=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(info).value=72;out['menuReadOk']=bool(D.u32.GetGUIThreadInfo(0,ctypes.byref(info)));out['nativeMenuActive']=bool(ctypes.c_uint.from_buffer(info,4).value & 4)
  elif n in [6,7]:
   await select(control=True) if n==6 else await select(10)
   if n==7:click('animationTools.select')
   await state('before delete');old.key(0x2e);await asyncio.sleep(.5);out['elements']=await c('element.list',{});await state('node deleted' if n==7 else 'deleted');await undo()
  elif n==8:
   await select(1)
   for i in ['next']*3+['previous']*3:
    click('properties.motionPoint.'+i);await state(i)
  elif n==9:
   await select(10)
   for i,v in [('x',3),('frame',12),('frame',12.5),('frame',20)]:
    await typed('properties.motionPoint.'+i,v);await state(str(v))
  elif n==10:
   await select(1);click('properties.motionPoint.lockInTime');await state('refused end');old.key(0x0d);await asyncio.sleep(.3);await select(10);click('properties.motionPoint.lockInTime');await state('unlocked');click('properties.motionPoint.lockInTime');await state('locked')
  elif n in [11,12]:
   await select(10)
   if n==12:
    await select(20,mod=0x10);await state('shift attempt');await select(20,mod=0x11);await state('ctrl attempt');pts=(await c('anim.path.get',{'nodeId':pg2}))['points'];await c('anim.path.point.select',{'pointIds':[pts[1]['id'],pts[3]['id']],'moveCurrentFrame':False});await asyncio.sleep(.4)
   await state('selected');i='properties.motionPoint.tension';js('document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').scrollIntoView({block:"center"})');await asyncio.sleep(.3);r=rect(i);a=[r['x']+r['width']*.5,r['y']+r['height']/2];move(*a);button(True);move(r['x']+r['width']*.8,a[1]);await shot('tension-held');await state('held');button(False);await asyncio.sleep(.5);await state('released');await undo()
  elif n==13:
   await select(control=True);await state('control');await select(10);await typed('properties.motionPoint.rotation',45);out['rotation']=await c('anim.function.get',{'nodeId':pg2,'channel':'rotation'});await state('rotation45')
  elif n==14:
   await select(10)
   for frame,action in [(5,'addKey'),(7,'addControl'),(7,'remove')]:
    await c('timeline.currentFrame.set',{'frame':frame});
    if action=='remove':
     pts=(await c('anim.path.get',{'nodeId':pg2}))['points'];target=next(p for p in pts if p['kind']=='control' and p['frame']<10);await c('anim.path.point.select',{'pointIds':[target['id']],'moveCurrentFrame':False});await asyncio.sleep(.3)
    click('properties.motionPoint.'+action);await state(action)
  elif n in [15,16,17]:
   cid=cam.get('cameraId') or cam.get('elementIds',[None])[0]
   if n==15:
    await c('prefs.set',{'values':{'staging.units.coordinate':'centimetres'}});await select(10);await state('cm point');await typed('properties.motionPoint.x',5.08);await state('typed cm')
   if n==17:
    await c('edit.selection.set',{'context':'staging','ids':[el]});click('properties.page.toolOptions');await state('before camera');D.choose_menu(['Animation','Select Current Camera'])
   else:
    await c('app.context.set',{'elementId':cid,'frame':1});await c('xsheet.currentCell.set',{'elementId':cid,'frame':1});await asyncio.sleep(.4);click('properties.page.element')
   await asyncio.sleep(.5);await state('camera')
   out['camera']=await c('anim.camera.get',{'cameraId':cid})
   if n==16:
    await c('anim.camera.current.set',{'cameraId':cid});await asyncio.sleep(.5)
    for i,v in [('offsetZ',20),('roll',15),('fov',60),('fov',0),('fov',180)]:
     if i=='fov' and v==60:await shot('before-fov')
     await typed('properties.camera.'+i,v);await state(i+str(v));out.setdefault('cameraStates',[]).append(await c('anim.camera.get',{'cameraId':cid}))
     if i=='fov' and v==60:await shot('after-fov')
   if n==17:out['timeline']=js("[...document.querySelectorAll('[data-tt-id^=\"timeline.row.\"]')].map(e=>({id:e.dataset.ttId,selected:e.getAttribute('aria-selected'),class:e.className}))")
  elif 18<=n<=22 or n==26:
   await c('edit.selection.set',{'context':'staging','ids':[el]});click('animationTools.record');await asyncio.sleep(.5);await state('record chosen')
   if n==18:
    D.choose_menu(['Window','Panels','Motion Recording']);await state('closed');click('animationTools.select');click('animationTools.record');await state('rechosen')
   else:
    async def rec(label,kind='translate',seconds=1.6,cancel=False,keys=False):
     import math
     await asyncio.sleep(.5)
     cv=canvas();box=cv['furniture']['box'];r=rect('cameraView.canvas');cx=(box[0]+box[2])/2;cy=(box[1]+box[3])/2
     a=[cx,cy]
     if kind=='rotate':a=cv['furniture']['rotate']
     if kind in ['zone','corner']:a=[box[2]+(8 if kind=='zone' else 0),box[1]-(8 if kind=='zone' else 0)]
     out.setdefault('presses',[]).append({'label':label,'kind':kind,'box':box,'at':a})
     a=[r['x']+a[0],r['y']+a[1]];move(*a);button(True);st=time.monotonic()
     for k in range(1,21):
      if kind in ['rotate','zone']:
       dx=a[0]-(r['x']+cx);dy=a[1]-(r['y']+cy);angle=k/20*.45;move(r['x']+cx+dx*math.cos(angle)-dy*math.sin(angle),r['y']+cy+dx*math.sin(angle)+dy*math.cos(angle))
      else:move(a[0]+k,a[1]+k*.4)
      await asyncio.sleep(max(0,st+seconds*k/20-time.monotonic()))
      if k in [8,16]:out.setdefault('midFrames',[]).append(await c('app.state.get',{}))
      if k==10 and keys:old.key(0xbe);old.key(0x52,0x10);out['heldTool']=await c('anim.tool.get',{})
     if cancel:old.key(0x1b)
     out.setdefault('durations',[]).append({'label':label,'seconds':time.monotonic()-st});button(False);await asyncio.sleep(.5)
     out.setdefault('recorded',[]).append({'label':label,'keys':await c('anim.key.list',{'nodeId':el}),'functions':[await c('anim.function.get',{'nodeId':el,'channel':ch}) for ch in ['rotation','scale.x','scale.y']],'state':await c('app.state.get',{}),'history':await c('edit.history.get',{'limit':30})})
    if n==19:await shot('record-box');await rec('handle','rotate');await undo()
    elif n==20:
     await rec('outside corner','zone');await undo();await c('timeline.currentFrame.set',{'frame':1});await rec('corner handle','corner');await undo()
    elif n==21:
     await rec('translate',seconds=2);await rec('cancel',seconds=1.6,cancel=True)
    elif n==22:
     await rec('blocked keys',seconds=1.5,keys=True);old.key(0xbe);await asyncio.sleep(.5);await state('period after')
    else:
     await rec('regression translate');await undo()
     await c('timeline.view.set',{'zoomLevel':6,'firstFrame':1});await c('cell.select',{'elementIds':[pg2],'from':1,'to':10});await asyncio.sleep(.6)
     async def tm(f,item):
      await c('timeline.view.set',{'zoomLevel':6,'firstFrame':20 if f==25 else 1});await asyncio.sleep(.5)
      tr=rect('timeline.tracks');rr=rect('timeline.row.'+pg2);move(tr['x']+(f-(20 if f==25 else 1))*16+8,rr['y']+rr['height']/2);D.front();D.u32.mouse_event(8,0,0,0,0);D.front();D.u32.mouse_event(16,0,0,0,0);await asyncio.sleep(.3);out.setdefault('timelineMenus',[]).append(js("[...document.querySelectorAll('[data-tt-id*=timeline]')].filter(e=>/Menu/.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,text:e.textContent}))"));click('timeline.cellMenu.timeline.cell.'+item)
     await tm(1,'copyKeys');await c('cell.select',{'elementIds':[pg2],'from':25,'to':25});await asyncio.sleep(.4);await tm(25,'pasteKeys');out['pastedKeys']=await c('anim.key.list',{'nodeId':pg2});await state('pasted keys');await undo()
     await c('tool.active.set',{'toolId':'grabber'});await asyncio.sleep(.4);r=rect('cameraView.canvas');a=[r['x']+r['width']/2,r['y']+r['height']/2];await state('before pan');await drag(a,[a[0]+40,a[1]+20]);await shot('panned');await state('after pan')
  elif n in [23,24]:
   def dialog():return js("[...document.querySelectorAll('[data-tt-id^=\"pointPaste\"]')].map(e=>({id:e.dataset.ttId,text:e.children.length?'':e.textContent,checked:e.checked,disabled:e.disabled}))")
   if n==24:
    D.choose_menu(['Edit']);out['freshAgainEnabled']=D.native_enabled(['Edit','Paste Special Again']);old.key(0x1b)
   await select(1);old.key(0x43,0x11);await select(10);out['target']=await c('anim.node.get',{'nodeId':pg2});D.choose_menu(['Edit','Paste Special']);await asyncio.sleep(.4);out['dialog']=dialog()
   for it in dialog():
    if it.get('checked') and it['id']!='pointPaste.x':click(it['id'])
   click('pointPaste.submit');await asyncio.sleep(.5);await state('paste X')
   if n==24:
    await select(20);await state('before again');D.choose_menu(['Edit','Paste Special Again']);await asyncio.sleep(.5);out['afterDialog']=dialog();await state('again')
   else:
    await select(control=True);old.key(0x43,0x11);await select(20);D.choose_menu(['Edit','Paste Special']);await asyncio.sleep(.4);out['controlDialog']=dialog();click('pointPaste.cancel')
  elif n==25:
   D.choose_menu(['Edit','Cut Special']);await asyncio.sleep(.4)
   def cd():return js("[...document.querySelectorAll('[data-tt-id^=\"channelCut\"]')].map(e=>({id:e.dataset.ttId,text:e.children.length?'':e.textContent,checked:e.checked,disabled:e.disabled}))")
   out['dialog']=cd()
   for it in cd():
    if it.get('checked') and it['id']!='channelCut.rotation':click(it['id'])
   click('channelCut.submit');await asyncio.sleep(.5);out['keysAfter']=await c('anim.key.list',{'nodeId':pg2});await state('cut');out['agentCut']=await old.e.run_cmd(t.s,'edit.cutSpecial',{});out['elementsAfterAgent']=await c('element.list',{})
 except Exception as e:
  out['error']=str(e);out['trace']=traceback.format_exc()
  try:await shot('error')
  except Exception:pass
 finally:
  try:button(False)
  except Exception:pass
  folder=ROOT/'reviews/evidence/M6-C6.2b-r2d';folder.mkdir(parents=True,exist_ok=True);(folder/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved step',n,'error',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
