import asyncio, base64, contextlib, ctypes, importlib.util, json, os, sys, time, traceback
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sp=importlib.util.spec_from_file_location('prior_live',ROOT/'source/review-c52b/live.py');old=importlib.util.module_from_spec(sp);sp.loader.exec_module(old)
D,e=old.d,old.e
D.e6.dpi_aware()
sp=importlib.util.spec_from_file_location('measure',ROOT/'scripts/c61-top-measure.py');M=importlib.util.module_from_spec(sp);sp.loader.exec_module(M)
OUT=ROOT/'reviews/evidence/M8-C8.1b-r1-live';OUT.mkdir(parents=True,exist_ok=True)
RUNTIME=ROOT/'source/review-c81b-r1/runtime';RUNTIME.mkdir(parents=True,exist_ok=True)
FILES=ROOT/'source/review-c81b-r1/runtime/assets';FILES.mkdir(exist_ok=True)
MAIN_HWND=None
def front(h=None):
    h=h or MAIN_HWND or D.window_handle();D.u32.GetForegroundWindow.restype=D.wintypes.HWND
    if D.u32.GetForegroundWindow()!=h and not D.c42.ensure_foreground(h):raise RuntimeError('foreground verification failed')
    return h
D.front=front
def key(v,*mods,h=None,pause=.13):
    front(h)
    for down,vs in [(True,(*mods,v)),(False,reversed((*mods,v)))]:
        for k in vs:
            front(h);i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(k,0),(8 if down else 10)|(1 if k in (0x23,0x24,0x25,0x26,0x27,0x28,0x2e) else 0),0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
    time.sleep(pause)
def text(s,h=None):
    for ch in s:
        v=D.u32.VkKeyScanW(ord(ch));key(v&255,*([0x10] if v&256 else []),h=h,pause=.04)
def move_screen(x,y,h=None):
    p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p))
    for k in range(1,7):front(h);D.u32.SetCursorPos(round(p.x+(x-p.x)*k/6),round(p.y+(y-p.y)*k/6));time.sleep(.008)
def button(down,right=False,h=None):front(h);(D._send_right if right else D.e6._send_button)(down)

class Test:
    def __init__(self,t,n):
        global MAIN_HWND
        MAIN_HWND=D.e6._main_window(e.APP_PID['pid']);self.mainhandle=MAIN_HWND
        self.t=t;self.c=t.cmd;self.n=n;self.out={'step':n,'checks':[],'assertions':[]};self.ids={};self.handle=MAIN_HWND;self.page=D.Cdp(D.CDP_PORT);t.cdp=self.page
    def js(self,s):return self.page.js(s)
    def rec(self,k,v):self.out[k]=v;return v
    def check(self,k,v,detail=None):
        self.out['assertions'].append({'check':k,'pass':bool(v),'detail':detail})
        print('CHECK',len(self.out['assertions']),bool(v),k,flush=True)
    def q(self,id):return 'document.querySelector('+json.dumps('[data-tt-id="'+id+'"]')+')'
    def rect(self,id):return self.js(self.q(id)+'.getBoundingClientRect().toJSON()')
    def centre(self,id):
        r=self.rect(id);return [r['x']+r['width']/2,r['y']+r['height']/2]
    def move(self,x,y,h=None,page=None):
        h=front(h or self.handle);o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o));r=(page or self.page).js('devicePixelRatio');move_screen(o.x+x*r,o.y+y*r,h)
    def click(self,id,right=False,double=False):
        r=self.rect(id);x,y=self.centre(id)
        hit=self.js('(()=>{let e='+self.q(id)+';return e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()')
        if not hit or not r['width']:raise RuntimeError('control centre not reachable: '+id)
        self.move(x,y)
        p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p));D.u32.WindowFromPoint.restype=D.wintypes.HWND;D.u32.GetAncestor.restype=D.wintypes.HWND
        under=D.u32.GetAncestor(D.u32.WindowFromPoint(p),2)
        if under!=self.handle:
            rr=D.wintypes.RECT();D.u32.GetWindowRect(under,ctypes.byref(rr));raise RuntimeError('control covered by another OS window: '+id+' target '+str(self.handle)+' under '+str(under)+' bounds '+str([rr.left,rr.top,rr.right,rr.bottom]))
        button(True,right,h=self.handle);button(False,right,h=self.handle)
        if double:time.sleep(.07);button(True,h=self.handle);button(False,h=self.handle)
        time.sleep(.35)
    def drag(self,a,b):
        self.out.setdefault('gestures',[]).append({'from':a,'to':b,'waypoints':12,'foregroundChecked':True})
        self.move(*a);button(True)
        for k in range(1,13):self.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12)
        button(False);time.sleep(.6)
    def typefield(self,id,s):
        self.click(id)
        focused=self.js('({id:document.activeElement.dataset.ttId,tag:document.activeElement.tagName,html:document.activeElement.outerHTML.slice(0,300)})')
        if focused.get('id')!=id:
            point=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(point));origin=D.wintypes.POINT();D.u32.ClientToScreen(self.handle,ctypes.byref(origin))
            self.out['focusFailure']={'wanted':id,'active':focused,'rect':self.rect(id),'cursor':[point.x,point.y],'clientOrigin':[origin.x,origin.y],'enabled':not self.js(self.q(id)+'.disabled')}
            raise RuntimeError('click did not focus '+id+'; '+str(self.out['focusFailure']))
        key(0x41,0x11,h=self.handle)
        if s:text(s,h=self.handle)
        else:key(0x08,h=self.handle)
    def select(self,id,value):
        moves=self.js('(()=>{let e='+self.q(id)+';return [...e.options].findIndex(o=>o.value==='+json.dumps(value)+')-e.selectedIndex})()')
        self.click(id)
        for _ in range(abs(moves)):key(0x28 if moves>0 else 0x26,h=self.handle)
        key(0x0d,h=self.handle);time.sleep(.6)
        actual=self.js(self.q(id)+'.value')
        if actual!=value:raise RuntimeError('real selector input had no effect: '+id+' expected '+value+' actual '+str(actual)+' moves '+str(moves)+' focus '+str(self.js('document.activeElement.dataset.ttId')))
    def menu(self,item=None):
        self.click('colour.menuButton');time.sleep(.25)
        rows=self.tree('colour.contextMenu.')
        if item:
            ident='colour.contextMenu.'+item
            for _ in range(80):
                if self.js('document.activeElement.dataset.ttId')==ident:break
                key(0x28,h=self.handle)
            self.click(ident)
        return rows
    def tree(self,prefix='colour'):
        return self.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith('+json.dumps(prefix)+')).map(e=>({id:e.dataset.ttId,text:e.dataset.ttLabel||e.textContent,value:e.value,title:e.title,disabled:e.disabled,ariaDisabled:e.getAttribute("aria-disabled"),selected:e.getAttribute("aria-selected"),pressed:e.getAttribute("aria-pressed"),background:e.querySelector(".chip")?.style.background,rect:e.getBoundingClientRect().toJSON()}))')
