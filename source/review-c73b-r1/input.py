import asyncio, base64, contextlib, ctypes, importlib.util, json, os, sys, time, traceback
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sp=importlib.util.spec_from_file_location('prior_live',ROOT/'source/review-c52b/live.py');old=importlib.util.module_from_spec(sp);sp.loader.exec_module(old)
D,e=old.d,old.e
D.e6.dpi_aware()
sp=importlib.util.spec_from_file_location('measure',ROOT/'scripts/c61-top-measure.py');M=importlib.util.module_from_spec(sp);sp.loader.exec_module(M)
OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live';OUT.mkdir(parents=True,exist_ok=True)
RUNTIME=ROOT/'source/review-c73b-r1/runtime';RUNTIME.mkdir(parents=True,exist_ok=True)
FILES=ROOT/'source/review-c73b-r1/runtime/assets';FILES.mkdir(exist_ok=True)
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
    async def shot(self,label,id='colour',native=False):
        native=native or self.js('devicePixelRatio')!=1
        r=self.rect(id) if id else {'x':0,'y':0,'width':self.js('innerWidth'),'height':self.js('innerHeight')}
        if native:
            import io
            from PIL import ImageGrab
            h=front(self.handle);o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o));ratio=self.js('devicePixelRatio');buf=io.BytesIO()
            ImageGrab.grab(bbox=(round(o.x+r['x']*ratio),round(o.y+r['y']*ratio),round(o.x+(r['x']+r['width'])*ratio),round(o.y+(r['y']+r['height'])*ratio))).save(buf,format='PNG');data=buf.getvalue()
        else:data=base64.b64decode(self.page.call('Page.captureScreenshot',{'format':'png','clip':{**{k:r[k] for k in ('x','y','width','height')},'scale':1}})['result']['data'])
        if len(data)>=300000:raise RuntimeError('capture exceeds limit')
        p=OUT/f'step{self.n:02}-{label}.png';p.write_bytes(data);self.out.setdefault('captures',[]).append(p.name)
        from PIL import Image
        im=Image.open(p).convert('RGB');scale=im.width/r['width'];samples={}
        for row in self.tree('colour.swatch.'):
            ident=row['id'];cr=self.js(self.q(ident)+'.querySelector(".chip").getBoundingClientRect().toJSON()')
            pts=[]
            for fy in (.25,.55,.75):
                for fx in (.15,.45,.85):
                    x=round((cr['x']+cr['width']*fx-r['x'])*scale);y=round((cr['y']+cr['height']*fy-r['y'])*scale)
                    if 0<=x<im.width and 0<=y<im.height:pts.append({'fraction':[fx,fy],'rgb':im.getpixel((x,y))})
            samples[row['text']]=pts
        self.out.setdefault('pixelSamples',{})[label]={'chips':samples,'size':list(im.size),'clip':r}
        if id is None and self.js('!!'+self.q('drawingView.canvas')):
            m=(await self.c('draw.viewMapping.get',{'view':'drawingView'})).get('drawingToView')
            if m:
                cv=self.rect('drawingView.canvas');rects={}
                for name,dx in [('Red',-250),('Green',-130)]:
                    x,y=D.c42.apply(m,dx,0);px=round((cv['x']+x-r['x'])*scale);py=round((cv['y']+y-r['y'])*scale)
                    if 0<=px<im.width and 0<=py<im.height:rects[name]=im.getpixel((px,py))
                self.out['pixelSamples'][label]['rectangles']=rects
        return p
    async def state(self,label,compare=False):
        await asyncio.sleep(.7)
        cur=await self.c('colour.current.get',{});ps=await self.c('colour.palette.list',{});pid=cur.get('paletteId')
        ss=await self.c('colour.swatch.list',{'paletteId':pid}) if pid else {}
        st={'label':label,'current':cur,'palettes':ps,'swatches':ss,'styles':await self.c('colour.sceneStyles.get',{}),'history':await self.c('edit.history.get',{'limit':12}),'panel':self.tree(),'bodyEnd':self.js('document.body.innerText.slice(-1700)')}
        self.out['checks'].append(st)
        if compare and pid:
            rows=[r for r in st['panel'] if r['id'].startswith('colour.swatch.')]
            expected=ss.get('swatches',[])
            paletteControl=next(r for r in st['panel'] if r['id']=='colour.palette')
            styleControl=next(r for r in st['panel'] if r['id']=='colour.style')
            self.check(label+' palette selector',paletteControl.get('value')==pid)
            self.check(label+' style selector',styleControl.get('value')==st['styles']['styles'][pid])
            options=[(r['value'],r['text']) for r in st['panel'] if r['id'].startswith('colour.palette.')]
            wanted=[(p['id'],p['name']) for p in ps['palettes'] if not p.get('hidden')]
            self.check(label+' palette options',options==wanted,{'shown':options,'expected':wanted})
            self.check(label+' visible virtualized row ids/names',[(r['id'].removeprefix('colour.swatch.'),r['text']) for r in rows]==[(s['colourId'],s['name']) for s in expected[:len(rows)]])
            self.check(label+' current mark',[r['id'].removeprefix('colour.swatch.') for r in rows if r['selected']=='true']==([cur['colourId']] if cur.get('colourId') else []))
            import re
            values=[]
            for row,s in zip(rows,expected):
                got=re.findall(r'rgba\((\d+), (\d+), (\d+), ([0-9.]+)\)',row.get('background') or '')
                value=s['value'];hexes=[value['rgba']]*2 if 'rgba' in value else [stop['rgba'] for stop in value.get('stops',[])]
                wanted=[tuple([int(v[1:3],16),int(v[3:5],16),int(v[5:7],16),round(int(v[7:9],16)/255,3)]) for v in hexes]
                actual=[(int(r),int(g),int(b),float(a)) for r,g,b,a in got]
                if hexes:values.append({'name':s['name'],'expected':wanted,'actual':actual,'pass':actual==wanted})
            self.check(label+' every row value',all(v['pass'] for v in values),values)
        return st
    async def fixture(self):
        c=self.c
        from PIL import Image
        im=Image.new('RGBA',(64,32))
        for y in range(32):
            for x in range(64):im.putpixel((x,y),[(255,0,0,255),(0,255,0,255),(0,0,255,255),(255,255,0,255)][(x>=32)+2*(y>=16)])
        im.save(FILES/'quarters.png');night=Image.new('RGBA',(64,32));night.putdata([(128,0,128,255) if x<32 and y<16 else (0,128,128,255) if y<16 else (128,128,0,255) if x<32 else (200,80,40,255) for y in range(32) for x in range(64)]);night.save(FILES/'night.png');Image.new('RGBA',(48,24),(0,180,220,255)).save(FILES/'replacement.png');(FILES/'bad.png').write_text('invalid image\n',encoding='utf-8')
        await c('project.create',{'name':'Rev Live B','onUnsaved':'discard'})
        for el in (await c('element.list',{}))['elements']:
            if el['type']=='drawing':await c('element.delete',{'elementIds':[el['id']]})
        made=await c('colour.palette.create',{'name':'Rev Colours','styles':['Day','Night'],'makeCurrent':True,'swatches':[
            {'name':'Red','values':{'Day':{'rgba':'#FF0000FF'},'Night':{'rgba':'#800000FF'}}},
            {'name':'Green','values':{'Day':{'rgba':'#00FF00FF'},'Night':{'rgba':'#006000FF'}}},{'name':'Glass','value':{'rgba':'#FFFFFF80'}},
            {'name':'Fade','kind':'linearGradient','values':{'Day':{'stops':[{'position':0,'rgba':'#FF0000FF'},{'position':1,'rgba':'#0000FFFF'}]},'Night':{'stops':[{'position':0,'rgba':'#000000FF'},{'position':1,'rgba':'#FFFFFFFF'}]}}},
            {'name':'Glow','kind':'radialGradient','values':{'Day':{'stops':[{'position':0,'rgba':'#FFFFFFFF'},{'position':1,'rgba':'#000000FF'}]},'Night':{'stops':[{'position':0,'rgba':'#FFFF00FF'},{'position':1,'rgba':'#00FFFFFF'}]}}},
            {'name':'Tex','kind':'texture','values':{'Day':{'image':str(FILES/'quarters.png'),'tile':False},'Night':{'image':str(FILES/'night.png'),'tile':False}}}]})
        self.ids.update(pal=made['paletteId'],day=made['styleIds'][0],night=made['styleIds'][1]);self.ids.update(zip(('Red','Green','Glass','Fade','Glow','Tex'),made['colourIds']))
        self.ids['el']=(await c('element.create',{'type':'drawing','name':'Rectangles'}))['elementIds'][0]
        self.ids['drawing']=(await c('element.drawing.create',{'elementId':self.ids['el'],'name':'1','exposeFrom':1,'exposeTo':24}))['drawingId']
        await c('app.context.set',{'elementId':self.ids['el'],'frame':1})
        for index,name in enumerate(('Red','Green','Fade','Glow','Tex')):
            x=-300+index*120;a=[x,-40];b=[x+100,40];self.ids[name+'Point']=[x+50,0]
            r=await c('draw.rectangle.add',{'from':dict(zip(('x','y'),a)),'to':dict(zip(('x','y'),b)),'layer':'new'})
            self.ids[name+'Zone']=r['zoneIds'][0];await c('colour.paint.apply',{'objectIds':[r['zoneIds'][0]],'colourId':self.ids[name]})
        await c('colour.palette.select',{'paletteId':self.ids['pal']});await c('colour.style.select',{'paletteId':self.ids['pal'],'styleId':self.ids['day']});await c('colour.current.set',{'colourId':self.ids['Red']})
        await c('draw.selection.set',{'by':'ids','ids':[],'mode':'replace'});await c('tool.active.set',{'toolId':'select'});await c('colour.swatchNames.set',{'visible':True})
        await c('workspace.layout.set',{'layout':{'centralPanel':'drawingView','corners':'sides','docks':{'right':[{'tabs':['colour'],'current':'colour','size':260}]},'floating':[],'toolPalettes':[{'id':'drawingTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]},'fullScreen':{'centralPanel':'drawingView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}})
        await c('view.active.set',{'viewId':'drawingView'});await c('view.zoom.set',{'viewId':'drawingView','zoom':1});await asyncio.sleep(1.3)
        self.rec('ids',self.ids);self.rec('dpr',self.js('devicePixelRatio'));self.rec('dpi',D.u32.GetDpiForWindow(front()))
    def sw(self,name):return 'colour.swatch.'+self.ids.get(name,name)
    async def canvas_click(self,x,y):
        m=(await self.c('draw.viewMapping.get',{'view':'drawingView'}))['drawingToView'];self.rec('mapping',m)
        p=D.c42.apply(m,x,y);r=self.rect('drawingView.canvas');self.drag([r['x']+p[0],r['y']+p[1]],[r['x']+p[0],r['y']+p[1]])
    async def editor_close(self):
        await asyncio.sleep(3)
        p=D.Cdp(D.CDP_PORT,surface='colourEditor');self.rec('editor',p.js('document.body.innerText'))
        self.out.setdefault('editors',[]).append(p.js('({name:document.querySelector(\'[data-tt-id="colourEditor.name"]\')?.value,fields:[...document.querySelectorAll("input")].map(e=>({id:e.dataset.ttId,value:e.value}))})'))
        h=D.u32.FindWindowW(None,'Colour Editor');r=p.js('document.querySelector(\'[data-tt-id="colourEditor.cancel"]\').getBoundingClientRect().toJSON()')
        self.move(r['x']+r['width']/2,r['y']+r['height']/2,h,p);button(True,h=h);button(False,h=h);time.sleep(.6);front()
    def native(self):
        h=D.u32.GetForegroundWindow();pid=D.wintypes.DWORD();D.u32.GetWindowThreadProcessId(h,ctypes.byref(pid))
        if pid.value!=e.APP_PID['pid']:raise RuntimeError('native dialog is not owned by application')
        return h
    async def file(self,path=None):
        await asyncio.sleep(1.5);h=self.native()
        if h==D.window_handle():raise RuntimeError('system file dialog did not open; no input sent')
        if path is None:key(0x1b,h=h)
        else:
            key(0x4e,0x12,h=h)
            info=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(info).value=72;D.u32.GetGUIThreadInfo(0,ctypes.byref(info))
            active=bool(ctypes.c_uint.from_buffer(info,4).value&4);self.out.setdefault('nativeMenuChecks',[]).append({'after':'Alt+N','active':active})
            if active:key(0x1b,h=h);raise RuntimeError('native menu remained active after file-name accelerator')
            key(0x41,0x11,h=h);text(str(path),h=h);time.sleep(.25);key(0x0d,h=h)
        await asyncio.sleep(1)

async def main(n):
    work=RUNTIME/f'step{13 if n==313 else 24 if n==324 else n:02}';work.mkdir(exist_ok=True);user=work/'user';(user/'Settings').mkdir(parents=True,exist_ok=True)
    seed={'agent.policy.defaults':{'policy':'autonomous','maxJobs':2,'maxBatchSteps':1000,'maxInlineImagePx':2048,'maxInlineBytes':52428800,'askInApp':True,'letAgentMoveView':True,'highlightAgentChanges':True}}
    if n not in (303,313,324):(user/'Settings/preferences.json').write_text(json.dumps({'format':'toontown-settings','kind':'preferences','formatVersion':'1.0','data':seed}),encoding='utf-8',newline='\n')
    os.environ['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--remote-debugging-port=9237';os.environ['WEBVIEW2_USER_DATA_FOLDER']=str(work/'webview')
    proc=M.measure42.launch(str(ROOT/'target/release/toontown.exe'),user,work/'discovery.json','webgpu' if n in (316,318) else None);e.APP_PID['pid']=proc.pid
    test=None
    try:
        disc=e.wait_discovery(work/'discovery.json',proc)
        async with contextlib.AsyncExitStack() as stack:
            client=await stack.enter_async_context(e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+disc['token']},timeout=60))
            streams=await stack.enter_async_context(e.streamable_http_client(disc['endpoint'],http_client=client))
            from mcp import types
            async def roots(ctx):return types.ListRootsResult(roots=[types.Root(uri=ROOT.resolve().as_uri(),name='review')])
            session=await stack.enter_async_context(e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await session.initialize();await asyncio.sleep(2)
            test=Test(D.Table(session,None,work,work),n)
            if n==303:
                await test.c('project.open',{'path':str(FILES/'names.animpkg'),'onUnsaved':'discard'});await asyncio.sleep(2)
                test.rec('reopened',test.tree());test.check('names persist hidden',next(r for r in test.tree() if r['id']=='colour.showNames')['pressed']=='false');await test.shot('reopened')
            elif n==324:
                await test.c('project.open',{'path':str(FILES/'geometry.animpkg'),'onUnsaved':'discard'});test.ids.update(json.loads((OUT/'step24.json').read_text())['ids']);await run(test,n)
            elif n==313:await run(test,n)
            else:await test.fixture();await run(test,n)
    except Exception as ex:
        if test:
            test.rec('error',str(ex));test.rec('trace',traceback.format_exc())
            with contextlib.suppress(Exception):test.rec('diagnostic',test.tree(''));await test.shot('error',None)
        else:raise
    finally:
        if test:
            encoded=json.dumps(test.out,indent=2,ensure_ascii=True)+'\n'
            if len(encoded)>=300000:encoded=json.dumps(test.out,ensure_ascii=True,separators=(',',':'))+'\n'
            if len(encoded)>=300000:raise RuntimeError('evidence summary exceeds 300 kB')
            (OUT/f'step{n:02}.json').write_text(encoded,encoding='utf-8',newline='\n');print('STEP',n,'ERROR',test.out.get('error'),'CHECKS',len(test.out['assertions']),'FAILED',[a['check'] for a in test.out['assertions'] if not a['pass']],flush=True)
        e.stop(proc)

async def run(t,n):
    sys.modules['review_live']=sys.modules[__name__]
    from steps import run_step
    await run_step(t,n-300 if n in (316,318) else n)

if __name__=='__main__':asyncio.run(main(int(sys.argv[1])))
