import asyncio, contextlib, ctypes, importlib.util, json, os, sys, time, traceback
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sp=importlib.util.spec_from_file_location('review_input',Path(__file__).with_name('input.py'))
L=importlib.util.module_from_spec(sp);sys.modules['review_input']=L;sp.loader.exec_module(L)
D,e=L.D,L.e
OUT=L.OUT;RUNTIME=L.RUNTIME

async def verified_file(t,path):
    await asyncio.sleep(.7);h=t.native()
    if h==t.mainhandle:raise RuntimeError('system file dialog did not open')
    L.key(0x4e,0x12,h=h)
    for _ in range(4):
        L.key(0x41,0x11,h=h);L.text(str(path),h=h);time.sleep(.25);field=D.file_name_field()
        if field is None:raise RuntimeError('file name field absent; Enter not sent')
        buf=ctypes.create_unicode_buffer(2048);D.u32.SendMessageW(D.wintypes.HWND(field),0x000D,D.wintypes.WPARAM(2048),buf)
        if buf.value==str(path):break
    else:raise RuntimeError('file path readback differs; Enter not sent')
    t.out.setdefault('fileReadbacks',[]).append({'name':Path(path).name,'matches':True});L.key(0x0d,h=h);await asyncio.sleep(.6)
L.Test.file=verified_file

def reach(t,ident):
    for _ in range(60):
        r=t.rect(ident);x,y=t.centre(ident)
        if r['width'] and r['y']>=0 and r['bottom']<=t.js('innerHeight') and t.js('(()=>{let e='+t.q(ident)+';return e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()'):
            time.sleep(.3)
            if t.rect(ident)==r:return
        prefs=ident.startswith(('pref.','preferences.'));box=t.rect('preferences' if prefs else 'properties');t.move(box['right']-80 if prefs else box['x']+box['width']/2,min(box['bottom']-80,t.js('innerHeight')-80))
        L.front(t.handle);D.u32.mouse_event(0x0800,0,0,ctypes.c_ulong(-120 if r['y']>100 else 120),0);time.sleep(.08)
    raise RuntimeError('physical wheel could not reveal '+ident)

