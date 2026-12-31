import asyncio, contextlib, importlib.util, json, os, subprocess, sys, time, traceback
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sp=importlib.util.spec_from_file_location('live_input',Path(__file__).with_name('input.py'))
L=importlib.util.module_from_spec(sp);sys.modules['live_input']=L;sp.loader.exec_module(L)
D,e=L.D,L.e
OUT=L.OUT;RUNTIME=L.RUNTIME

def reach(t,ident):
    if ident.startswith('properties.effect.') and not t.js('!!'+t.q(ident)) and t.js('!!'+t.q('properties.page.element')):
        if t.js(t.q('properties.page.element')+'.getAttribute("aria-selected")')!='true':
            t.click('properties.page.element');time.sleep(.25);t.out.setdefault('pageReveals',[]).append(ident)
    for _ in range(65):
        r=t.rect(ident);x,y=t.centre(ident)
        if r['width'] and r['y']>=0 and r['bottom']<=t.js('innerHeight') and t.js('(()=>{let e='+t.q(ident)+';return e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()'):
            time.sleep(.35)
            if t.rect(ident)==r:return
            continue
        menu=next((p for p in ('timeline.rowMenu','timeline.cellMenu') if ident.startswith(p+'.')),None)
        box=t.rect(menu or ('timeline' if ident.startswith('timeline.') else 'properties'));t.move(box['x']+box['width']/2,min(box['bottom']-80,t.js('innerHeight')-80))
        L.front(t.handle);D.u32.mouse_event(0x0800,0,0,L.ctypes.c_ulong(-120 if r['y']>100 else 120),0);time.sleep(.08)
    raise RuntimeError('physical wheel could not reveal '+ident)

def float_page(panel):
    import urllib.request,threading
    at=None
    for _ in range(100):
        at=next((p for p in json.load(urllib.request.urlopen('http://127.0.0.1:9237/json')) if p.get('type')=='page' and 'panel='+panel in p.get('url','')),None)
        if at:break
        time.sleep(.1)
    if not at:raise RuntimeError('floating panel did not publish a debug surface within 10 s')
    page=D.Cdp.__new__(D.Cdp);page.lock,page.answers,page.waiting,page.n,page.calls,page.bodies=threading.Lock(),{},{},0,[],set();page.ws=D.WebSocket(at['webSocketDebuggerUrl']);page.reader=threading.Thread(target=page._read,daemon=True);page.reader.start();return page

async def file_path(t,path):
    await asyncio.sleep(.7);h=D.u32.GetForegroundWindow();pid=D.wintypes.DWORD();D.u32.GetWindowThreadProcessId(h,L.ctypes.byref(pid))
    if h==t.mainhandle or pid.value!=e.APP_PID['pid']:raise RuntimeError('file dialog not foreground or not owned by review application')
    L.key(0x4e,0x12,h=h)
    for _ in range(4):
        L.key(0x41,0x11,h=h);L.text(str(path),h=h);time.sleep(.3);field=D.file_name_field()
        if field is None:raise RuntimeError('no file name field; Enter not sent')
        buf=L.ctypes.create_unicode_buffer(2048);D.u32.SendMessageW(D.wintypes.HWND(field),0x000D,D.wintypes.WPARAM(2048),buf)
        if buf.value==str(path):break
    else:raise RuntimeError('file path readback differs; Enter not sent')
    t.out.setdefault('fileReadbacks',[]).append({'name':path.name,'matches':True});L.key(0x0d,h=h);await asyncio.sleep(.7)

