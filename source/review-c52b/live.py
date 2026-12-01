import asyncio, contextlib, ctypes, importlib.util, json, os, sys, tempfile, time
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
 await c('project.create',{'name':'R1B','onUnsaved':'fail'})
 els={}
 for name,nums in [('Bob',3),('Alice',2)]:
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
  items=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"xsheet.cellMenu.\"]')].map(e=>({id:e.getAttribute('data-tt-id'),text:e.textContent,disabled:e.disabled}))")
  if item:t.click('xsheet.cellMenu.xsheet.cell.'+item); await asyncio.sleep(.5)
  return items
 await state('fixture')
 if n==1:
  result['geometry']=t.cdp.js("[...document.querySelectorAll('[data-tt-id=\"xsheet.grid\"]')].map(e=>({rect:e.getBoundingClientRect().toJSON()}))")
  result['menu']=await menu('Bob',3,'addExposure'); await state('add')
  await menu('Bob',3,'removeExposure'); await state('remove')
  mouse('Bob',1); key(0x10) if False else None
  # Shift click selects the complete range.
  i=d.INPUT(type=1);i.ki=d.KEYBDINPUT(0,0x2a,8,0,None);d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i));mouse('Bob',6);i.ki.dwFlags=10;d.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  await state('range'); await menu('Bob',3,'exposure1'); await state('ones')
 out=ROOT/'reviews/evidence/M5-C5.2b-r1b/review'/('step%d.json'%n);out.write_text(json.dumps(result,indent=2,ensure_ascii=True)+'\n',encoding='utf-8')
 print('Saved step',n,flush=True)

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
   session=await stack.enter_async_context(e.ClientSession(streams[0],streams[1]));await session.initialize();await asyncio.sleep(2)
   await test(d.Table(session,None,work,work),n)
 finally:e.stop(proc)
if __name__=='__main__': asyncio.run(main(int(sys.argv[1])))
