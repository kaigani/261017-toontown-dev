import asyncio,ctypes,json,sys,time,traceback
from pathlib import Path
import bootstrap as B
D=B.D;old=B.old;ROOT=B.ROOT
async def test(t,n):
 c=t.cmd;out={'step':n,'checks':[]}
 try:
  await c('project.create',{'name':'R3','onUnsaved':'discard'})
  el=(await c('element.create',{'type':'drawing','name':'D'}))['elementIds'][0]
  await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':48})
  pg=(await c('element.create',{'type':'peg','name':'P'}))['elementIds'][0]
  await c('app.context.set',{'elementId':el,'frame':1});await c('draw.rectangle.add',{'from':{'x':-40,'y':-30},'to':{'x':40,'y':30},'layer':'new'})
  await c('element.parent.set',{'elementIds':[el],'parentId':pg})
  cam=await c('anim.camera.create',{'name':'Live camera'});out['cameraCreate']=cam
  for f,v in [(1,0),(10,30),(20,10)]:await c('anim.function.key.add',{'nodeId':pg,'channel':'rotation','frame':f,'value':v})
  await c('anim.path.set',{'nodeId':pg,'points':[{'kind':'key','frame':1,'x':-2,'y':0,'z':0},{'kind':'key','frame':10,'x':2,'y':1,'z':2},{'kind':'control','frame':15,'x':3,'y':2,'z':1},{'kind':'key','frame':20,'x':4,'y':0,'z':3}]})
  qg=(await c('element.create',{'type':'peg','name':'Q'}))['elementIds'][0]
  await c('element.timing.set',{'elementIds':[pg,qg],'start':1,'duration':48})
  await c('anim.path.set',{'nodeId':qg,'points':[{'kind':'key','frame':1,'x':-4,'y':3,'z':0},{'kind':'key','frame':20,'x':4,'y':3,'z':0}]})
  for ch,vals in [('pivot.x',[(1,1),(10,3)]),('pivot.y',[(1,2),(10,5)])]:
   for f,v in vals:await c('anim.function.key.add',{'nodeId':pg,'channel':ch,'frame':f,'value':v})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{'bottom':[{'tabs':['timeline'],'current':'timeline','size':220}]},'floating':[],'toolPalettes':[{'id':'animationTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':['playStop']}}})
  await c('edit.selection.set',{'context':'staging','ids':[pg]})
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
   r=rect(i);out.setdefault('inputTargets',[]).append({'id':i,'rect':r,'hit':js('document.elementFromPoint('+str(r['x']+r['width']/2)+','+str(r['y']+r['height']/2)+')?.closest("[data-tt-id]")?.dataset.ttId')});move(r['x']+r['width']/2,r['y']+r['height']/2);button(True);button(False);time.sleep(.3)
  async def drag(a,b,mod=None,cancel=False):
   move(*a)
   if mod:hold(mod,True)
   button(True)
   for k in range(1,9):move(a[0]+(b[0]-a[0])*k/8,a[1]+(b[1]-a[1])*k/8)
   if cancel:
    if mod:hold(mod,False)
    old.key(0x1b)
   button(False)
   if mod:hold(mod,False)
   if mod==0x12:
    await asyncio.sleep(.4);out['beforeAltCleanup']=await c('anim.functionEditor.get',{})
    old.key(0x1b);old.key(0x1b)
    class GUI(ctypes.Structure):
     _fields_=[('cbSize',ctypes.c_uint),('flags',ctypes.c_uint),('windows',ctypes.c_void_p*6),('rect',D.wintypes.RECT)]
    g=GUI();g.cbSize=ctypes.sizeof(g)
    if not D.u32.GetGUIThreadInfo(0,ctypes.byref(g)):raise RuntimeError('cannot check native menu state')
    out['menuFlagsAfterAlt']=g.flags
    if g.flags & 0x1c:raise RuntimeError('native menu remains active after Alt')
   await asyncio.sleep(.6)
  def controls():return js("[...document.querySelectorAll('[data-tt-id^=\"functionEditor\"]')].map(e=>({id:e.dataset.ttId,text:e.tagName==='CANVAS'?'':e.textContent,value:e.value,disabled:e.disabled})).filter(e=>e.id!=='functionEditor')")
  def summary():return json.loads(js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')?.getAttribute('data-tt-value')||'null'"))
  def fullplot():
   r=rect('functionEditor.plot');req=json.dumps({'generation':0,'width':round(r['width']),'height':round(r['height'])})
   return js("window.__TAURI_INTERNALS__.invoke('function_plot',{json:"+json.dumps(req)+"}).then(x=>JSON.parse(typeof x==='string'?x:new TextDecoder().decode(x)))")
  def point(f):
   k=next(k for k in summary()['keys'] if k['frame']==f);r=rect('functionEditor.plot');return [r['x']+k['at'][0],r['y']+k['at'][1]]
  async def state(label):
   q={'label':label,'editor':await c('anim.functionEditor.get',{}),'function':None if label=='deleted' else await c('anim.function.get',{'nodeId':pg,'channel':'rotation'}),'history':await c('edit.history.get',{'limit':4}),'plot':summary(),'controls':controls(),'status':js('document.querySelector(\'[data-tt-id="status.line"]\')?.textContent'),'gesture':js('document.querySelector(\'[data-tt-id="functionEditor.plot"]\')?.getAttribute("data-tt-gesture")')};out['checks'].append(q);return q
  async def openrot():
   await c('edit.selection.set',{'context':'staging','ids':[pg]});await c('anim.functionEditor.open',{'nodeId':pg,'channel':'rotation'});await c('window.panel.set',{'panelId':'functionEditor','visible':True,'focus':True});await asyncio.sleep(.8)
  async def choose(i,value):
   opts=js('Array.from(document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').options).map(e=>({value:e.value,disabled:e.disabled,text:e.textContent}))');out.setdefault('options',[]).append({'id':i,'options':opts})
   idx=next(j for j,x in enumerate(opts) if x['value']==value);click(i);old.key(0x24)
   for x in opts[:idx]:
    if not x['disabled']:old.key(0x28)
   old.key(0x0d);await asyncio.sleep(.5)
  async def typed(i,v,finish='enter'):
   click('functionEditor.'+i);old.key(0x41,0x11);[old.key(0xBE if ch=='.' else 0xBD if ch=='-' else ord(ch)) for ch in str(v)]
   if finish=='blur':
    r=rect('functionEditor.plot');await drag([r['x']+r['width']*.7,r['y']+20],[r['x']+r['width']*.7,r['y']+20])
   else:old.key(0x1b if finish=='escape' else 0x0d)
   await asyncio.sleep(.4)
  async def snap(label):
   out.setdefault('stagingChecks',[]).append({'label':label,'selection':await c('edit.selection.get',{'context':'staging'})})
   q=await state(label);q['fullplot']=fullplot();q['selection']=await c('edit.selection.get',{'context':'functionEditor'});q['visibleText']=js('document.body.innerText.slice(-2400)');q['path']=await c('anim.path.get',{'nodeId':pg});q['app']=await c('app.state.get',{})
   if True:
    import base64
    r=rect('functionEditor.plot');folder=ROOT/'source/review-c62b-r4/runtime';folder.mkdir(exist_ok=True)
    (folder/(str(n)+'-'+label.replace(' ','-')+'.png')).write_bytes(base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data']))
   return q
  async def undo(label):
   await c('edit.undo',{});await asyncio.sleep(.5);await snap(label)
  async def select(f):
   a=point(f);await drag(a,a)
  await openrot();await snap('initial')
  if n==1:
   await choose('functionEditor.channel','position');await choose('functionEditor.projection','x');await select(10);await snap('key10');await typed('frame',12);await snap('frame12')
  elif n in [2,3]:
   await select(10);a=point(10);b=point(20);await drag(a,[a[0]+(b[0]-a[0])/2,a[1]],0x10);await snap('drag15')
   if n==3:
    old.key(0x5a,0x11);await asyncio.sleep(.5);await snap('real undo');old.key(0x59,0x11);await asyncio.sleep(.5);await snap('real redo')
  elif n==4:
   await select(10);await snap('selected10');await c('anim.key.move',{'nodeId':pg,'fromFrame':10,'toFrame':14,'channels':['rotation']});await asyncio.sleep(.6);await snap('agent14')
  elif n==5:
   await choose('functionEditor.channel','position');await choose('functionEditor.projection','x')
   await c('window.panel.set',{'panelId':'properties','visible':True});await c('view.zoom.set',{'viewId':'cameraView','zoom':.25});await asyncio.sleep(.5)
   click('animationTools.motion');q=json.loads(js('''document.querySelector('[data-tt-id="cameraView.canvas"]').getAttribute("data-tt-value")'''))
   k=next(k for k in q['motionPoints'] if k['frame']==10 and k['kind']=='key');r=rect('cameraView.canvas');a=[r['x']+k['at'][0],r['y']+k['at'][1]];await drag(a,a)
   click('properties.motionPoint.frame');old.key(0x41,0x11);old.key(0x31);old.key(0x33);old.key(0x0d);await asyncio.sleep(.6);await snap('motion13')
  elif n in [6,7,8]:
   def screen_click(x,y):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
   D.click_screen=screen_click
   async def press(panel,ident):
    await c('window.panel.set',{'panelId':panel,'visible':True});await asyncio.sleep(.5);click('tab.'+panel+'.title');click(ident)
    out.setdefault('panelTabs',[]).append(js('''[...document.querySelectorAll('[role="tab"]')].map(e=>({id:e.dataset.ttId,selected:e.getAttribute('aria-selected'),group:e.closest('.dv-groupview')?.textContent.slice(0,150)}))'''))
   async def zoom(label,key=False):
    async def z():return {'editor':await c('anim.functionEditor.get',{}),'camera':await c('view.transform.get',{'viewId':'cameraView'}),'top':await c('view.transform.get',{'viewId':'topView'}),'timeline':await c('timeline.view.set',{})}
    b=await z()
    if key:old.key(0xBB,0x11)
    else:D.choose_menu(['View','Zoom In'])
    await asyncio.sleep(.5);out.setdefault('zooms',[]).append({'label':label,'before':b,'after':await z()})
   if n==6:
    await press('functionEditor','functionEditor.plot');await zoom('editor');await press('cameraView','cameraView.canvas');await zoom('camera')
   elif n==7:
    await press('cameraView','cameraView.canvas');await press('functionEditor','functionEditor.plot');await zoom('camera then editor');await press('topView','topView.canvas');await zoom('top');await press('functionEditor','functionEditor.plot');await zoom('top then editor')
   else:
    await c('timeline.view.set',{'zoomLevel':3})
    await press('timeline','timeline.tracks');await zoom('timeline');await press('cameraView','cameraView.canvas');await zoom('camera key',True)
  elif n==9:
   await select(10);a=point(10);await drag(a,[a[0],a[1]-20]);await snap('value drag')
   a=point(10);b=point(20);p=[(a[0]+b[0])/2,(a[1]+b[1])/2];await drag(p,p,0x12);await snap('alt add');await select(15);await snap('added key manually selected');old.key(0x2e);await asyncio.sleep(.5);await snap('delete')
   click('functionEditor.syncFrame');click('timeline.showAll');r=rect('timeline.ruler');a=[r['x']+19*16+8,r['y']+r['height']/2];await drag(a,a);await snap('sync20')
   click('animationTools.select');r=rect('cameraView.canvas');a=[r['right']-25,r['y']+25];await drag(a,a);await snap('empty select')
   await c('tool.active.set',{'toolId':'grabber'});out['panBefore']=await c('view.transform.get',{'viewId':'cameraView'});await drag(a,[a[0]-40,a[1]+30]);out['panAfter']=await c('view.transform.get',{'viewId':'cameraView'})
  else:raise RuntimeError('unknown step')
 except Exception as e:out['error']=str(e);out['trace']=traceback.format_exc()
 finally:
  try:button(False)
  except Exception:pass
  folder=ROOT/'reviews/evidence/M6-C6.2b-r4';folder.mkdir(parents=True,exist_ok=True);(folder/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved step',n,'error',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
