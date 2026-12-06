import asyncio,ctypes,json,sys,time,traceback
from pathlib import Path
import bootstrap as B
D=B.D;old=B.old;ROOT=B.ROOT
async def test(t,n):
 c=t.cmd;out={'step':n,'checks':[]}
 try:
  await c('project.create',{'name':'Live B','onUnsaved':'discard'})
  el=(await c('element.create',{'type':'drawing','name':'Live drawing'}))['elementIds'][0]
  await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':5})
  pg=(await c('element.create',{'type':'peg','name':'Live peg'}))['elementIds'][0]
  await c('element.parent.set',{'elementIds':[el],'parentId':pg})
  pg2=(await c('element.create',{'type':'peg','name':'Path peg'}))['elementIds'][0]
  await c('element.timing.set',{'elementIds':[pg,pg2],'start':1,'duration':48})
  await c('app.context.set',{'elementId':el,'frame':1})
  await c('draw.rectangle.add',{'from':{'x':-60,'y':-40},'to':{'x':60,'y':40},'layer':'new'})
  cam=await c('anim.camera.create',{'name':'Live camera'}) if n!=16 else None;out['cameraCreate']=cam
  for f,v in [(1,0),(10,30),(20,10)]:await c('anim.function.key.add',{'nodeId':pg,'channel':'rotation','frame':f,'value':v})
  await c('anim.path.set',{'nodeId':pg2,'points':[{'kind':'key','frame':1,'x':-2,'y':0,'z':0,'tension':0.2,'continuity':0.3,'bias':0.4},{'kind':'control','frame':5,'x':0,'y':2,'z':1},{'kind':'key','frame':10,'x':2,'y':1,'z':2},{'kind':'key','frame':20,'x':4,'y':0,'z':3}]})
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
  await c('window.panel.set',{'panelId':'functionEditor','visible':False})
  await c('edit.selection.set',{'context':'staging','ids':[el]})
  await c('view.active.set',{'viewId':'cameraView'})
  await asyncio.sleep(.5)
  def panel():return js("[...document.querySelectorAll('[data-tt-id^=\"motionRecording\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,value:e.value,checked:e.checked,disabled:e.disabled,rect:e.getBoundingClientRect().toJSON()}))")
  def screen_click(x,y):
   h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
  D.click_screen=screen_click
  if n==1:
   click('animationTools.record');await asyncio.sleep(.7);out['afterChoose']=panel();out['tool']=await c('anim.tool.get',{})
   out['panelControls']=js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/motionRecording|close/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,text:e.textContent}))")
   D.choose_menu(['Window','Panels','Motion Recording']);await asyncio.sleep(.7);out['afterWindowMenu']=panel();out['visibleText']=js('document.body.innerText.slice(-1500)');D.choose_menu(['Window','Panels','Motion Recording']);await asyncio.sleep(.4);out['afterClose']=panel();D.choose_menu(['Window','Panels','Motion Recording']);await asyncio.sleep(.5);out['reopened']=panel()
  elif n==2:
   click('animationTools.record');await c('window.panel.set',{'panelId':'motionRecording','visible':True});await asyncio.sleep(.6);out['defaults']=panel();out['agentDefaults']=await c('anim.record.options.get',{})
   for v in ['2','0','11']:
    click('motionRecording.captureSpeed');old.key(0x41,0x11);old.text(v);old.key(0x0d);await asyncio.sleep(.4);out['checks'].append({'typed':v,'agent':await c('anim.record.options.get',{}),'panel':panel(),'visibleText':js('document.body.innerText.slice(-1200)')})
   await c('anim.record.options.set',{'smoothness':10});await asyncio.sleep(.5);out['agent10']=panel()
  else:
   click('animationTools.record');await asyncio.sleep(.5);out['canvas']=js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))")

  if n==10:out['keymap']=await c('keymap.list',{})
  if 4<=n<=10:
   await c('anim.record.options.set',{'captureSpeed':1})
   async def recstate(label):
    out['checks'].append({'label':label,'evaluated':await c('anim.evaluate',{'nodeIds':[el],'frames':[1],'include':['animated']}),'keys':await c('anim.key.list',{'nodeId':el}),'app':await c('app.state.get',{}),'history':await c('edit.history.get',{'limit':3}),'exposures':await c('xsheet.exposures.get',{'elementIds':[el]})})
   await recstate('before')
   box=out['canvas']['furniture']['box'];r=rect('cameraView.canvas');a=[r['x']+(box[0]+box[2])/2,r['y']+(box[1]+box[3])/2]
   if n==9:a=[r['x']+box[2],r['y']+box[3]]
   move(*a);button(True);start=time.monotonic()
   for k in range(1,19):
    move(a[0]+k*2,a[1]+k*.4)
   if n==10:
    old.key(0xbe);out['afterFrameKey']=await c('app.state.get',{});old.key(0x52,0x10);out['afterToolKey']=await c('anim.tool.get',{});old.key(0x1b);out['afterEscape']=await c('app.state.get',{})
   if n==5:

    import base64
    (t.work/'held.png').write_bytes(base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png'})['result']['data']));out['heldCaptureRuntime']=str(t.work/'held.png')
    out['heldCanvas']=js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))");out['heldCanvas'].pop('metrics',None)
    out['heldApp']=await c('app.state.get',{})
   out['dragSeconds']=time.monotonic()-start
   button(False);await asyncio.sleep(.7);await recstate('released')
   if n==9:
    async def scales(label):
     out[label]=[await c('anim.function.get',{'nodeId':el,'channel':ch}) for ch in ['scale.x','scale.y','rotation']]
    await scales('cornerFunctions')
    for label,kind in [('side','side'),('rotate','rotate')]:
     await c('app.context.set',{'elementId':el,'frame':1});await asyncio.sleep(.3);cv=js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))");b=cv['furniture']['box'];r=rect('cameraView.canvas');a=[r['x']+b[2]+(8 if kind=='rotate' else 0),r['y']+(b[1]-8 if kind=='rotate' else (b[1]+b[3])/2)];move(*a);button(True);st=time.monotonic()
     for k in range(1,19):move(a[0]+k,a[1]+k*.5)
     out[label+'Held']=js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))");out[label+'Held'].pop('metrics',None);out[label+'Start']={'box':b,'point':a,'rect':r};out[label+'Seconds']=time.monotonic()-st;button(False);await asyncio.sleep(.5);await recstate(label);await scales(label+'Functions')
   if n==8:
    async def nextdrag(label):
     cv=js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))");b=cv['furniture']['box'];r=rect('cameraView.canvas');a=[r['x']+(b[0]+b[2])/2,r['y']+(b[1]+b[3])/2];move(*a);button(True);st=time.monotonic()
     for k in range(1,19):move(a[0]-k,a[1]+k)
     out.setdefault('extraDragSeconds',[]).append(time.monotonic()-st);button(False);await asyncio.sleep(.5);await recstate(label);out[label+'Path']=await c('anim.path.get',{'nodeId':el})
    out['firstPath']=await c('anim.path.get',{'nodeId':el});await nextdrag('append')
    r=rect('timeline.ruler');move(r['x']+19*16+8,r['y']+r['height']/2);button(True);button(False);await asyncio.sleep(.4);out['overwriteBefore']=await c('app.state.get',{});await nextdrag('overwrite')
   if n==7:
    old.key(0x5a,0x11);await asyncio.sleep(.4);await c('app.context.set',{'elementId':el,'frame':1});await c('window.panel.set',{'panelId':'motionRecording','visible':True});await asyncio.sleep(.4);click('motionRecording.autoExtend');out['offOption']=await c('anim.record.options.get',{})
    out['secondBefore']=js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))");out['secondBefore'].pop('metrics',None);out['secondSelection']=await c('edit.selection.get',{'context':'staging'});out['secondTool']=await c('anim.tool.get',{});out['secondHit']=js('document.elementFromPoint('+str(a[0])+','+str(a[1])+').outerHTML.slice(0,500)')
    box=out['secondBefore']['furniture']['box'];r=rect('cameraView.canvas');a=[r['x']+(box[0]+box[2])/2,r['y']+(box[1]+box[3])/2]
    move(*a);button(True);start2=time.monotonic()
    for k in range(1,19):move(a[0]+k*2,a[1]+k*.4)
    out['secondDragSeconds']=time.monotonic()-start2;button(False);await asyncio.sleep(.6);await recstate('off released')
   if n==6:

    old.key(0x5a,0x11);await asyncio.sleep(.5);await recstate('undo');old.key(0x59,0x11);await asyncio.sleep(.5);await recstate('redo')

  if n in [11,12,13]:
   await c('edit.selection.set',{'context':'staging','ids':[pg2]});await c('view.zoom.set',{'viewId':'cameraView','zoom':0.25});click('animationTools.motion');await asyncio.sleep(.5)
   def cv():return js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value'))")
   def pick(f):
    v=cv();k=next(p for p in v['motionPoints'] if (p.get('kind')=='control' if f==5 else p['frame']==f));r=rect('cameraView.canvas');move(r['x']+k['at'][0],r['y']+k['at'][1]);button(True);button(False);time.sleep(.35)
   async def ps(label):out['checks'].append({'label':label,'path':await c('anim.path.get',{'nodeId':pg2}),'history':await c('edit.history.get',{'limit':1}),'selection':await c('edit.selection.get',{'context':'functionEditor'})})
   await ps('before');pick(1);old.key(0x43,0x11);out['clipboard']=await c('edit.clipboard.get',{'includeData':True});pick(10);old.key(0x56,0x11);await asyncio.sleep(.4);await ps('pasted');old.key(0x5a,0x11);await asyncio.sleep(.4);await ps('undo')

  if n in [12,13]:
   pick(10);D.choose_menu(['Edit','Paste Special']);await asyncio.sleep(.5)
   def dialog():return js("[...document.querySelectorAll('[data-tt-id^=\"pointPaste\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,checked:e.checked,disabled:e.disabled}))")
   out['dialog']=dialog()
   for item in dialog():
    if item.get('checked') and item['id']!='pointPaste.x':click(item['id'])
   out['choices']=dialog();click('pointPaste.submit');await asyncio.sleep(.5);await ps('special X')
   if n==13:
    pick(20);D.choose_menu(['Edit','Paste Special Again']);await asyncio.sleep(.4);out['afterAgainDialog']=dialog();await ps('again')
   else:
    pick(5);old.key(0x43,0x11);pick(20);await ps('before cancel');D.choose_menu(['Edit','Paste Special']);await asyncio.sleep(.4);out['controlDialog']=dialog();click('pointPaste.cancel');await asyncio.sleep(.4);await ps('cancel')

  if n==14:
   for f,v in [(1,12),(10,42)]:await c('anim.function.key.add',{'nodeId':pg2,'channel':'rotation','frame':f,'value':v})
   await c('edit.selection.set',{'context':'staging','ids':[pg2]});await c('view.active.set',{'viewId':'cameraView'});click('animationTools.motion');await asyncio.sleep(.3)
   async def cs(label):out['checks'].append({'label':label,'keys':await c('anim.key.list',{'nodeId':pg2}),'history':await c('edit.history.get',{'limit':1}),'clipboard':await c('edit.clipboard.get',{'includeData':True})})
   def cutdialog():return js("[...document.querySelectorAll('[data-tt-id^=\"channelCut\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,checked:e.checked,disabled:e.disabled}))")
   await cs('before');D.choose_menu(['Edit','Cut Special']);await asyncio.sleep(.4);out['dialog']=cutdialog()
   for it in cutdialog():
    if it.get('checked') and it['id']!='channelCut.rotation':click(it['id'])
   click('channelCut.submit');await asyncio.sleep(.5);await cs('cut');old.key(0x5a,0x11);await asyncio.sleep(.4);await cs('undo')
   D.choose_menu(['Edit','Cut Special']);await asyncio.sleep(.3);click('channelCut.cancel');await cs('cancel')
   D.choose_menu(['Edit','Cut Special']);await asyncio.sleep(.3)
   for it in cutdialog():
    if it.get('checked'):click(it['id'])
   out['emptyDialog']=cutdialog();click('channelCut.cancel');await cs('empty cancelled')

  if n==15:
   await c('timeline.view.set',{'zoomLevel':6,'firstFrame':1});await asyncio.sleep(.4)
   def cell(node,f):
    tr=rect('timeline.tracks');rr=rect('timeline.row.'+node);return [tr['x']+(f-1)*16+8,rr['y']+rr['height']/2]
   async def tm(node,f,item=None):
    move(*cell(node,f));D.front();D.u32.mouse_event(8,0,0,0,0);D.front();D.u32.mouse_event(16,0,0,0,0);await asyncio.sleep(.4)
    items=js("[...document.querySelectorAll('[data-tt-id^=\"timeline.cellMenu\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,disabled:e.disabled}))")
    if item:click('timeline.cellMenu.timeline.cell.'+item);await asyncio.sleep(.4)
    return items
   async def ts(label):out['checks'].append({'label':label,'function':await c('anim.function.get',{'nodeId':pg,'channel':'rotation'}),'history':await c('edit.history.get',{'limit':1}),'clipboard':await c('edit.clipboard.get',{'includeData':True})})
   await ts('before');await c('cell.select',{'elementIds':[pg],'from':1,'to':10});out['rangeSelection']=await c('cell.selection.get',{});out['menu']=await tm(pg,1,'copyKeys');await ts('copied');await tm(pg,25,'pasteKeys');await ts('pasted');old.key(0x5a,0x11);await asyncio.sleep(.4);await ts('undo');await tm(pg,1,'cutKeys');await ts('cut');out['drawingMenu']=await tm(el,2);old.key(0x1b)

  if n==16:
   await c('window.panel.set',{'panelId':'properties','visible':True});await asyncio.sleep(.4);D.choose_menu(['Animation','Select Current Camera']);await asyncio.sleep(.5)
   async def cameras(label):out['checks'].append({'label':label,'elements':await c('element.list',{}),'selection':await c('edit.selection.get',{'context':'staging'}),'app':await c('app.state.get',{}),'history':await c('edit.history.get',{'limit':1}),'ui':js('document.body.innerText.slice(-2500)'),'timeline':js("[...document.querySelectorAll('[data-tt-id^=\"timeline.row.\"]')].map(e=>({id:e.dataset.ttId,selected:e.getAttribute('aria-selected'),class:e.className}))"),'cameraCanvas':js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value')).camera")})
   await cameras('selected');r=rect('cameraView.canvas');move(r['x']+30,r['y']+30);D.front();D.u32.mouse_event(8,0,0,0,0);D.u32.mouse_event(16,0,0,0,0);await asyncio.sleep(.3);out['menu']=js("[...document.querySelectorAll('[data-tt-id*=\"addCamera\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent}))");click(out['menu'][0]['id']);await asyncio.sleep(.5);await cameras('added');old.key(0x5a,0x11);await asyncio.sleep(.4);await cameras('undo')

  if n==17:
   await c('app.context.set',{'elementId':pg,'frame':1});await c('edit.selection.set',{'context':'staging','ids':[pg]});await c('anim.tool.set',{'tool':'select'});await c('anim.functionEditor.open',{'nodeId':pg,'channel':'rotation'})
   for panelId in ['properties','functionEditor','motionRecording']:await c('window.panel.set',{'panelId':panelId,'visible':True})
   await asyncio.sleep(.5);click('properties.page.element');click('functionEditor.header')
   def panels():
    import base64
    (t.work/('plot'+str(time.monotonic())+'.png')).write_bytes(base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png'})['result']['data']))
    return {'plot':summary(),'indicator':fullplot()['currentFrame'],'properties':js("[...document.querySelectorAll('[data-tt-id^=\"properties.\"]')].map(e=>({id:e.dataset.ttId,value:e.value,text:e.tagName==='INPUT'?'':e.textContent}))"),'record':panel()}
   await c('playback.loop.set',{'enabled':True});click('functionEditor.zoomX.out');click('functionEditor.zoomX.out');click('functionEditor.header');out['beforePlay']=panels();old.key(0x0d);await asyncio.sleep(1);out['playing1']=panels();await asyncio.sleep(1);out['playing2']=panels();await asyncio.sleep(3);old.key(0x0d,0x10);await asyncio.sleep(.8);out['stopped']=panels();out['stoppedApp']=await c('app.state.get',{});out['stoppedEditor']=await c('anim.functionEditor.get',{});out['stoppedEvaluate']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[out['stoppedApp']['frame']],'include':['animated']})
   import base64,io
   from PIL import Image,ImageChops
   agent=await c('inspect.screenshot',{'target':'cameraView'});out['agentCaptureMetadata']={k:v for k,v in agent.items() if k!='png'}
   (t.work/'agent.png').write_bytes(base64.b64decode(agent['png']));r=rect('cameraView.canvas');snap=t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data'];(t.work/'window.png').write_bytes(base64.b64decode(snap));a=Image.open(t.work/'agent.png').convert('RGBA');b=Image.open(t.work/'window.png').convert('RGBA');out['captureComparison']={'agentSize':a.size,'windowSize':b.size,'equal':a.size==b.size and ImageChops.difference(a,b).getbbox() is None}

  if n==3:
   import base64
   (t.work/'furniture.png').write_bytes(base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png'})['result']['data']));out['captureRuntime']=str(t.work/'furniture.png')
 except Exception as e:out['error']=str(e);out['trace']=traceback.format_exc()
 finally:
  try:button(False)
  except Exception:pass
  if 'canvas' in out:out['canvas'].pop('metrics',None)
  folder=ROOT/'reviews/evidence/M6-C6.2b-r1b';folder.mkdir(parents=True,exist_ok=True);(folder/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved step',n,'error',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