async def fixture(t):
    c=t.c
    await c('project.create',{'name':'Effects Review','cameraWidth':1920,'cameraHeight':1080,'onUnsaved':'discard'})
    await c('fx.allEffects.set',{'enabled':True})
    t.rec('initial',await c('app.state.get',{}))
    pal=(await c('colour.palette.list',{}))['palettes'][0]['id']
    cols={}
    for name,rgba in [('Paper','#EEE8DAFF'),('Bob','#CC4422FF'),('Ann','#229955FF'),('Glass','#4040FF80'),('Ink','#202030FF')]:
        cols[name]=(await c('colour.swatch.create',{'paletteId':pal,'name':name,'kind':'solid','value':{'rgba':rgba}}))['colourId']
    await c('colour.current.set',{'colourId':cols['Ink']})
    ids={}
    for name,box,z in [('Background',[-2400,-1600,2400,1600],-8),('Bob',[-260,-120,-60,80],3),('Ann',[90,-120,330,100],-4),('Mask',[-300,-160,-110,40],0)]:
        el=(await c('element.create',{'type':'drawing','name':name}))['elementIds'][0];ids[name]=el
        await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':24})
        rr=await c('draw.rectangle.add',{'elementId':el,'frame':1,'from':{'x':box[0],'y':box[1]},'to':{'x':box[2],'y':box[3]},'layer':'new','thickness':6})
        await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':cols.get(name,cols['Paper'] if name=='Background' else cols['Bob'])})
        if z:await c('anim.transform.set',{'nodeIds':[el],'target':'static','position':{'z':z}})
    await c('app.context.set',{'elementId':ids['Bob'],'frame':1})
    rr=await c('draw.rectangle.add',{'from':{'x':-180,'y':-40},'to':{'x':-20,'y':120},'layer':'new','thickness':6})
    await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':cols['Glass']})
    ids['Peg']=(await c('element.create',{'type':'peg','name':'Bob Peg'}))['elementIds'][0]
    await c('element.parent.set',{'elementIds':[ids['Bob']],'parentId':ids['Peg']})
    await c('anim.transform.set',{'nodeIds':[ids['Peg']],'frame':1,'target':'key','position':{'x':0,'y':0}})
    await c('anim.transform.set',{'nodeIds':[ids['Peg']],'frame':24,'target':'key','position':{'x':.5,'y':.2}})
    await c('element.visibility.set',{'elementIds':[ids['Mask']],'scope':'scene','visible':False})
    layout={'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['properties'],'current':'properties','size':340}]},'floating':[],'toolPalettes':[{'id':'effectTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
    await c('workspace.layout.set',{'layout':layout});await c('view.active.set',{'viewId':'cameraView'})
    await c('app.context.set',{'elementId':ids['Bob'],'frame':4});await c('tool.active.set',{'toolId':'grabber'})
    await asyncio.sleep(1)
    t.click('properties.page.element')
    framebox=t.js('JSON.parse('+t.q('cameraView.canvas')+'.getAttribute("data-tt-value")).cameraFrame')
    await c('view.zoom.set',{'viewId':'cameraView','zoom':700/(framebox[1][0]-framebox[0][0])})
    await asyncio.sleep(.5)
    t.rec('savedFixtureState',await c('app.state.get',{}))
    path=RUNTIME/'baseline.animpkg'
    await c('project.saveAs',{'path':str(path),'onExists':'overwrite'})
    await c('project.open',{'path':str(path),'onUnsaved':'discard'})
    t.ids=ids;t.rec('ids',ids);t.rec('colours',cols)
    await asyncio.sleep(1)

async def effect(t,ty,params=None):
    fx=(await t.c('fx.create',{'type':ty,'childIds':[t.ids['Peg'],t.ids['Ann']],'startFrame':1,'duration':24,'params':params or {}}))['effectIds'][0]
    if ty=='clipping':
        await t.c('fx.paramElement.add',{'effectId':fx,'slot':'mask','elementIds':[t.ids['Mask']]})
        await t.c('element.visibility.set',{'elementIds':[t.ids['Mask']],'scope':'scene','visible':True})
    await t.c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.6)
    t.click('properties.page.element');await asyncio.sleep(.3)
    return fx

async def position(t):return (await t.c('edit.history.get',{}))['position']

def held(t,ident,to=.45):
    reach(t,ident);r=t.rect(ident)
    v=t.js('(()=>{let e='+t.q(ident)+';return {v:+e.value,min:+e.min,max:+e.max}})()')
    a=[r['x']+8+(r['width']-16)*(v['v']-v['min'])/(v['max']-v['min']),r['y']+r['height']/2]
    b=[r['x']+8+(r['width']-16)*to,a[1]]
    t.move(*a);L.button(True,h=t.handle)
    for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1],h=t.handle)
    time.sleep(.7)

async def pic(t):
    env=await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'})
    return D.c42.png_of(env)

async def run(t,n):
    if n==0:
        t.rec('body',t.js('document.body.innerText'));t.rec('controls',t.tree('properties'));await t.shot('baseline',None)
        fx=await effect(t,'blur');t.rec('fx',await t.c('fx.get',{'effectId':fx}));t.rec('fields',t.tree('properties.effect'));await t.shot('blur',None)
    else:
        from cases import run_case
        await run_case(t,n)