def native_menu(t,path):
    handle=D.u32.GetMenu(t.handle)
    for label in path:
        labels=D.menu_labels(handle);i=labels.index(label);r=D.wintypes.RECT()
        if not D.u32.GetMenuItemRect(t.handle,handle,i,L.ctypes.byref(r)):raise RuntimeError('native menu rectangle absent: '+label)
        L.move_screen((r.left+r.right)//2,(r.top+r.bottom)//2,h=t.handle);L.button(True,h=t.handle);L.button(False,h=t.handle);time.sleep(.2);handle=D.u32.GetSubMenu(handle,i)

def fast_click(t,ident):
    r=t.rect(ident);x,y=t.centre(ident)
    if not r['width'] or not t.js('(()=>{let e='+t.q(ident)+';return !e.disabled&&e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()'):raise RuntimeError('fast click target unavailable: '+ident)
    L.front(t.handle);origin=D.wintypes.POINT();D.u32.ClientToScreen(t.handle,L.ctypes.byref(origin));ratio=t.js('devicePixelRatio');L.front(t.handle);D.u32.SetCursorPos(round(origin.x+x*ratio),round(origin.y+y*ratio))
    if not t.js('(()=>{let e='+t.q(ident)+';return !!e&&!e.disabled&&e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()'):raise RuntimeError('fast click control disappeared before press: '+ident)
    L.button(True,h=t.handle);L.button(False,h=t.handle)

@contextlib.asynccontextmanager
async def fresh_session(n):
    disc=json.loads((RUNTIME/f'step{n:02}/discovery.json').read_text())
    async with contextlib.AsyncExitStack() as stack:
        client=await stack.enter_async_context(e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+disc['token']},timeout=60))
        streams=await stack.enter_async_context(e.streamable_http_client(disc['endpoint'],http_client=client))
        from mcp import types
        async def roots(ctx):return types.ListRootsResult(roots=[types.Root(uri=ROOT.resolve().as_uri(),name='review')])
        session=await stack.enter_async_context(e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await session.initialize();yield session

async def shot(t,label,id=None):
    import base64,io
    from PIL import Image
    r=t.rect(id) if id else {'x':0,'y':0,'width':t.js('innerWidth'),'height':t.js('innerHeight')}
    raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png','clip':{**{k:r[k] for k in ('x','y','width','height')},'scale':1}})['result']['data'])
    im=Image.open(io.BytesIO(raw)).convert('RGB');p=OUT/f'step{t.n:02}-{label}.jpg'
    im.save(p,quality=78,optimize=True)
    if p.stat().st_size>=300000:raise RuntimeError('capture too large')
    t.out.setdefault('captures',[]).append(p.name)
    return p

async def position(t):return (await t.c('edit.history.get',{}))['position']

async def fixture(t):
    c=t.c
    await c('project.create',{'name':'Particle Live Review','cameraWidth':1920,'cameraHeight':1080,'frameRate':24,'onUnsaved':'discard'})
    await c('fx.allEffects.set',{'enabled':True})
    pal=(await c('colour.palette.list',{}))['palettes'][0]['id']
    cols={}
    for name,rgba in [('Paper','#D8D8D8FF'),('Bob','#CC4422FF'),('Ink','#202030FF')]:
        cols[name]=(await c('colour.swatch.create',{'paletteId':pal,'name':name,'kind':'solid','value':{'rgba':rgba}}))['colourId']
    await c('colour.current.set',{'colourId':cols['Ink']})
    ids={}
    for name,box in [('Background',[-2400,-1600,2400,1600]),('Bob',[-260,-120,-60,80])]:
        el=(await c('element.create',{'type':'drawing','name':name}))['elementIds'][0];ids[name]=el
        await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':96})
        rr=await c('draw.rectangle.add',{'elementId':el,'frame':1,'from':{'x':box[0],'y':box[1]},'to':{'x':box[2],'y':box[3]},'layer':'new','thickness':6})
        await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':cols['Paper' if name=='Background' else 'Bob']})
    for name,kind,start,duration in [('Nature','natureParticles',1,96),('Action','actionParticles',49,48)]:
        ids[name]=(await c('fx.create',{'type':kind,'name':name,'startFrame':start,'duration':duration}))['effectIds'][0]
    for frame in (33,65):await c('fx.block.add',{'effectId':ids['Nature'],'frame':frame})
    blocks=(await c('fx.block.list',{'effectId':ids['Nature']}))['blocks']
    for b,ty in zip(blocks,('snow','rain','fog')):await c('fx.block.type.set',{'blockId':b['id'],'type':ty})
    action=(await c('fx.block.get',{'effectId':ids['Action'],'frame':49}))['id']
    await c('fx.preset.apply',{'presetId':'builtin.explosion.fireworks.normal','effectId':ids['Action'],'blockId':action})
    layout={'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['properties'],'current':'properties','size':330}],'bottom':[{'tabs':['timeline'],'current':'timeline','size':220}]},'floating':[],'toolPalettes':[{'id':'effectTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':['playStop']},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
    await c('workspace.layout.set',{'layout':layout});await c('view.active.set',{'viewId':'cameraView'})
    await c('app.context.set',{'elementId':ids['Nature'],'frame':24});await asyncio.sleep(1)
    t.click('properties.page.element')
    path=RUNTIME/'baseline.animpkg';await c('project.saveAs',{'path':str(path),'onExists':'overwrite'})
    await c('project.open',{'path':str(path),'onUnsaved':'discard'})
    t.ids=ids;t.cols=cols;t.blocks=blocks;t.rec('fixture',{'ids':ids,'blocks':blocks,'colours':cols,'app':await c('app.state.get',{})})
    await asyncio.sleep(.8)

async def main(n):
    work=RUNTIME/f'step{n:02}';work.mkdir(parents=True,exist_ok=True);user=work/('user-'+str(time.time_ns()));(user/'Settings').mkdir(parents=True,exist_ok=True)
    seed={'agent.policy.defaults':{'policy':'autonomous','maxJobs':2,'maxBatchSteps':1000,'maxInlineImagePx':2048,'maxInlineBytes':52428800,'askInApp':True,'letAgentMoveView':True,'highlightAgentChanges':False}}
    (user/'Settings/preferences.json').write_text(json.dumps({'format':'toontown-settings','kind':'preferences','formatVersion':'1.0','data':seed}),encoding='utf-8',newline='\n')
    os.environ['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--remote-debugging-port=9237'+(' --force-device-scale-factor=1.5' if n in (102,) else '');os.environ['WEBVIEW2_USER_DATA_FOLDER']=str(work/'webview')
    (work/'discovery.json').unlink(missing_ok=True)
    args=[str(ROOT/'target/release/toontown.exe'),'--user-dir',str(user),'--mcp-http','127.0.0.1:0','--mcp-discovery',str(work/'discovery.json'),'--canvas-backend','webgl2']
    if n==104:args[-1]='webgpu'
    if n in (8,108):
        args[0]=str(ROOT/'target/debug/toontown.exe');os.environ['TT_TEST_DEGRADE_TRIGGER']=str(work/'degrade.trigger')
    proc=subprocess.Popen(args,stdout=open(work/'app.log','ab'),stderr=subprocess.STDOUT)
    e.APP_PID['pid']=proc.pid;t=None
    try:
        disc=e.wait_discovery(work/'discovery.json',proc)
        async with contextlib.AsyncExitStack() as stack:
            client=await stack.enter_async_context(e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+disc['token']},timeout=60))
            streams=await stack.enter_async_context(e.streamable_http_client(disc['endpoint'],http_client=client))
            from mcp import types
            async def roots(ctx):return types.ListRootsResult(roots=[types.Root(uri=ROOT.resolve().as_uri(),name='review')])
            s=await stack.enter_async_context(e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await s.initialize();await asyncio.sleep(2)
            t=L.Test(D.Table(s,None,work,work),n);t.page.record()
            async def command(name,params=None):
                if name=='job.list' and (params or {}).get('all'):
                    env=t.js('window.__TAURI_INTERNALS__.invoke("run_command",{json:JSON.stringify({command:"job.list",params:{all:true}})}).then(v=>v instanceof ArrayBuffer?JSON.parse(new TextDecoder().decode(v)):typeof v==="string"?JSON.parse(v):v)')
                    if env.get('status')!='ok':raise RuntimeError('GUI job list refused: '+str(env.get('error')))
                    result=env.get('result') or []
                    return {'jobs':result} if isinstance(result,list) else result
                if name=='fx.preview.status.get':
                    env=await e.run_cmd(s,name,params or {})
                    if env.get('status')!='ok':raise RuntimeError('preview status refused: '+str(env))
                    return env.get('result') or {}
                return await t.t.cmd(name,params)
            t.c=command
            if n in (7,107):
                await t.c('project.open',{'path':str(RUNTIME/'baseline.animpkg'),'onUnsaved':'discard'});await asyncio.sleep(1)
            else:await fixture(t)
            from cases import run
            await run(t,n)
    except Exception as ex:
        if t:
            t.rec('notDoneCause',str(ex));t.rec('trace',traceback.format_exc())
            with contextlib.suppress(Exception):t.rec('diagnostic',t.tree('properties'));await shot(t,'stopped')
        else:raise
    finally:
        if t:
            data=json.dumps(t.out,ensure_ascii=True,separators=(',',':'))+'\n'
            if len(data)>200000:
                for key in ('controls','tools','timeline','diagnostic'):t.out.pop(key,None)
                data=json.dumps(t.out,ensure_ascii=True,separators=(',',':'))+'\n'
            if len(data)>200000:
                e.stop(proc);raise RuntimeError('evidence over limit')
            (OUT/f'step{n:02}.json').write_text(data,encoding='utf-8',newline='\n')
            print('STEP',n,'NOT DONE',t.out.get('notDoneCause'),'FAILED',[a['check'] for a in t.out['assertions'] if not a['pass']],flush=True)
        e.stop(proc)

if __name__=='__main__':
    sys.modules['run']=sys.modules[__name__]
    asyncio.run(main(int(sys.argv[1])))
