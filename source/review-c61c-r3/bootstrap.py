import asyncio, ctypes, importlib.util, json, sys, time, hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'source/review-c52b'))
import live as old
_mktemp=old.tempfile.mkdtemp
_runtime=ROOT/'source/review-c61c-r3/runtime';_runtime.mkdir(parents=True,exist_ok=True)
old.tempfile.mkdtemp=lambda **kw:_mktemp(dir=_runtime,**kw)
D=old.d
D.e6.dpi_aware()
sp=importlib.util.spec_from_file_location('measure',ROOT/'scripts/c61-top-measure.py');M=importlib.util.module_from_spec(sp);sp.loader.exec_module(M)
def safe_front():
 h=D.window_handle();D.u32.GetForegroundWindow.restype=D.wintypes.HWND
 if h and D.u32.GetForegroundWindow()==h:return h
 if not D.c42.ensure_foreground(h):raise RuntimeError('application foreground could not be verified; no test input sent')
 return h
D.front=safe_front
async def test(t,n):
 out={'step':n,'checks':[]};c=t.cmd
 try:
  if n in (81,):
   from menu import check
   out=await check(t,n,D,old);return
  run=M.e2e.Run(t.work)
  print('building fixture',flush=True)
  fixture=ROOT/'source/review-c61c/plan.animpkg'
  if fixture.exists() and n!=10:
   import shutil
   q=t.work/'plan.animpkg';shutil.copy2(fixture,q);await c('project.open',{'path':str(q),'onUnsaved':'discard'});first=None
  else:
   first=await M.build(t.s,run,n==10)
   if n!=10:
    import shutil
    q=t.work/'plan.animpkg';await c('project.saveAs',{'path':str(q),'onExists':'overwrite'});shutil.copy2(q,fixture)
  print('fixture ready',flush=True)
  await c('anim.display.allPegs.set',{'enabled':True});await c('view.active.set',{'viewId':'topView'})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'topView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
  await asyncio.sleep(3);t.cdp=D.Cdp(D.CDP_PORT);D.front()
  out['dpr']=t.cdp.js('devicePixelRatio')
  out['summary']={k:v for k,v in (await M.summary(t.s)).items() if k!='metrics'}
  out['display']=await c('anim.display.get',{})
  print('summary ready',flush=True)
  async def shot():
   import base64,io
   from PIL import Image
   q=await c('inspect.screenshot',{'target':'topView'})
   return Image.open(io.BytesIO(base64.b64decode(q.get('png') or q.get('data')))).convert('RGB')
  if n==1:await c('tool.active.set',{'toolId':'grabber'});await asyncio.sleep(.5)
  image0=await shot()
  out['captureBefore']={'size':list(image0.size),'hash':hashlib.sha256(image0.tobytes()).hexdigest()}
  def move(x,y):
   bounds=t.cdp.js('({w:innerWidth,h:innerHeight})')
   if not (0<=x<bounds['w'] and 0<=y<bounds['h']):raise RuntimeError('pointer target outside app client; input refused')
   h=D.front();p=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(p));q=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(q));x=int(p.x+x*out['dpr']);y=int(p.y+y*out['dpr'])
   for i in range(1,7):
    D.front();D.u32.SetCursorPos(round(q.x+(x-q.x)*i/6),round(q.y+(y-q.y)*i/6));time.sleep(.02)
  r=t.cdp.js("document.querySelector('[data-tt-id=\"topView.canvas\"]').getBoundingClientRect().toJSON()")
  out['panBefore']=await c('view.transform.get',{'viewId':'topView'})
  x=r['x']+r['width']*.6;y=r['y']+r['height']*.6
  def hold(vk,down):
   D.front();i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(vk,0),8 if down else 10,0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
  if n!=1:
   from scene_checks import check
   await check(t,n,D,old,c,out,move,hold);return
  t.cdp.js("window.reviewInput=[];for(let k of ['pointerdown','pointerup','pointermove','keydown','keyup'])window.addEventListener(k,e=>{window.reviewInput.push({type:e.type,key:e.key,code:e.code,x:e.clientX,y:e.clientY,target:e.target?.dataset?.ttId})},true)")
  move(x,y);D.front();D.e6._send_button(True);D.e6._send_button(False);await asyncio.sleep(.3)
  await asyncio.sleep(.8);out['toolHeld']=await c('tool.active.get',{});D.front();out['buttonDownInjected']=D.e6._send_button(True)
  for k in range(1,9):move(x+48*k/8,y+24*k/8)
  D.front();D.e6._send_button(False);await asyncio.sleep(2)
  out['lastGesture']=t.cdp.js("JSON.parse(document.querySelector('[data-tt-id=\"topView.canvas\"]').getAttribute('data-tt-value')).lastGesture")
  out['inputTrace']=t.cdp.js('window.reviewInput')
  out['panAfter']=await c('view.transform.get',{'viewId':'topView'})
  image1=await shot()
  out['captureAfter']={'size':list(image1.size),'hash':hashlib.sha256(image1.tobytes()).hexdigest()}
  out['afterSummary']={k:v for k,v in (await M.summary(t.s)).items() if k!='metrics'}
  from PIL import ImageChops
  a=image0.crop((100,100,image0.width-100,image0.height-100));b=image1.crop((148,124,image1.width-52,image1.height-76))
  out['translatedPixelDifference']=ImageChops.difference(a,b).getbbox()
 except Exception as ex:out['error']=str(ex)
 finally:
  p=ROOT/'reviews/evidence/M6-C6.1c-r3'/f'step{n}.json';p.write_text(json.dumps(out,ensure_ascii=True,indent=2)+'\n',encoding='utf-8',newline='\n');print('saved',n,out.get('error',''),flush=True)
def launch(app,user,discovery):
 p=M.measure42.launch(app,user,discovery,None);old.e.APP_PID['pid']=p.pid;return p
old.e.launch=launch
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
