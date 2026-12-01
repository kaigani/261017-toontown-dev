import base64, asyncio, contextlib, ctypes, importlib.util, json, os, sys, tempfile, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('d39',ROOT/'scripts/c43-d39-bindings.py'); d=importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
e=d.e2e

def key(vk,*mods):
 d.front()
 for v in (*mods,vk):
  i=d.INPUT(type=1); i.ki=d.KEYBDINPUT(0,d.u32.MapVirtualKeyW(v,0),8|(1 if v in (0x23,0x24,0x25,0x26,0x27,0x28) else 0),0,None); d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
 for v in reversed((*mods,vk)):
  i=d.INPUT(type=1); i.ki=d.KEYBDINPUT(0,d.u32.MapVirtualKeyW(v,0),10|(1 if v in (0x23,0x24,0x25,0x26,0x27,0x28) else 0),0,None); d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
 time.sleep(.15)
d.key=key

def text(s):
 for c in s:
  v=d.u32.VkKeyScanW(ord(c)); key(v&255,*([0x10] if v&256 else []))

async def test(t,n):
 c=t.cmd
 await c('project.open',{'path':sys.argv[2],'onUnsaved':'discard'}) if n==71 else await c('project.create',{'name':'R1B','onUnsaved':'fail'})
 els={}
 found=await c('doc.object.find',{'type':'element','name':'Drawing'})
 for it in ([] if n==71 else found.get('items',found.get('matches',[]))): await c('element.delete',{'elementIds':[it['id']]})
 for name,nums in [('Bob',3),('Alice',2)]:
  if n==71:
   found=await c('doc.object.find',{'type':'element','name':name});els[name]=found.get('items',found.get('matches',[]))[0]['id'];continue
  el=(await c('element.create',{'type':'drawing','name':name}))['elementIds'][0]; els[name]=el
  for num in range(1,nums+1): await c('element.drawing.create',{'elementId':el,'name':str(num),'exposeFrom':num*2-1,'exposeTo':num*2})
 await c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True})
 await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'drawingView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'drawingView','corners':'sides','docks':{'bottom':[{'tabs':['xsheet'],'current':'xsheet','size':350}]},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
 await asyncio.sleep(1)
 t.cdp=d.Cdp(d.CDP_PORT)
 d.front()
 # Increase the bottom dock using the actual splitter if present.
 ids=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].map(e=>e.getAttribute('data-tt-id')).filter(x=>/splitter/.test(x))")
 print('splitters',ids,flush=True)
 result={'step':n,'checks':[]}
 async def state(label):
  r={'label':label,'sheet':await c('xsheet.exposures.get',{'elementIds':list(els.values())}),'history':await c('edit.history.get',{'limit':100}),'selection':await c('cell.selection.get',{})}; result['checks'].append(r); return r
 def point(name,frame):
  return t.cdp.js("(()=>{let a=document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getBoundingClientRect(),b=document.querySelector('[data-tt-id=\"xsheet.grid\"]').getBoundingClientRect();return [a.x+20,b.y+%d]})()"%(json.dumps('xsheet.header.'+els[name]),(frame-1)*20+10))
 def mouse(name,frame,right=False):
  x,y=point(name,frame); h=d.front(); p=d.wintypes.POINT(0,0);d.u32.ClientToScreen(h,ctypes.byref(p)); ratio=t.cdp.js('devicePixelRatio'); (d.right_click_screen if right else d.click_screen)(p.x+x*ratio,p.y+y*ratio)
 async def menu(name,frame,item=None):
  mouse(name,frame,True); await asyncio.sleep(.5)
  items=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"xsheet.cellMenu.\"]')].map(e=>({id:e.getAttribute('data-tt-id'),text:e.textContent,disabled:e.disabled,ariaDisabled:e.getAttribute('aria-disabled')}))")
  if item:t.click('xsheet.cellMenu.xsheet.cell.'+item); await asyncio.sleep(.5)
  return items
 await state('fixture')
 def at_control(ident):
  r=t.rect(ident);return [r['x'],r['y']]
 def right_at(pt):
  h=d.front();o=d.wintypes.POINT(0,0);d.u32.ClientToScreen(h,ctypes.byref(o));ratio=t.cdp.js('devicePixelRatio');d.right_click_screen(o.x+pt[0]*ratio,o.y+pt[1]*ratio)
 def drag(a,b):
  d.front();d.e6.os_drag(e.APP_PID['pid'],[a,[(a[0]+b[0])/2,(a[1]+b[1])/2],b],.8,.2,{})
 async def lt(label):
  result[label]=await c('xsheet.lightTable.list',{});return result[label]
 if n==1:
  result['geometry']=t.cdp.js("[...document.querySelectorAll('[data-tt-id=\"xsheet.grid\"]')].map(e=>({rect:e.getBoundingClientRect().toJSON()}))")
  result['menu']=await menu('Bob',3,'addExposure'); await state('add')
  await menu('Bob',3,'removeExposure'); await state('remove')
  mouse('Bob',1); key(0x10) if False else None
  # Shift click selects the complete range.
  i=d.INPUT(type=1);i.ki=d.KEYBDINPUT(0,0x2a,8,0,None);d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i));mouse('Bob',6);i.ki.dwFlags=10;d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  await state('range'); await menu('Bob',3,'exposure1'); await state('ones')
 if n==2:
  await menu('Bob',3,'exposureN')
  result['defaultN']=t.cdp.js("document.querySelector('[data-tt-id=\"cellExposureN.value\"]').value")
  t.click('cellExposureN.value');key(0x24);key(0x23,0x10);text('4');t.click('cellExposureN.submit');await asyncio.sleep(.5);await state('set4')
  await c('edit.undo',{})
  mouse('Bob',5);await menu('Bob',5,'extend')
  result['defaultExtend']=t.cdp.js("document.querySelector('[data-tt-id=\"cellExtend.value\"]').value")
  t.click('cellExtend.value');key(0x24);key(0x23,0x10);text('10');t.click('cellExtend.submit');await asyncio.sleep(.5);await state('extended10')
  await menu('Bob',5,'exposureN');t.click('cellExposureN.cancel');await state('cancel')
 if n==3:
  await menu('Bob',2,'insertCells')
  result['fields']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"cellInsert\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,value:e.value,checked:e.checked,disabled:e.disabled,ariaDisabled:e.getAttribute('aria-disabled')}))")
  print(result['fields'],flush=True)
  t.click('cellInsert.count');key(0x24);key(0x23,0x10);text('2')
  t.click('cellInsert.all')
  result['namedAfterAll']=t.rect('cellInsert.named')
  t.click('cellInsert.submit');await asyncio.sleep(.5);await state('insert2all')
 if n==31:
  mouse('Bob',1)
  i=d.INPUT(type=1);i.ki=d.KEYBDINPUT(0,0x2a,8,0,None);d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i));mouse('Bob',6);i.ki.dwFlags=10;d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  await state('range');await menu('Bob',3,'cycle');t.click('cellCycle.value');key(0x24);key(0x23,0x10);text('3');t.click('cellCycle.submit');await asyncio.sleep(.5);await state('cycle3')
 if n==4:
  result['emptyMenu']=await menu('Bob',8);key(0x1b)
  mouse('Bob',1)
  i=d.INPUT(type=1);i.ki=d.KEYBDINPUT(0,0x2a,8,0,None);d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i));mouse('Bob',2);i.ki.dwFlags=10;d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  await menu('Bob',1,'copy');await menu('Bob',8,'pasteNewDrawings');await state('pasteNew')
  result['bobBank']=await c('element.drawing.list',{'elementId':els['Bob']})
  mouse('Alice',7);await menu('Alice',7,'paste');await state('pasteAlice');result['aliceBank']=await c('element.drawing.list',{'elementId':els['Alice']})
 if n==5:
  result['blankMenu']=await menu('Bob',9);key(0x1b)
  result['drawingMenu']=await menu('Bob',1,'lock');await state('locked')
  result['element']=await c('element.get',{'elementId':els['Bob']})
  result['bank']=await c('element.drawing.list',{'elementId':els['Bob']})
  result['indicators']=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/lock/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,text:e.textContent,title:e.title}))")
  key(0x1b);shot=t.cdp.call('Page.captureScreenshot',{});path=t.work/'lock.png';path.write_bytes(base64.b64decode(shot['result']['data']));print('LOCK_SHOT',str(path),flush=True)
  await menu('Bob',1,'clearDrawing');await asyncio.sleep(.5);await state('clearLocked')
  result['refusal']=t.cdp.js("document.body.innerText.slice(-2500)")
 if n in (6,7):
  t.click('xsheet.lightTablePanel');await asyncio.sleep(.5)
  mouse('Bob',1);await menu('Bob',1,'lightTable');await lt('sentBob')
  mouse('Alice',3);drag(point('Alice',3),at_control('xsheet.lightTable'));await asyncio.sleep(.5);await lt('draggedAlice')
  result['controls']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"xsheet.lightTable.\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,tag:e.tagName}))")
  if n==6:
   mouse('Bob',1);await menu('Bob',1,'renameDrawing');result['dialogFields']=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/Rename/.test(e.dataset.ttId)).map(e=>e.dataset.ttId)")
   t.click('cellRenameDrawing.value');key(0x24);key(0x23,0x10);text('Renamed');t.click('cellRenameDrawing.submit');await asyncio.sleep(.5);await lt('renamed')
   items=(await c('xsheet.lightTable.list',{}))['items'];item=next(x for x in items if x['elementId']==els['Bob']);right_at(at_control('xsheet.lightTable.'+item['itemId']+'.label'));await asyncio.sleep(.3);t.click('xsheet.lightTableItemMenu.xsheet.lightTable.item.delete');await lt('removed');result['bankAfterRemove']=await c('element.drawing.list',{'elementId':els['Bob']})
  else:
   items=(await c('xsheet.lightTable.list',{}))['items'];first=items[0]['itemId'];second=items[1]['itemId']
   t.click('xsheet.lightTable.'+first+'.placement');t.click('xsheet.lightTable.'+second+'.placement');t.click('xsheet.lightTable.'+second+'.placement');await lt('under')
   drag(at_control('xsheet.lightTable.'+first+'.label'),at_control('xsheet.lightTable.'+second+'.label'));await asyncio.sleep(.5);await lt('reordered')
   await c('project.saveAs',{'path':str(t.work/'Saved.animpkg'),'onExists':'overwrite'});result['savedPath']=str(t.work/'Saved.animpkg')
 if n==71:
  t.click('xsheet.lightTablePanel') if not t.rect('xsheet.lightTable') else None
  await lt('reopened')
  for action in ('hideAll','showAll','deleteAll'):
   r=t.cdp.js("document.querySelector('[data-tt-id=\"xsheet.lightTable\"]').getBoundingClientRect().toJSON()")
   right_at([r['x']+r['width']/2,r['bottom']-20]);await asyncio.sleep(.3);t.click('xsheet.lightTablePanelMenu.xsheet.lightTable.'+action);await asyncio.sleep(.3);await lt(action)
 if n==8:
  t.click('xsheet.elementList');await asyncio.sleep(.5);t.click('xsheet.elementList.'+els['Bob']+'.name');await state('listSelect')
  t.click('xsheet.elementList.'+els['Bob']+'.visible');await state('hidden');result['hiddenHeaders']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"xsheet.header.\"]')].map(e=>e.textContent)")
  result['elementHidden']=await c('element.get',{'elementId':els['Bob']})
  t.click('xsheet.elementList.'+els['Bob']+'.visible')
  drag(at_control('xsheet.elementList.'+els['Alice']+'.name'),at_control('xsheet.elementList.'+els['Bob']+'.name'));await asyncio.sleep(.5);await state('reordered')
 if n==9:
  mouse('Bob',1);await c('window.panel.set',{'panelId':'cells','visible':True,'focus':True});await asyncio.sleep(.5)
  result['cellFields']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"cells.\"]')].map(e=>({id:e.dataset.ttId,value:e.value,text:e.textContent}))")
  r=t.cdp.js("document.querySelector('[data-tt-id=\"cells.slider\"]').getBoundingClientRect().toJSON()")
  d.front();o=d.wintypes.POINT(0,0);d.u32.ClientToScreen(d.window_handle(),ctypes.byref(o));ratio=t.cdp.js('devicePixelRatio')
  d.u32.SetCursorPos(int(o.x+(r['x']+8)*ratio),int(o.y+(r['y']+r['height']/2)*ratio));d.e6._send_button(True)
  for f in (.3,.8,.5,1):d.u32.SetCursorPos(int(o.x+(r['x']+8+(r['width']-16)*f)*ratio),int(o.y+(r['y']+r['height']/2)*ratio));time.sleep(.15)
  await state('sliderHeld');d.e6._send_button(False);await asyncio.sleep(.5);await state('sliderReleased')
  t.click('cells.drawing');key(0x24);key(0x23,0x10);text('2');key(0x0d);await asyncio.sleep(.5);await state('typed2')
  await c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});await asyncio.sleep(.5)
  t.click('properties.page.element');await asyncio.sleep(.5)
  result['elementProperties']=await c('element.get',{'elementId':els['Bob']})
  result['propertyTabs']=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/properties.*(tab|element)/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,text:e.textContent,disabled:e.disabled,title:e.title,tag:e.tagName,role:e.getAttribute('data-tt-role')}))")
  print(result['propertyTabs'],flush=True)
 if n==10:
  await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await c('app.context.set',{'elementId':els['Bob'],'frame':3});await asyncio.sleep(.5)
  result['tracks']=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/timeline.*(track|row)/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,rect:e.getBoundingClientRect().toJSON()}))")
  for menuId,dialog,value in [('exposureN','cellExposureN','4'),('cycle','cellCycle','3')]:
   pt=t.cdp.js("(()=>{let a=document.querySelector('[data-tt-id=\"timeline.tracks\"]').getBoundingClientRect(),r=document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getBoundingClientRect();return [a.x+40,r.y+16]})()"%json.dumps('timeline.row.'+els['Bob']))
   right_at(pt);await asyncio.sleep(.5);t.click('timeline.cellMenu.timeline.cell.'+menuId);await asyncio.sleep(.3)
   result[dialog]=t.cdp.js("[...document.querySelectorAll('[data-tt-id^='+JSON.stringify(%s)+']')].map(e=>({id:e.dataset.ttId,text:e.textContent,value:e.value}))"%json.dumps(dialog))
   t.click(dialog+'.value');key(0x24);key(0x23,0x10);text(value);t.click(dialog+'.submit');await asyncio.sleep(.5);await state(dialog)
 out=ROOT/'reviews/evidence/M5-C5.2b-r1b/review'/('step%d.json'%n);out.write_text(json.dumps(result,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline=chr(10))
 print('Saved step',n,flush=True)
 if n==7:d.choose_menu(['File','Quit']);await asyncio.sleep(1)

async def main(n):
 work=Path(tempfile.mkdtemp(prefix='c52b-r1b-')); user=work/'user';(user/'Settings').mkdir(parents=True)
 seed={'agent.policy.defaults':{'policy':'autonomous','maxJobs':2,'maxBatchSteps':1000,'maxInlineImagePx':2048,'maxInlineBytes':52428800,'askInApp':True,'letAgentMoveView':True,'highlightAgentChanges':True}}
 (user/'Settings/preferences.json').write_text(json.dumps({'format':'toontown-settings','kind':'preferences','formatVersion':'1.0','data':seed}))
 os.environ['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--remote-debugging-port=9237';os.environ['WEBVIEW2_USER_DATA_FOLDER']=str(work/'webview')
 proc=e.launch(str(ROOT/'target/release/toontown.exe'),user,work/'discovery.json')
 try:
  disc=e.wait_discovery(work/'discovery.json',proc)
  async with contextlib.AsyncExitStack() as stack:
   client=await stack.enter_async_context(e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+disc['token']},timeout=60))
   streams=await stack.enter_async_context(e.streamable_http_client(disc['endpoint'],http_client=client))
   from mcp import types
   async def roots(ctx):
    paths=[work]+([Path(sys.argv[2]).parent] if len(sys.argv)>2 else [])
    return types.ListRootsResult(roots=[types.Root(uri=p.resolve().as_uri(),name='review') for p in paths])
   session=await stack.enter_async_context(e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await session.initialize();await asyncio.sleep(2)
   await test(d.Table(session,None,work,work),n)
 finally:e.stop(proc)
if __name__=='__main__': asyncio.run(main(int(sys.argv[1])))
