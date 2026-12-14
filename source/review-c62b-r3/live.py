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
   click('functionEditor.'+i);old.key(0x41,0x11);[old.key(0xBE if ch=='.' else 0xBD if ch=='-' else ord(ch)) for ch in str(v)]
   if finish=='blur':
    r=rect('functionEditor.plot');await drag([r['x']+r['width']*.7,r['y']+20],[r['x']+r['width']*.7,r['y']+20])
   else:old.key(0x1b if finish=='escape' else 0x0d)
   await asyncio.sleep(.4)
  async def snap(label):
   q=await state(label);q['selection']=await c('edit.selection.get',{'context':'functionEditor'});q['visibleText']=js('document.body.innerText.slice(-2400)');q['path']=await c('anim.path.get',{'nodeId':pg});q['app']=await c('app.state.get',{})
   if n==5:
    import base64
    r=rect('functionEditor.plot');folder=ROOT/'source/review-c62b-r3/runtime';folder.mkdir(exist_ok=True)
    (folder/(label.replace(' ','-')+'.png')).write_bytes(base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png','clip':{'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}})['result']['data']))
   return q
  async def undo(label):
   await c('edit.undo',{});await asyncio.sleep(.5);await snap(label)
  async def select(f):
   a=point(f);await drag(a,a)
  await openrot();await snap('initial')
  if n==1:
   r=rect('cameraView.canvas');a=[r['right']-30,r['y']+30];await drag(a,a);await snap('empty camera click')
   await c('edit.selection.set',{'context':'staging','ids':[pg]});await asyncio.sleep(.5);await snap('P reselected')
  elif n==2:
   await choose('functionEditor.channel','rotation');await snap('picker')
  elif n==3:
   cid=cam.get('cameraId') or cam.get('elementIds',[None])[0]
   await c('anim.camera.set',{'cameraId':cid,'fovMode':'static'});await c('edit.selection.set',{'context':'staging','ids':[cid]});await asyncio.sleep(.6);await snap('static')
   out['staticOptions']=js('[...document.querySelector(\'[data-tt-id="functionEditor.channel"]\').options].map(e=>e.textContent)')
   await c('anim.camera.set',{'cameraId':cid,'fovMode':'dynamic'});await asyncio.sleep(.6)
   out['dynamicOptions']=js('[...document.querySelector(\'[data-tt-id="functionEditor.channel"]\').options].map(e=>e.textContent)')
   await choose('functionEditor.channel','fov');await snap('FOV picked')
   await c('anim.camera.set',{'cameraId':cid,'fovMode':'static'});await asyncio.sleep(.6);await snap('static again')
  elif n==4:
   await choose('functionEditor.curveType','spline');await select(10);await snap('zero handle click')
  elif n==5:
   click('functionEditor.syncFrame');await snap('sync on');await select(20);await snap('key20')
   r=rect('timeline.ruler');a=[r['x']+9*16+8,r['y']+r['height']/2];await drag(a,a);await snap('ruler10')
   click('functionEditor.syncFrame');await snap('sync off');await select(20);await snap('key20 again')
  elif n in [6,7]:
   await choose('functionEditor.channel','position');await choose('functionEditor.projection','x')
   if n==6:
    await select(10);await snap('key10');await typed('value',5);await snap('value5');await typed('frame',12);await snap('frame12')
   else:
    q=summary()['controls'][0];r=rect('functionEditor.plot');a=[r['x']+q['at'][0],r['y']+q['at'][1]];await drag(a,a);await snap('control selected')
    click('functionEditor.deleteKey');await snap('control deleted');await undo('undo deletion')
  elif n==8:
   out['channelOptions']=js('[...document.querySelector(\'[data-tt-id="functionEditor.channel"]\').options].map(e=>({value:e.value,text:e.textContent}))')
   await choose('functionEditor.channel','pivot.x');await choose('functionEditor.pivotProjection','pivot.x');await snap('pivot X')
   out['pivotBefore']={ch:await c('anim.function.get',{'nodeId':pg,'channel':ch}) for ch in ['pivot.x','pivot.y']}
   p=fullplot();out['rulersBefore']=p['rulers'];u,v=p['rulers']['values'][:2];out['expectedDelta']=-20*(v['value']-u['value'])/(v['y']-u['y'])
   a=point(10);await drag(a,[a[0],a[1]-20]);await snap('pivot dragged')
   out['pivotAfter']={ch:await c('anim.function.get',{'nodeId':pg,'channel':ch}) for ch in ['pivot.x','pivot.y']}
   await choose('functionEditor.pivotProjection','pivot.y');await snap('pivot Y')
  elif n==9:
   r=rect('functionEditor.plot');out['beforeWheel']=summary();x=r['width']*.6;y=r['height']*.55
   def under(p):return [p['frames'][0]+x/r['width']*(p['frames'][1]-p['frames'][0]),p['values'][1]-y/r['height']*(p['values'][1]-p['values'][0])]
   out['underBefore']=under(summary());move(r['x']+x,r['y']+y);D.front();D.u32.mouse_event(0x0800,0,0,ctypes.c_uint(-120).value,0);await asyncio.sleep(.6)
   out['afterWheel']=summary();out['underAfter']=under(summary());await snap('wheel')
   hold(0x10,True);D.front();D.u32.mouse_event(0x0800,0,0,120,0);hold(0x10,False);await asyncio.sleep(.6);out['afterShiftWheel']=summary();await snap('shift wheel')
   p=summary();out['expectedDrag']=30+20*(p['values'][1]-p['values'][0])/r['height']
   a=point(10);await drag(a,[a[0],a[1]-20]);await snap('post wheel drag')
  elif n==10:
   def screen_click(x,y):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
   D.click_screen=screen_click
   r=rect('functionEditor.plot');a=[r['x']+r['width']*.7,r['y']+30];await drag(a,a)
   out['cameraBefore']=await c('view.transform.get',{'viewId':'cameraView'});out['plotBefore']=fullplot()
   D.choose_menu(['View','Zoom In']);await asyncio.sleep(.6);out['cameraAfter']=await c('view.transform.get',{'viewId':'cameraView'});out['plotAfter']=fullplot();await snap('editor menu zoom')
   D.choose_menu(['View','Reset View']);await asyncio.sleep(.6);out['plotReset']=fullplot();await snap('reset')
   r=rect('cameraView.canvas');a=[r['x']+r['width']/2,r['y']+r['height']/2];out['cameraClick']={'rect':r,'hit':js('document.elementFromPoint('+str(a[0])+','+str(a[1])+')?.outerHTML.slice(0,600)')};await drag(a,a);out['focusAfterCamera']=js('document.activeElement?.outerHTML.slice(0,600)');D.choose_menu(['View','Zoom In']);await asyncio.sleep(.6);out['cameraFinal']=await c('view.transform.get',{'viewId':'cameraView'});out['plotFinal']=fullplot();await snap('camera menu zoom')
  elif n in [11,12,13,14,15]:
   if n==15:
    await select(10);p=fullplot();out['dragRulers']=p['rulers'];a=point(10);await drag(a,[a[0],a[1]-20]);await snap('value drag');await undo('value undo')
    a=point(10);b=point(20);out['addExpected']=await c('anim.evaluate',{'nodeIds':[pg],'frames':[15],'include':['animated']});x=(a[0]+b[0])/2;y=(a[1]+b[1])/2;await drag([x,y],[x,y],0x12);await snap('alt add');await undo('add undo')
    a=point(10);b=point(20);await drag(a,[b[0]+100,a[1]],0x10);await snap('timing19');await undo('timing undo')
    a=point(10);await drag(a,[a[0],a[1]-20],cancel=True);await snap('escape cancelled');await typed('value',42);await snap('typed42')
   await c('window.panel.set',{'panelId':'functionEditor','visible':False});await c('window.panel.set',{'panelId':'properties','visible':True})
   await c('edit.selection.set',{'context':'staging','ids':[pg]});await c('view.zoom.set',{'viewId':'cameraView','zoom':0.25});await asyncio.sleep(.5)
   def canvas():return json.loads(js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute('data-tt-value')"))
   def mp(f=None,control=False,node=None):
    qs=canvas()['motionPoints'];q=next(q for q in qs if (q['kind']=='control' if control else q['frame']==f) and (not node or q.get('nodeId')==node));r=rect('cameraView.canvas');return [r['x']+q['at'][0],r['y']+q['at'][1]]
   async def ms(label):
    await asyncio.sleep(.4);out.setdefault('motionChecks',[]).append({'label':label,'focus':js('document.activeElement?.outerHTML.slice(0,300)'),'cellSelection':await c('cell.selection.get',{}),'timeline':await c('timeline.rows.list',{'from':1,'to':48}),'cell':js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>e.dataset.ttId.startsWith('timeline') && e.hasAttribute('data-tt-value')).map(e=>({id:e.dataset.ttId,value:e.getAttribute('data-tt-value')}))"),'selection':await c('edit.selection.get',{'context':'functionEditor'}),'P':await c('anim.path.get',{'nodeId':pg}),'Q':await c('anim.path.get',{'nodeId':qg}),'history':await c('edit.history.get',{'limit':1000}),'app':await c('app.state.get',{}),'canvas':canvas(),'fields':js("[...document.querySelectorAll('[data-tt-id^=\"properties.motionPoint\"]')].map(e=>({id:e.dataset.ttId,text:e.children.length?'':e.textContent,value:e.value}))")})
   click('animationTools.motion');await ms('motion initial')
   if n==11:
    a=mp(1);await drag(a,a);a=mp(10);await drag(a,a,0x10);await ms('two selected')
    i='properties.motionPoint.tension';js('document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+').scrollIntoView({block:"center"})');await asyncio.sleep(.3);r=rect(i);await drag([r['x']+r['width']*.5,r['y']+r['height']/2],[r['x']+r['width']*.8,r['y']+r['height']/2]);await ms('tension changed');a=mp(10);await drag(a,a,0x10);await ms('10 toggled off')
   elif n==12:
    a=mp(control=True);await drag(a,a);a=mp(10);await drag(a,a,0x10);await ms('control and key');old.key(0x2e);await ms('deleted');out['elements']=await c('element.list',{});await c('edit.undo',{});await ms('undo')
   elif n==13:
    await c('anim.display.frameMarkers.set',{'enabled':False});await c('anim.node.pathDisplay.set',{'nodeIds':[qg],'visible':True});await asyncio.sleep(.5)
    a=mp(10);await drag(a,a);await ms('P selected')
    out['allPoints']=canvas()['motionPoints'];a=mp(20,node=qg);out['Qhit']={'point':a,'hit':js('document.elementFromPoint('+str(a[0])+','+str(a[1])+')?.outerHTML.slice(0,300)')};await drag(a,a,0x10);out['Qgesture']=canvas().get('gesture');await ms('Q extend');old.key(0x2e);await ms('Q deleted')
   elif n==14:
    out['timelineButtons']=js("[...document.querySelectorAll('[data-tt-id^=\"timeline.\"]')].filter(e=>e.tagName==='BUTTON').map(e=>e.dataset.ttId)")
    click('timeline.showAll');click('animationTools.record');click('timeline.showAll');await ms('before record')
    r=rect('cameraView.canvas');a=[r['x']+r['width']*.5-80,r['y']+r['height']*.5];move(*a);button(True);move(a[0]+15,a[1]+10);await ms('held before keys')
    old.key(0x27);old.key(0x28);old.key(0x5a,0x11);await ms('held after keys');move(a[0]+30,a[1]+20);button(False);await ms('released')
   else:
    a=mp(10);await drag(a,a);await ms('plain selected');a=mp(10);await drag(a,[a[0]+30,a[1]+20]);await ms('point dragged');await c('edit.undo',{});await ms('point undo')
  else:raise RuntimeError('unknown step')
 except Exception as e:out['error']=str(e);out['trace']=traceback.format_exc()
 finally:
  try:button(False)
  except Exception:pass
  folder=ROOT/'reviews/evidence/M6-C6.2b-r3';folder.mkdir(parents=True,exist_ok=True);(folder/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n');print('Saved step',n,'error',out.get('error'),flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