async def main(n):
    work=RUNTIME/f'step{n:02}';work.mkdir(parents=True,exist_ok=True);user=work/'user';(user/'Settings').mkdir(parents=True,exist_ok=True)
    seed={'agent.policy.defaults':{'policy':'autonomous','maxJobs':2,'maxBatchSteps':1000,'maxInlineImagePx':2048,'maxInlineBytes':52428800,'askInApp':True,'letAgentMoveView':True,'highlightAgentChanges':False}}
    (user/'Settings/preferences.json').write_text(json.dumps({'format':'toontown-settings','kind':'preferences','formatVersion':'1.0','data':seed}),encoding='utf-8',newline='\n')
    os.environ['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--remote-debugging-port=9237'+(' --force-device-scale-factor=1.5' if n==114 else '');os.environ['WEBVIEW2_USER_DATA_FOLDER']=str(work/'webview')
    if n==12:
        import subprocess
        (work/'discovery.json').unlink(missing_ok=True)
        proc=subprocess.Popen([str(ROOT/'target/release/toontown.exe'),'--user-dir',str(user),'--mcp-http','127.0.0.1:0','--mcp-discovery',str(work/'discovery.json'),'--canvas-metrics','--canvas-backend','webgl2','--canvas-effect-bytes','0'],stdout=open(work/'app.log','ab'),stderr=subprocess.STDOUT)
    else:proc=L.M.measure42.launch(str(ROOT/'target/release/toontown.exe'),user,work/'discovery.json','webgpu' if n==77 else 'webgl2')
    e.APP_PID['pid']=proc.pid
    test=None
    try:
        disc=e.wait_discovery(work/'discovery.json',proc)
        async with contextlib.AsyncExitStack() as stack:
            client=await stack.enter_async_context(e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+disc['token']},timeout=60))
            streams=await stack.enter_async_context(e.streamable_http_client(disc['endpoint'],http_client=client))
            from mcp import types
            async def roots(ctx):return types.ListRootsResult(roots=[types.Root(uri=ROOT.resolve().as_uri(),name='review')])
            session=await stack.enter_async_context(e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await session.initialize();await asyncio.sleep(2)
            test=L.Test(D.Table(session,None,work,work),n)
            test.page.record()
            if n==120:
                hook='''(()=>{const get=HTMLCanvasElement.prototype.getContext;HTMLCanvasElement.prototype.getContext=function(kind,options){if(kind==='webgl2'&&options?.failIfMajorPerformanceCaveat){window.__reviewReportedSoftware=true;return null}return get.call(this,kind,options)};const finish=WebGL2RenderingContext.prototype.finish;WebGL2RenderingContext.prototype.finish=function(...args){const out=finish.apply(this,args);if(window.__reviewSlow){const until=performance.now()+120;while(performance.now()<until){}window.__reviewSlowFrames++}return out};window.__reviewSlow=false;window.__reviewSlowFrames=0})()'''
                test.page.call('Page.addScriptToEvaluateOnNewDocument',{'source':hook});test.page.call('Page.reload',{});await asyncio.sleep(2)
            await fixture(test);await run(test,n)
    except Exception as ex:
        if test:
            test.rec('error',str(ex));test.rec('trace',traceback.format_exc())
            with contextlib.suppress(Exception):test.rec('diagnostic',test.tree('properties'));await test.shot('error',None)
        else:raise
    finally:
        if test:
            encoded=json.dumps(test.out,ensure_ascii=True,separators=(',',':'))+'\n'
            if len(encoded)>200000:
                (work/'oversize.json').write_text(encoded,encoding='utf-8',newline='\n')
                for k,v in list(test.out.items()):
                    if isinstance(v,dict) and 'cameraFrame' in v:
                        test.out[k]={a:b for a,b in v.items() if a in ['documentRev','generation','frame','backend','effects','shadow','cameraFrame','lastError','settledRev']}
                encoded=json.dumps(test.out,ensure_ascii=True,separators=(',',':'))+'\n'
            if len(encoded)>200000:
                e.stop(proc)
                raise RuntimeError('evidence summary exceeds 200 kB after trimming; retained in runtime')
            (OUT/f'step{n:02}.json').write_text(encoded,encoding='utf-8',newline='\n');print('STEP',n,'ERROR',test.out.get('error'),'CHECKS',len(test.out['assertions']),'FAILED',[a['check'] for a in test.out['assertions'] if not a['pass']],flush=True)
        e.stop(proc)

if __name__=='__main__':
    sys.modules['run']=sys.modules[__name__]
    asyncio.run(main(int(sys.argv[1])))
