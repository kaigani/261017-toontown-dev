import ctypes,importlib.util,json,os,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
core,scene=sys.argv[1:3]
mask=0xffff if core=='pcores' else 0xffff0000
k=ctypes.windll.kernel32;k.GetCurrentProcess.restype=ctypes.c_void_p;k.SetProcessAffinityMask.argtypes=[ctypes.c_void_p,ctypes.c_size_t];k.SetProcessAffinityMask.restype=ctypes.c_bool
if not k.SetProcessAffinityMask(k.GetCurrentProcess(),ctypes.c_size_t(mask)):raise RuntimeError('affinity could not be set')
os.environ['TT_CORES']=core
sp=importlib.util.spec_from_file_location('measure',ROOT/'scripts/c61-top-measure.py');m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m)
# Keep builder measurement logic; tighten only the local physical-input adapters.
import time
D=m.d39
def front():
 h=D.window_handle();D.u32.GetForegroundWindow.restype=D.wintypes.HWND
 if not h:raise RuntimeError('no application window')
 if D.u32.GetForegroundWindow()!=h and not D.c42.ensure_foreground(h):raise RuntimeError('foreground check refused input')
 return h
D.front=front
def key(vk,*mods):
 for down,keys in ((True,(*mods,vk)),(False,tuple(reversed((*mods,vk))))):
  for v in keys:
   front();i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(v,0),(8 if down else 10)|(1 if v in D.EXTENDED_VK else 0),0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
D.key=key
def drag(pid,pts,seconds,hold_s,times):
 h=front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o))
 def move(x,y,duration):
  q=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(q))
  for i in range(1,7):front();D.u32.SetCursorPos(round(q.x+(o.x+x-q.x)*i/6),round(q.y+(o.y+y-q.y)*i/6));time.sleep(duration/6)
 move(*pts[0],.12);front();D.e6._send_button(True);times['press']=time.monotonic()
 for p in pts[1:]:move(*p,seconds/max(1,len(pts)-1))
 time.sleep(hold_s);front();times['release']=time.monotonic();D.e6._send_button(False)
D.e6.os_drag=drag
m.e6.os_drag=drag
base=ROOT/'source/review-c61c-r2/runtime';base.mkdir(exist_ok=True)
_orig=tempfile.mkdtemp
def local_temp(*a,**kw):
 if len(a)<3:kw.setdefault('dir',base)
 return _orig(*a,**kw)
tempfile.mkdtemp=local_temp
with tempfile.TemporaryDirectory(dir=base) as tmp:
 out=Path(tmp)/'receipt';sys.argv=['measure',str(ROOT/'target/release/toontown.exe'),str(out),'--bounds','workstation','--drags','20','--input','os','--scene',scene]
 result=m.main();q=json.loads(out.with_name('receipt-'+core).joinpath('measurements.json').read_text());r=q['record'];d=r.get('drags',{})
 summary={'cores':core,'logicalProcessors':'0-15' if core=='pcores' else '16-31','scene':scene,'seconds':q['seconds'],'navigationWorkP95':r.get('navigate',{}).get('workP95'),'releaseToFrame':d.get('commitMs'),'undoFrame':d.get('commandFrameMs'), 'undoAndChangeFrame':d.get('changeMs'),'dragSteps':[{'steps':x.get('steps'),'undoShownS':x.get('undoShownS')} for x in r.get('dragSteps',[])],'measurementFailures':q.get('failures')}
 (ROOT/'reviews/evidence/M6-C6.1c-r2'/('timing-'+scene+'-'+core+'.json')).write_text(json.dumps(summary,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
