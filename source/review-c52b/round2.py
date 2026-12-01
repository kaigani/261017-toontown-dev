import asyncio, ctypes, json, sys, time
from pathlib import Path
import live
D=live.d
ROOT=live.ROOT
async def test(t,n):
 c=t.cmd
 out={'step':n,'checks':[]}
 await c('project.create',{'name':'R2','onUnsaved':'fail'})
 found=await c('doc.object.find',{'type':'element','name':'Drawing'})
 for it in found.get('items',found.get('matches',[])): await c('element.delete',{'elementIds':[it['id']]})
 els={}
 for name,typ in [('Peg-A','peg'),('Peg-B','peg'),('Bob','drawing'),('Alice','drawing')]:
  els[name]=(await c('element.create',{'type':typ,'name':name}))['elementIds'][0]
 for name,count in [('Bob',3),('Alice',2)]:
  for num in range(1,count+1): await c('element.drawing.create',{'elementId':els[name],'name':str(num),'exposeFrom':2*num-1,'exposeTo':2*num})
 await c('element.timing.set',{'elementIds':[els['Peg-B']],'duration':100})
 await c('element.parent.set',{'elementIds':[els['Bob']],'parentId':els['Peg-A']})
 await c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True})
 await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'drawingView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'drawingView','corners':'sides','docks':{'bottom':[{'tabs':['xsheet'],'current':'xsheet','size':(190 if n in (6,7) else 350)}]},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':['playStop']}}})
 await asyncio.sleep(1)
 t.cdp=D.Cdp(D.CDP_PORT);D.front()
 async def state(label):
  r={'label':label}
  for cmd,p in [('app.state.get',{}),('xsheet.exposures.get',{'elementIds':[els['Bob'],els['Alice']]}),('edit.history.get',{'limit':100}),('cell.selection.get',{}),('element.get',{'elementId':els['Bob']}),('element.get',{'elementId':els['Alice']})]: r[cmd+('Alice' if p.get('elementId')==els['Alice'] else '')]=await c(cmd,p)
  out['checks'].append(r);return r
 def pt(name,frame):
  return t.cdp.js("(()=>{let a=document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getBoundingClientRect(),b=document.querySelector('[data-tt-id=\"xsheet.grid\"]').getBoundingClientRect();return [a.x+20,b.y+%d]})()"%(json.dumps('xsheet.header.'+els[name]),(frame-1)*20+10))
 def move(p):
  h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));r=t.cdp.js('devicePixelRatio');D.u32.SetCursorPos(int(o.x+p[0]*r),int(o.y+p[1]*r))
 def click(p,right=False,double=False):
  move(p)
  if right:D._send_right(True);time.sleep(.05);D._send_right(False)
  else:
   for _ in range(2 if double else 1):D.e6._send_button(True);time.sleep(.02);D.e6._send_button(False);time.sleep(.05)
  time.sleep(.3)
 def rect(id):
  r=t.rect(id);assert r and r['reachable'],(id,r);return [r['x'],r['y']]
 def cell(name,f,**kw):click(pt(name,f),**kw)
 def drag(a,b,hold=.2):
  move(a);D.e6._send_button(True);time.sleep(.1);move([(a[0]+b[0])/2,(a[1]+b[1])/2]);time.sleep(.15);move(b);time.sleep(hold);D.e6._send_button(False);time.sleep(.5)
 def replace(value):live.key(0x24);live.key(0x23,0x10);live.key(0x08);live.text(value)
 async def menu(f,item):
  cell('Bob',f,right=True);await asyncio.sleep(.4);t.click('xsheet.cellMenu.xsheet.cell.'+item);await asyncio.sleep(.3)
 def ui():return t.cdp.js("({active:document.activeElement?.outerHTML,text:document.body.innerText.slice(-2200),inputs:[...document.querySelectorAll('input')].map(e=>({id:e.dataset.ttId,value:e.value,invalid:e.getAttribute('aria-invalid')})),titles:[...document.querySelectorAll('[role=tab]')].map(e=>e.textContent)})")
 try:
  await state('fixture');out['fixtureUI']=ui()
  if n==1:
   s=await c('app.state.get',{});out['state']=s
   sid=s.get('sceneId') or s.get('currentSceneId')
   if not sid:
    out['sceneSearch']=await c('doc.object.find',{'type':'scene'});sid=out['sceneSearch'].get('items',out['sceneSearch'].get('matches',[]))[0]['id']
   await c('storyline.scene.rename',{'sceneId':sid,'name':'RenamedScene'});await asyncio.sleep(.5);out['renamedUI']=ui();await state('renamed')
  if n==2:
   click(rect('xsheet.header.'+els['Alice']+'.label'),double=True);out['editor']=ui();replace('Alicia');live.key(0x0d);await asyncio.sleep(.5);await state('renamed')
   click(rect('xsheet.header.'+els['Bob']+'.label'));live.text('7');live.key(0x0d);await state('headerTyping');out['finalUI']=ui()
  if n==3:
   cell('Bob',5,double=True);replace('');live.key(0x0d);await asyncio.sleep(.5);out['refusal']=ui();await state('refused');live.text('2');live.key(0x0d);await asyncio.sleep(.5);await state('accepted')
  if n==4:
   drag(pt('Bob',1),pt('Bob',4));await state('range');await menu(2,'changeLabel');replace('3');live.key(0x0d);await asyncio.sleep(.5);await state('label3');await c('edit.undo',{});await state('undo');cell('Bob',6);live.key(0x26);live.key(0x26);live.text('1');live.key(0x0d);await asyncio.sleep(.5);await state('arrowsTyped')
  if n==5:
   drag(pt('Bob',5),pt('Bob',6));await menu(5,'extend');t.click('cellExtend.value');replace('2');t.click('cellExtend.submit');await asyncio.sleep(.5);out['refusal']=ui();await state('refused');t.click('cellExtend.value');replace('10');live.key(0x09);out['committed10']=ui();t.click('cellExtend.submit');await asyncio.sleep(2);out['afterConfirm']=ui();await state('accepted')
  if n in (6,7):
   def grid():return t.cdp.js("document.querySelector('[data-tt-id=\"xsheet.grid\"]').getBoundingClientRect().toJSON()")
   def scroll():return t.cdp.js("(()=>{let e=document.querySelector('[data-tt-id=\"xsheet.grid\"]');return {scroll:e.dataset.ttScroll,window:e.dataset.ttWindow,current:e.dataset.ttCurrent,preview:e.dataset.ttPreview}})()")
   g=grid();edge=[pt('Bob',1)[0],g['bottom']-2];out['grid']=g
   if n==6:
    move(pt('Bob',1));D.e6._send_button(True);time.sleep(.1);move(edge);time.sleep(2);out['heldScroll']=scroll();out['heldUI']=ui();D.e6._send_button(False);await asyncio.sleep(.5);await state('released');out['releasedScroll']=scroll()
   else:
    drag(pt('Bob',1),pt('Bob',2));await state('selected');move(pt('Bob',1));D.e6._send_button(True);time.sleep(.1);move(edge);time.sleep(2);out['heldScroll']=scroll();D.e6._send_button(False);await asyncio.sleep(.5);await state('moved');await c('edit.undo',{});await state('undo')
    # Wheel back to frame one using real input.
    move(edge)
    D._send_mouse(0x0800,120*100);time.sleep(.6)
    out['repeatStart']=scroll();drag(pt('Bob',1),pt('Bob',2));await state('repeatSelected');move(pt('Bob',1));D.e6._send_button(True);time.sleep(.1);move(edge);time.sleep(2);out['escapeHeldScroll']=scroll();live.key(0x1b);D.e6._send_button(False);await asyncio.sleep(.5);await state('escaped')
  if n==8:
   cell('Bob',2)
   for vk,label in [(0xdd,'sheetNext'),(0xdb,'sheetPrevious')]:live.key(vk);await state(label)
   await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.5);t.click('timeline.tracks');out['timelineFocus']=ui()
   for vk,mods,label in [(0xdd,[],'timelineNext'),(0xdb,[],'timelinePrevious'),(0xbe,[0x12,0x10],'explicitNext'),(0xbc,[0x12,0x10],'explicitPrevious')]:live.key(vk,*mods);await state(label)
   await c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.5);cell('Bob',2,double=True);live.text(']');out['editorBracket']=ui();await state('editorBracket');live.key(0x1b)
  if n==9:
   t.click('xsheet.elementList');await asyncio.sleep(.5)
   a=rect('xsheet.elementList.'+els['Bob']+'.name');b=rect('xsheet.elementList.'+els['Alice']+'.name')
   t.cdp.record();t.clear();move(a);D.e6._send_button(True);await asyncio.sleep(.3);out['pressed']=t.cdp.js("[...document.querySelectorAll('[data-tt-role=listitem]')].map(e=>({id:e.dataset.ttId,capture:e.hasPointerCapture(1)}))");await c('element.order.set',{'order':'xsheet','elementIds':[els['Alice'],els['Bob']]});await asyncio.sleep(.5);move(b);D.e6._send_button(False);await asyncio.sleep(.5);out['refusal']=ui();out['dragCommands']=[{'command':x.get('command'),'params':x.get('params')} for x in t.recorded()];await state('conflict')
   drag(rect('xsheet.elementList.'+els['Alice']+'.name'),rect('xsheet.elementList.'+els['Bob']+'.name'));await state('plainDrag')
  if n==10:
   t.cdp.js('window.__ttSheetDraws=[]');t.click('xsheet.thumbnails');await asyncio.sleep(3)
   def pixels():return t.cdp.js("(()=>{let g=document.querySelector('[data-tt-id=\"xsheet.grid\"]'),c=g.tagName==='CANVAS'?g:g.querySelector('canvas');if(!c)return {html:g.outerHTML.slice(0,500)};let a=c.getContext('2d').getImageData(0,0,80,52).data,h=2166136261,n=0;for(let v of a){h=Math.imul(h^v,16777619);if(v)n++}return {hash:h>>>0,nonzero:n,bytes:a.length,width:c.width,height:c.height,scroll:g.dataset.ttScroll,window:g.dataset.ttWindow}})()")
   out['beforePixels']=pixels();await state('thumbnailsBefore')
   pal=await c('doc.object.get',{'ref':'palette:"Default"','depth':-1});out['paletteRead']='Default palette inspected through doc.object.get; opaque black selected'
   def black(v):
    if isinstance(v,dict):
     if v.get('colourId') and '#000000FF' in json.dumps(v).upper():return v['colourId']
     for val in v.values():
      found=black(val)
      if found:return found
    if isinstance(v,list):
     for val in v:
      found=black(val)
      if found:return found
   colour=black(pal);assert colour,'black swatch not found'
   await c('colour.current.set',{'colourId':colour})
   out['stroke']=await c('draw.stroke.add',{'elementId':els['Bob'],'frame':1,'kind':'brush','points':[{'x':-100,'y':-100},{'x':0,'y':100},{'x':100,'y':-100}],'pen':{'tipShape':'round','minSize':100,'maxSize':100,'tipAngle':0}})
   out['content']=await c('draw.drawing.get',{'drawingId':out['stroke']['drawingId']});out['colourObject']=await c('doc.object.get',{'ref':out['content']['nodes'][0]['strokes'][0]['colourId'],'depth':-1});out['pixelSamples']=[]
   for _ in range(5):await asyncio.sleep(1);out['pixelSamples'].append(pixels())
   out['draws']=t.cdp.js('window.__ttSheetDraws');await state('thumbnailsAfter');await c('playback.loop.set',{'enabled':True});t.click('mainToolbar.playStop');out['startedState']=await c('playback.state.get',{});out['playback']=[]
   for _ in range(10):
    start=time.perf_counter();answer=await c('app.state.get',{});elapsed=time.perf_counter()-start
    out['playback'].append({'ms':round(elapsed*1000,2),'frame':answer['frame'],'playing':answer['playback'],'sheet':t.cdp.js("document.querySelector('[data-tt-id=\"xsheet.grid\"]').dataset.ttCurrent")});await asyncio.sleep(max(0,1-elapsed))
   t.click('mainToolbar.playStop');await asyncio.sleep(.5);out['stoppedState']=await c('playback.state.get',{});await state('stopped')
  out['finalUI']=ui()
 except Exception as ex:out['error']=str(ex);raise
 finally:
  dest=ROOT/'reviews/evidence/M5-C5.2b-r2/review';dest.mkdir(parents=True,exist_ok=True)
  (dest/f'step{n}.json').write_text(json.dumps(out,ensure_ascii=True,indent=2)+'\n',encoding='utf-8',newline='\n')
  print(json.dumps({'step':n,'error':out.get('error'),'file':str(dest/f'step{n}.json')}),flush=True)
live.test=test
if __name__=='__main__':asyncio.run(live.main(int(sys.argv[1])))
