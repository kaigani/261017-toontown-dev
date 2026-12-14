import asyncio,ctypes,json,sys,time,traceback
from pathlib import Path
import bootstrap as B
D=B.D;old=B.old;ROOT=B.ROOT
async def test(t,n):
 c=t.cmd;out={'step':n,'checks':[]}
 try:
  await c('project.create',{'name':'R2C','onUnsaved':'discard'})
  el=(await c('element.create',{'type':'drawing','name':'D'}))['elementIds'][0]
  await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':48})
  pg=(await c('element.create',{'type':'peg','name':'P'}))['elementIds'][0]
  await c('element.parent.set',{'elementIds':[el],'parentId':pg})
  cam=await c('anim.camera.create',{'name':'Live camera'});out['cameraCreate']=cam
  for f,v in [(1,0),(10,30),(20,10)]:await c('anim.function.key.add',{'nodeId':pg,'channel':'rotation','frame':f,'value':v})
  await c('anim.path.set',{'nodeId':pg,'points':[{'kind':'key','frame':1,'x':-2,'y':0,'z':0},{'kind':'key','frame':10,'x':2,'y':1,'z':2},{'kind':'control','frame':15,'x':3,'y':2,'z':1},{'kind':'key','frame':20,'x':4,'y':0,'z':3}]})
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
   click('functionEditor.'+i);old.key(0x41,0x11);old.text(str(v))
   if finish=='blur':
    r=rect('functionEditor.plot');await drag([r['x']+r['width']*.7,r['y']+20],[r['x']+r['width']*.7,r['y']+20])
   else:old.key(0x1b if finish=='escape' else 0x0d)
   await asyncio.sleep(.4)
  async def snap(label):
   q=await state(label);q['selection']=await c('edit.selection.get',{'context':'functionEditor'});q['visibleText']=js('document.body.innerText.slice(-2400)');q['path']=await c('anim.path.get',{'nodeId':pg});q['app']=await c('app.state.get',{});return q
  async def undo(label):
   await c('edit.undo',{});await asyncio.sleep(.5);await snap(label)
  async def select(f):
   a=point(f);await drag(a,a)
  if n==1:
   def screen_click(x,y):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
   D.click_screen=screen_click;D.choose_menu(['Window','Panels','Function Editor']);await asyncio.sleep(.7);await snap('P selected')
   rows=js("[...document.querySelectorAll('[data-tt-id^=\"timeline.row.\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent}))");out['rows']=rows
   click(next(x['id'] for x in rows if el in x['id']));await asyncio.sleep(.6);await snap('drawing selected')
  else:
   await openrot();await snap('initial')
   if n==2:
    await c('element.rename',{'elementId':pg,'name':'Renamed P'});await asyncio.sleep(.5);await snap('renamed');await choose('functionEditor.channel','position');await choose('functionEditor.channel','rotation');await snap('rotation picked')
   elif n==3:
    await choose('functionEditor.channel','position');await choose('functionEditor.channel','rotation');out['fullplot']=fullplot();await snap('picked rotation')
   elif n==4:
    cid=cam.get('cameraId') or cam.get('elementIds',[None])[0];await c('anim.camera.set',{'cameraId':cid,'fovMode':'static'});await c('edit.selection.set',{'context':'staging','ids':[cid]});await asyncio.sleep(.7);await choose('functionEditor.channel','rotation');out['staticCamera']=await c('anim.camera.get',{'cameraId':cid});out['staticChannels']=await c('anim.function.list',{'nodeId':cid});await snap('static camera');await c('anim.camera.set',{'cameraId':cid,'fovMode':'dynamic'});await asyncio.sleep(.6);await choose('functionEditor.channel','fov');await snap('dynamic camera')
   elif n==5:
    await choose('functionEditor.curveType','spline');await snap('type changed');await undo('undo type')
   elif n in [6,20]:
    if n==20:
     click('functionEditor.tool.pan');a=point(10);await drag([a[0]+40,a[1]+40],[a[0]+80,a[1]+60]);await snap('panned');click('functionEditor.tool.select')
    await select(10);await snap('selected10');p=fullplot();out['rulersBefore']=p['rulers'];u,v=p['rulers']['values'][:2];out['expected']=30-40*(v['value']-u['value'])/(v['y']-u['y']);out['tolerance']=abs((v['value']-u['value'])/(v['y']-u['y']));a=point(10);await drag(a,[a[0],a[1]-40]);await snap('dragged');await undo('undo drag')
   elif n==7:
    for mod in [None,0x10,0x11]:
     await select(10);await snap('before cancel '+str(mod));a=point(10);await drag(a,[a[0]+(30 if mod else 0),a[1]-(0 if mod else 20)],mod,True);await snap('cancel '+str(mod))
   elif n in [8,9]:
    out['evalBefore']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[15],'include':['animated']});a=point(10);b=point(20);r=rect('functionEditor.plot');p=fullplot();out['plotBefore']=p
    x=(a[0]+b[0])/2;y=(a[1]+b[1])/2;await drag([x,y],[x,y],0x12);await snap('added15')
    if n==9:
     a=point(15);await drag(a,a,0x12);await snap('removed15')
    await undo('undo action')
   elif n==10:
    a=point(10);z=point(20);dx=(z[0]-a[0])/10;await drag(a,[a[0]+4*dx,a[1]],0x11);await snap('duplicate14');a=point(14);z=point(20);await drag(a,[z[0],a[1]],0x11);await snap('occupied20')
   elif n==11:
    a=point(10);z=point(20);dx=(z[0]-a[0])/10;await drag(a,[a[0]+20*dx,a[1]],0x10);await snap('right19');a=point(19);await drag(a,[a[0]-30*dx,a[1]],0x10);await snap('left2')
   elif n in [12,13,14]:
    if n==13:
     await choose('functionEditor.curveType','spline');await select(10);await snap('plain zero-handle click');await choose('functionEditor.curveType','interpolation')
    await select(10);await choose('functionEditor.curveType','spline');await snap('spline selected')
    if n==12:
     await typed('rightLength',3);await snap('length typed');p=fullplot();out['handlePlot']=p;k=next(k for k in p['keys'] if k['frame']==10);r=rect('functionEditor.plot');a=[r['x']+k['right'][0],r['y']+k['right'][1]];await drag(a,[a[0]+15,a[1]-15]);await snap('handle dragged');await undo('undo handle');await undo('undo length')
    elif n==13:
     a=point(10);await drag(a,[a[0]+25,a[1]]);await snap('right first move');await undo('undo handle');a=point(10);await drag(a,[a[0],a[1]-20]);await snap('up first move')
    else:
     await typed('leftAngle',25);await snap('angle25');await typed('leftLength',4);await snap('length4');await choose('functionEditor.curveType','interpolation');await snap('disabled fields')
   elif n==15:
    await select(10)
    for value,finish in [(55,'enter'),(65,'blur'),(75,'escape')]:
     await typed('value',value,finish);await snap(str(value)+' '+finish)
    await undo('undo blur');await undo('undo enter')
   elif n==16:
    await select(10);await typed('frame',20);await snap('occupied frame');await typed('value','abc');await snap('invalid value');click('functionEditor.constant');await snap('constant after refusal');out['eval15']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[15],'include':['animated']})
   elif n==17:
    await select(10);click('functionEditor.constant');await snap('constant');out['constant15']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[15],'include':['animated']});click('functionEditor.constant');await snap('interpolated');out['interpolated15']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[15],'include':['animated']})
   elif n==18:
    click('functionEditor.syncFrame');await select(20);await snap('sync key20');r=rect('timeline.ruler');a=[r['x']+9*16+8,r['y']+r['height']/2];await drag(a,a);await snap('ruler10');click('functionEditor.syncFrame');await select(20);await snap('off key20')
   elif n==19:
    await c('anim.functionEditor.view.set',{'zoomX':0.5,'zoomY':0.5});await asyncio.sleep(.5)
    for ident in ['zoomX.in','zoomX.out','zoomY.in','zoomY.out','fit','grid','grid']:
     click('functionEditor.'+ident);out.setdefault('rulerPlots',[]).append({'action':ident,'plot':fullplot()});await snap(ident)
     if ident=='grid':
      import base64
      r=rect('functionEditor.plot');shot=t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data'];dest=ROOT/'source/review-c62b-r2/runtime'/('grid-on.png' if summary().get('grid',False) else 'grid-'+str(len(out['rulerPlots']))+'.png');dest.write_bytes(base64.b64decode(shot));out.setdefault('localCaptures',[]).append({'name':dest.name,'bytes':dest.stat().st_size})

   elif n==21:
    await c('timeline.currentFrame.set',{'frame':5});await c('anim.functionEditor.syncFrame.set',{'enabled':True});await asyncio.sleep(.4);await snap('frame5');click('functionEditor.addKey');await snap('added5');await select(5);click('functionEditor.deleteKey');await snap('deleted5')
   elif n==22:
    p=fullplot();r=rect('functionEditor.plot');out['beforeRect']=r;out['beforePlot']=p;a=point(10);move(a[0]+30,a[1]+15);await asyncio.sleep(.5);out['afterRect']=rect('functionEditor.plot');await snap('hover')
   elif n==23:
    await select(10)
    for ident in ['showPanel','showPanel','showToolbars','showToolbars']:
     click('functionEditor.'+ident);await snap(ident);a=point(10);await drag(a,[a[0],a[1]-5]);await snap('drag '+ident)
    await choose('functionEditor.panelSide','right');await snap('right side');a=point(10);await drag(a,[a[0],a[1]-5]);await snap('right drag')
   elif n in [24,25,26]:
    await choose('functionEditor.channel','position');await choose('functionEditor.projection','x');await snap('projectionX')
    if n==24:
     await select(10);await snap('projection key clicked')
     a=point(10);await drag(a,[a[0],a[1]-15]);await snap('X drag');await c('timeline.currentFrame.set',{'frame':10});await c('anim.functionEditor.syncFrame.set',{'enabled':True});await c('anim.functionEditor.syncFrame.set',{'enabled':False});await asyncio.sleep(.5);await typed('value',5);await snap('typedX5')
     for axis in ['x','y','z']:
      await choose('functionEditor.projection',axis);out.setdefault('axes',[]).append({'axis':axis,'plot':fullplot()})
    elif n==25:
     q=summary()['controls'][0];r=rect('functionEditor.plot');a=[r['x']+q['at'][0],r['y']+q['at'][1]];await drag(a,a);await snap('selected control');q=summary()['controls'][0];r=rect('functionEditor.plot');a=[r['x']+q['at'][0],r['y']+q['at'][1]];await drag(a,[a[0],a[1]-15]);await snap('control value');q=summary()['controls'][0];r=rect('functionEditor.plot');a=[r['x']+q['at'][0],r['y']+q['at'][1]];await drag(a,[a[0]+30,a[1]],0x10);await snap('control timing');click('functionEditor.lockInTime');await snap('locked')
    else:
     await c('prefs.set',{'values':{'staging.units.coordinate':'centimetres'}});await asyncio.sleep(.5);await select(10);await c('timeline.currentFrame.set',{'frame':10});await c('anim.functionEditor.syncFrame.set',{'enabled':True});await c('anim.functionEditor.syncFrame.set',{'enabled':False});await asyncio.sleep(.5);await snap('centimetres before');await typed('value',12.7);await snap('centimetres typed');await choose('functionEditor.channel','rotation');await select(10);await snap('rotation degrees')
   elif n==27:
    for action in ['add','remove']:
     a=point(10);move(*a);button(True);move(a[0],a[1]-20)
     if action=='add':await c('anim.function.key.add',{'nodeId':pg,'channel':'rotation','frame':5,'value':7})
     else:await c('anim.function.key.remove',{'nodeId':pg,'channel':'rotation','frames':[10]})
     await asyncio.sleep(.5);button(False);await asyncio.sleep(.5);await snap('concurrent '+action)
   elif n==28:
    out['projectInfo']=await c('project.info.get',{});await c('anim.functionEditor.view.set',{'zoomX':0.25});await asyncio.sleep(.5)
    await c('playback.loop.set',{'enabled':True});click('mainToolbar.playStop');out['during']=[]
    for _ in range(5):
     await asyncio.sleep(1);out['during'].append(summary())
    click('mainToolbar.playStop');await asyncio.sleep(.5);await snap('stopped');out['stoppedRulers']=fullplot()
 except Exception as e:out['error']=str(e);out['trace']=traceback.format_exc()
 finally:
  try:button(False)
  except Exception:pass
  folder=ROOT/'reviews/evidence/M6-C6.2b-r2c';folder.mkdir(parents=True,exist_ok=True);(folder/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved step',n,'error',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
