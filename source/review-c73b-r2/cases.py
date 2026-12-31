import asyncio, json, time, io, importlib.util
from run import L,D,e,ROOT,RUNTIME,OUT,reach,shot,position,fast_click,float_page

def load(name,path):
    s=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(s);s.loader.exec_module(m);return m

def memory_read(t):
    def val(r):return r.get('result',{}).get('result',{})
    proto=val(t.page.call('Runtime.evaluate',{'expression':'Object.prototype','objectGroup':'reviewMemory'}))['objectId']
    objects=t.page.call('Runtime.queryObjects',{'prototypeObjectId':proto,'objectGroup':'reviewMemory'})['result']['objects']['objectId']
    found=val(t.page.call('Runtime.callFunctionOn',{'objectId':objects,'functionDeclaration':'function(){return this.find(x=>Object.prototype.hasOwnProperty.call(x,"shownBytes")&&typeof x.shownBytes==="function"&&typeof x.trim==="function")}','objectGroup':'reviewMemory'}))
    result={'available':False}
    if found.get('objectId'):
        stores=t.page.call('Runtime.queryObjects',{'prototypeObjectId':found['objectId'],'objectGroup':'reviewMemory'})['result']['objects']['objectId']
        result=val(t.page.call('Runtime.callFunctionOn',{'objectId':stores,'functionDeclaration':'function(){return {available:this.length>0,stores:this.map(s=>({shownBytes:s.shownBytes(),shownArtworks:new Set((s.shown?.draws??[]).map(d=>d.sprites)).size,wantedArtworks:new Set((s.wanted?.draws??[]).map(d=>d.sprites)).size,kept:s.sheets.size,allSheetBytes:[...s.sheets.values()].reduce((n,x)=>n+x.of.bytes+32768*Math.max(1,Math.ceil(x.of.cells.length/8192)),0)}))}}','returnByValue':True})).get('value',result)
    scopes=val(t.page.call('Runtime.callFunctionOn',{'objectId':objects,'functionDeclaration':'function(){return this.filter(x=>Object.prototype.hasOwnProperty.call(x,"scopeBytes")&&typeof x.scopeBytes==="function").flatMap(x=>{try{return [x.scopeBytes()]}catch{return []}})}','returnByValue':True})).get('value',[])
    result['scopeBytes']=scopes;t.page.call('Runtime.releaseObjectGroup',{'objectGroup':'reviewMemory'});return result

async def run(t,n):
    if n in (1,101):
        fx=t.ids['Nature'];bid=t.blocks[0]['id'];rows=[]
        await t.c('fx.block.type.set',{'blockId':bid,'type':'hail'})
        fields=[('intensity',800,'dynamic'),('intensity',100,'dynamic'),('intensity',300,'dynamic'),('speedMax',180,'dynamic'),('maxParticles',2800,'static')] if n==1 else [('maxParticles',4000,'static'),('lifetimeFrames',400,'static')]
        for param,value,kind in fields:
            await t.c('fx.params.set' if kind=='dynamic' else 'fx.block.set',{'effectId':fx,'frame':24,'values':{param:value}} if kind=='dynamic' else {'blockId':bid,'values':{param:value}})
            await asyncio.sleep(.5)
            before=await t.c('fx.params.get' if kind=='dynamic' else 'fx.block.get',{'effectId':fx,'frame':24} if kind=='dynamic' else {'blockId':bid});committed=before['values'][param] if kind=='dynamic' else before.get(param,before.get('static',{}).get(param))
            ident='properties.effect.'+param+'.slider';reach(t,ident);r=t.rect(ident);bounds=t.js('(()=>{let e='+t.q(ident)+';return {value:+e.value,min:+e.min,max:+e.max}})()')
            p=await position(t);t.page.calls.clear();a=[r['x']+8+(r['width']-16)*(bounds['value']-bounds['min'])/(bounds['max']-bounds['min']),r['y']+r['height']/2];b=[r['x']+r['width']*.26,a[1]]
            t.move(*a);L.button(True,h=t.handle)
            for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1])
            held=t.js(t.q(ident)+'.value');L.key(0x1b,h=t.handle);await asyncio.sleep(.1);L.button(False,h=t.handle);await asyncio.sleep(.4)
            got=await t.c('fx.params.get' if kind=='dynamic' else 'fx.block.get',{'effectId':fx,'frame':24} if kind=='dynamic' else {'blockId':bid})
            actual=got['values'][param] if kind=='dynamic' else got.get(param,got.get('static',{}).get(param))
            calls=[x for x in t.page.calls if x.get('command') in ('fx.params.set','fx.block.set')]
            row={'field':param,'requested':value,'start':committed,'slider':bounds,'held':held,'after':actual,'commands':len(calls),'undoDelta':await position(t)-p};rows.append(row)
            t.check(param+' Escape '+str(committed),actual==committed and not calls and await position(t)==p,row)
            r=t.rect(ident);v=float(t.js(t.q(ident)+'.value'));a=[r['x']+8+(r['width']-16)*(v-bounds['min'])/(bounds['max']-bounds['min']),r['y']+r['height']/2]
            t.drag(a,[r['x']+r['width']*.6,a[1]]);delta=await position(t)-p;t.check(param+' new drag one undo',delta==1,delta)
        t.rec('escapes',rows);await shot(t,'escape')
        if n==101:t.rec('countPastEndNotDone','Max objects uses the type cap as its slider end. A request for 4000 is clamped to the Hail cap of 3000, also the slider maximum, so no committed count beyond that end can be created. Lifetime 400 beyond its 240 slider was exercised additionally.')
    elif n in (2,102):
        from PIL import Image,ImageDraw
        types=('rain','snow','hail','fog','cloud','eruption','shatter','magic','explosion','splash','fire','celestial')
        sheet=Image.new('RGB',(1320,6*335),'#dddddd');dr=ImageDraw.Draw(sheet);rows=[]
        for j,ty in enumerate(types):
            fx=t.ids['Nature' if j<6 else 'Action'];frame=24 if j<6 else 60
            await t.c('app.context.set',{'elementId':fx,'frame':frame});bid=(await t.c('fx.block.get',{'effectId':fx,'frame':frame}))['id'];await t.c('fx.block.type.set',{'blockId':bid,'type':ty});await asyncio.sleep(.25)
            for count in (1,3):
                for k in range(1 if count==1 else 2):await t.c('fx.preset.create',{'effectId':fx,'blockId':bid,'name':'Review '+ty+' '+str(count)+' '+str(k)})
                await asyncio.sleep(.4)
                # Scroll with real wheel only; the top is the declared layout's initial position.
                first='properties.effect.presets.type.'+ty;reach(t,first)
                if n==102:
                    # At 150 percent the declared layout check positions the preset heading first.
                    for _ in range(40):
                        h=t.rect(first);panel=t.rect('properties');target=panel['y']+65
                        if abs(h['y']-target)<18:break
                        t.move(panel['x']+panel['width']/2,min(panel['bottom']-30,h['y']+25));L.front(t.handle);D.u32.mouse_event(0x0800,0,0,L.ctypes.c_ulong(-24 if h['y']>target else 24),0);await asyncio.sleep(.04)
                items=t.js('(()=>{let h='+t.q(first)+';return [...h.parentElement.querySelectorAll(".preset-button")].slice(0,10).map(e=>{let r=e.getBoundingClientRect();let p=e.closest(".panel");let b=p?.getBoundingClientRect();return {name:e.textContent,rect:r.toJSON(),visible:r.width>0&&r.y>=0&&r.bottom<=innerHeight&&e.contains(document.elementFromPoint(r.x+2,r.bottom-2))}})})()')
                row={'type':ty,'saved':count,'visible':sum(x['visible'] for x in items),'items':items};rows.append(row);t.check(ty+' ten with '+str(count)+' saved',len(items)==10 and all(x['visible'] for x in items),row)
                if count==3:
                    import base64
                    r=t.rect('properties');raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png','clip':{**{k:r[k] for k in ('x','y','width','height')},'scale':1}})['result']['data']);im=Image.open(io.BytesIO(raw)).convert('RGB');im.thumbnail((320,305));x=(j%4)*330;y=(j//4)*670;sheet.paste(im,(x,y+20));dr.text((x+3,y+3),ty+' default',fill='black')
        t.rec('presetCapacity',rows)
        saved=t.page,t.handle;ratio=t.js('devicePixelRatio');await t.c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':120,'y':120,'width':round(160*ratio),'height':round(900*ratio)}});await asyncio.sleep(.7);t.page=float_page('properties');t.handle=D.u32.GetForegroundWindow()
        if t.handle==t.mainhandle:raise RuntimeError('float not foreground')
        narrow=[]
        for j,ty in enumerate(types):
            fx=t.ids['Nature' if j<6 else 'Action'];frame=24 if j<6 else 60;await t.c('app.context.set',{'elementId':fx,'frame':frame});bid=(await t.c('fx.block.get',{'effectId':fx,'frame':frame}))['id'];await t.c('fx.block.type.set',{'blockId':bid,'type':ty});await asyncio.sleep(.25)
            for page in ('element','effect'):
                tab='properties.page.'+page
                if t.js('!!'+t.q(tab)):t.click(tab)
                else:continue
                await asyncio.sleep(.15)
                overflow=t.js('[...document.querySelectorAll("*")].filter(e=>e.clientWidth>0&&e.scrollWidth>e.clientWidth+1&&["auto","scroll"].includes(getComputedStyle(e).overflowX)).map(e=>({id:e.dataset.ttId,cls:e.className,client:e.clientWidth,scroll:e.scrollWidth}))')
                labels=t.js('[...document.querySelectorAll(".particle-types button")].map(e=>{let r=document.createRange();r.selectNodeContents(e);let a=e.getBoundingClientRect(),b=r.getBoundingClientRect();return {text:e.textContent,fits:b.left>=a.left&&b.right<=a.right}})')
                narrow.append({'type':ty,'page':page,'overflow':overflow,'labels':labels});t.check(ty+' '+page+' narrow',not overflow and all(x['fits'] for x in labels),narrow[-1])
            import base64
            raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png'})['result']['data']);im=Image.open(io.BytesIO(raw)).convert('RGB');im.thumbnail((156,305));x=(j%4)*330+165;y=(j//4)*670+335;sheet.paste(im,(x,y+20));dr.text((x,y+3),ty+' 160',fill='black')
        t.rec('narrow',narrow);t.page,t.handle=saved;await t.c('window.panel.set',{'panelId':'properties','visible':True,'floating':False});path=OUT/('step%02d-layouts.jpg'%n);sheet.save(path,quality=68,optimize=True);t.rec('contactSheet',path.name)
    elif n==202:
        import base64
        from PIL import Image,ImageDraw
        saved=t.page,t.handle;await t.c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':120,'y':120,'width':160,'height':900}});await asyncio.sleep(1);t.page=float_page('properties');t.handle=D.u32.GetForegroundWindow();t.click('properties.page.element');sheet=Image.new('RGB',(960,1800),'white');dr=ImageDraw.Draw(sheet);rows=[]
        for j,ty in enumerate(('rain','snow','hail','fog','cloud','eruption','shatter','magic','explosion','splash','fire','celestial')):
            fx=t.ids['Nature' if j<6 else 'Action'];frame=24 if j<6 else 60;await t.c('app.context.set',{'elementId':fx,'frame':frame});bid=(await t.c('fx.block.get',{'effectId':fx,'frame':frame}))['id'];await t.c('fx.block.type.set',{'blockId':bid,'type':ty});await asyncio.sleep(.3)
            labels=t.js('[...document.querySelectorAll(".effect-label,.field-label,.block-place,.preset-heading,.particle-types button")].filter(e=>e.getBoundingClientRect().width).map(e=>{let r=document.createRange();r.selectNodeContents(e);let a=e.getBoundingClientRect(),b=r.getBoundingClientRect();return {text:e.textContent,fits:b.left>=a.left-1&&b.right<=a.right+1}})');rows.append({'type':ty,'labels':labels});t.check(ty+' every field label whole',all(x['fits'] for x in labels),[x for x in labels if not x['fits']])
            r=t.rect('properties');t.move(min(r['right']-8,t.js('innerWidth')-8),min(r['bottom']-60,t.js('innerHeight')-60))
            for _ in range(35):L.front(t.handle);D.u32.mouse_event(0x0800,0,0,L.ctypes.c_ulong(-120),0);await asyncio.sleep(.015)
            scroll=t.js('(()=>{let e='+t.q('properties.effect.seed')+';for(let p=e.parentElement;p;p=p.parentElement){if(p.scrollHeight>p.clientHeight+1&&["auto","scroll"].includes(getComputedStyle(p).overflowY)){let r=p.getBoundingClientRect();return {r:r.toJSON(),height:p.clientHeight,whole:p.scrollHeight,top:p.scrollTop}}}let p=document.scrollingElement;return {r:{x:0,y:0,right:innerWidth,height:innerHeight},height:p.clientHeight,whole:p.scrollHeight,top:p.scrollTop}})()')
            if t.rect('properties.effect.seed')['bottom']>t.js('innerHeight'):
                sr=scroll['r'];thumb=scroll['height']**2/scroll['whole'];track=scroll['height']-thumb;at=scroll['top']/max(1,scroll['whole']-scroll['height'])*track;a=[min(sr['right']-7,t.js('innerWidth')-7),sr['y']+at+thumb/2];b=[a[0],sr['y']+scroll['height']-thumb/2-2];t.move(*a);L.button(True,h=t.handle)
                for k in range(1,13):t.move(a[0],a[1]+(b[1]-a[1])*k/12)
                L.button(False,h=t.handle);await asyncio.sleep(.2)
            seed=t.rect('properties.effect.seed');t.check(ty+' lower fields physically reached',seed['y']>=0 and seed['bottom']<=t.js('innerHeight'),{'seed':seed})
            if seed['bottom']>t.js('innerHeight'):raise RuntimeError('physical scroll did not reach lower fields: '+ty+' '+str(scroll))
            raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png'})['result']['data']);im=Image.open(io.BytesIO(raw)).convert('RGB');im.thumbnail((158,870));x=j%6*160;y=j//6*900;sheet.paste(im,(x,y+20));dr.text((x+2,y+3),ty+' lower',fill='black')
        t.rec('allNarrowLabels',rows);sheet.save(OUT/'step202-lower-fields.jpg',quality=75,optimize=True);t.page,t.handle=saved
    elif n==3:
        watch=load('cold_watch',ROOT/'scripts/c73b-cold-playback.py');t.js(watch.WATCH)
        for b in reversed(t.blocks[1:]):await t.c('fx.block.remove',{'blockId':b['id']})
        await t.c('element.visibility.set',{'elementIds':[t.ids['Action']],'scope':'scene','visible':False})
        bid=t.blocks[0]['id'];await t.c('fx.block.set',{'blockId':bid,'values':{'duration':2000,'simulationStart':-998,'maxParticles':3000,'lifetimeFrames':-1}});await t.c('fx.params.set',{'effectId':t.ids['Nature'],'frame':24,'values':{'intensity':999}})
        t.js('window.__far=[];new MutationObserver(()=>window.__far.push({at:performance.now(),text:'+t.q('cameraView.particlesNotice')+'?.textContent??null,p:JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue).particles})).observe('+t.q('cameraView.canvas')+',{attributes:true,attributeFilter:["data-tt-value"]});true')
        async def seek(frame):
            start=time.perf_counter();await t.c('timeline.currentFrame.set',{'frame':frame})
            for _ in range(300):
                p=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue).particles');notice=t.js(t.q('cameraView.particlesNotice')+'?.textContent??null')
                if p and p.get('frame')==frame and p.get('settled') and not notice:break
                await asyncio.sleep(.02)
            else:raise RuntimeError('frame '+str(frame)+' not ready: '+str(notice))
            t.out.setdefault('seeks',[]).append({'frame':frame,'shownMs':round((time.perf_counter()-start)*1000,1)})
        await seek(1800);t.rec('jobsAfterFar',await t.c('job.list',{'all':True}));t.check('far frame ran job',any(x.get('commandId')=='fx.simulation.run' for x in t.out['jobsAfterFar']['jobs']))
        await seek(1799);await seek(1800)
        await t.c('timeline.view.set',{'zoomLevel':3,'firstFrame':1750});await asyncio.sleep(.3);r=t.rect('timeline.ruler');y=r['y']+r['height']/2
        t.drag([r['x']+50.5*6,y],[r['x']+49.5*6,y]);away=(await t.c('app.state.get',{}))['frame'];t.drag([r['x']+49.5*6,y],[r['x']+50.5*6,y]);back=(await t.c('app.state.get',{}))['frame'];t.check('physical scrub away and back',away==1799 and back==1800,{'away':away,'back':back})
        # Fill the simulation cache with independent long blocks, then return to the original.
        others=[]
        for i in range(9):
            fx=(await t.c('fx.create',{'type':'natureParticles','name':'Cache block '+str(i),'startFrame':1,'blocks':[{'type':'snow','seed':100+i,'static':{'duration':2000,'simulationStart':-998,'maxParticles':3000,'lifetimeFrames':-1}}]}))['effectIds'][0];others.append(fx)
            await t.c('element.visibility.set',{'elementIds':[t.ids['Nature']]+others[:-1],'scope':'scene','visible':False});await t.c('fx.params.set',{'effectId':fx,'frame':1,'values':{'intensity':999}});await seek(1700+i)
        await t.c('element.visibility.set',{'elementIds':others,'scope':'scene','visible':False});await t.c('element.visibility.set',{'elementIds':[t.ids['Nature']],'scope':'scene','visible':True});await seek(1800)
        # Real Cancel while a fresh seed forces the long walk.
        await t.c('fx.block.set',{'blockId':bid,'values':{'duration':100000}});await t.c('fx.block.seed.set',{'blockId':bid,'seed':112233});await t.c('timeline.currentFrame.set',{'frame':90000})
        for _ in range(100):
            if not t.js(t.q('status.jobs')+'.disabled'):break
            await asyncio.sleep(.01)
        fast_click(t,'status.jobs')
        cancel=None
        for _ in range(30):
            rows=[x for x in t.tree('jobsWindow.cancel.') if not x.get('disabled')]
            if rows:cancel=rows[-1]['id'];break
            await asyncio.sleep(.005)
        if cancel:
            fast_click(t,cancel);await asyncio.sleep(.3);first=t.js(t.q('cameraView.particlesNotice')+'?.textContent??null');await asyncio.sleep(.5);second=t.js(t.q('cameraView.particlesNotice')+'?.textContent??null');t.check('Cancel stays',first==second and 'cancelled' in (second or '').lower(),{'first':first,'later':second});await seek(1798);await seek(1800)
        else:t.rec('cancelNotDone','The simulation completed before an enabled Cancel control was reachable.')
        t.rec('farSamples',t.js('window.__far'));t.rec('requests',t.js('window.__ttCold.asks'));await shot(t,'far')
        t.rec('oversizedNotApplicable','Handoff section 14 gives no reachable document recipe for a single state above 128 MiB; the legal particle cap is 3000.')
    elif n==103:
        for b in reversed(t.blocks[1:]):await t.c('fx.block.remove',{'blockId':b['id']})
        await t.c('element.visibility.set',{'elementIds':[t.ids['Action']],'scope':'scene','visible':False});bid=t.blocks[0]['id'];await t.c('fx.block.set',{'blockId':bid,'values':{'duration':100000,'simulationStart':-998,'maxParticles':3000,'lifetimeFrames':-1}});await t.c('fx.params.set',{'effectId':t.ids['Nature'],'frame':24,'values':{'intensity':999}});await t.c('timeline.currentFrame.set',{'frame':90000})
        async def cancel():
            for _ in range(200):
                if not t.js(t.q('status.jobs')+'.disabled'):break
                await asyncio.sleep(.01)
            if not t.js('!!'+t.q('jobsWindow')):fast_click(t,'status.jobs')
            for _ in range(100):
                rows=[x for x in t.tree('jobsWindow.cancel.') if not x.get('disabled')]
                if rows:break
                await asyncio.sleep(.01)
            else:raise RuntimeError('no running job Cancel appeared')
            row=rows[-1];fast_click(t,row['id']);await asyncio.sleep(.3);return row['id']
        first=await cancel();notice=t.js(t.q('cameraView.particlesNotice')+'?.textContent??null');await asyncio.sleep(.6);t.check('cancelled frame stays stopped','cancelled' in (notice or '').lower() and notice==t.js(t.q('cameraView.particlesNotice')+'?.textContent??null'))
        await t.c('timeline.currentFrame.set',{'frame':24});await asyncio.sleep(.7);await t.c('timeline.currentFrame.set',{'frame':90000});second=await cancel();t.check('returning to cancelled frame starts a new job',first!=second,{'first':first,'second':second});t.rec('cancelReturn',{'cancelledFrame':90000,'intermediateFrame':24,'first':first,'second':second,'notice':notice});await shot(t,'cancel-return')
    elif n==5:
        from PIL import Image,ImageDraw
        import numpy as np
        await t.c('element.visibility.set',{'elementIds':[t.ids['Action']],'scope':'scene','visible':False})
        await t.c('view.transform.reset',{'viewId':'cameraView'});summary=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)');f=summary['cameraFrame'];await t.c('view.zoom.set',{'viewId':'cameraView','zoom':640/(f[1][0]-f[0][0])})
        fx=t.ids['Nature'];bid=t.blocks[0]['id'];await t.c('fx.block.type.set',{'blockId':bid,'type':'hail'});await t.c('fx.block.set',{'blockId':bid,'values':{'simulationStart':-100,'maxParticles':80}})
        rows=[];sheet=Image.new('RGB',(1200,3*240),'white');dr=ImageDraw.Draw(sheet)
        for j,(label,a,b,thick) in enumerate([('tiny',[-.02,-.02],[.02,.02],.01),('long thin',[-500,-.05],[500,.05],.02),('stroke only',[-30,-15],[30,15],3)]):
            el=(await t.c('element.create',{'type':'drawing','name':label}))['elementIds'][0];await t.c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':96});await t.c('colour.current.set',{'colourId':t.cols['Bob']})
            if label=='stroke only':await t.c('draw.stroke.add',{'elementId':el,'frame':1,'points':[{'x':a[0],'y':a[1]},{'x':b[0],'y':b[1]}],'layer':'new','thickness':thick})
            else:
                rr=await t.c('draw.rectangle.add',{'elementId':el,'frame':1,'from':{'x':a[0],'y':a[1]},'to':{'x':b[0],'y':b[1]},'layer':'new','thickness':thick});await t.c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':t.cols['Bob']})
            await t.c('fx.paramElement.add',{'effectId':fx,'slot':'sprites','elementIds':[el]})
            for k,frame in enumerate((1,24)):
                await t.c('app.context.set',{'elementId':fx,'frame':frame});await asyncio.sleep(1)
                raw=D.c42.png_of(await e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));seen=Image.open(io.BytesIO(raw)).convert('RGB');summary=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)');(x0,y0),(x1,y1)=summary['cameraFrame'];crop=seen.crop((round(x0),round(y0),round(x1),round(y1)))
                path=RUNTIME/('sprite-'+str(j)+'-'+str(frame)+'.png');await t.c('render.frame.run',{'frame':frame,'width':crop.width,'output':'file','path':str(path),'onConflict':'overwrite'});final=Image.open(path).convert('RGB');pair=[crop,final]
                row={'sprite':label,'frame':frame,'notice':t.js(t.q('cameraView.particlesNotice')+'?.textContent??null'),'fallback':summary.get('fallback'),'viewSize':crop.size,'finalSize':final.size};rows.append(row);t.check(label+' frame '+str(frame)+' not refused',not row['notice'] or 'refus' not in row['notice'].lower(),row)
                for z,im in enumerate(pair):im.thumbnail((290,210));sheet.paste(im,(k*600+z*300,j*240+22))
                dr.text((k*600+3,j*240+3),label+' frame '+str(frame)+' view / final',fill='black')
            await t.c('element.parent.remove',{'elementIds':[el]})
        sheet.save(OUT/'step05-sprites.jpg',quality=80,optimize=True);t.rec('sprites',rows)
    elif n in (6,106):
        await t.c('playback.range.set',{'start':12,'end':13});await t.c('fx.preview.open',{});await asyncio.sleep(.5);t.select('effectPreview.size','full');t.select('effectPreview.range','playbackRange');t.click('effectPreview.render')
        for _ in range(400):
            status=await t.c('fx.preview.status.get',{})
            if not status.get('jobId'):break
            await asyncio.sleep(.1)
        t.rec('initialRange',status)
        await t.c('timeline.currentFrame.set',{'frame':12});await asyncio.sleep(.7)
        t.js('window.__followReads=[];let real=window.fetch;window.fetch=function(url,...rest){let match=String(url).includes("preview_picture");let at=performance.now();let p=real.call(this,url,...rest);if(!match)return p;return p.then(r=>{let old=r.arrayBuffer.bind(r);r.arrayBuffer=async()=>{let b=await old();window.__followReads.push({start:at,end:performance.now(),bytes:b.byteLength});return b};return r})};window.__followToggle=[];document.addEventListener("click",e=>{if(e.target.dataset.ttId==="effectPreview.follow")window.__followToggle.push({at:performance.now(),checked:e.target.checked,caption:'+t.q('effectPreview.caption')+'?.textContent})},true);true')
        t.move(*t.centre('effectPreview.follow'));before=t.js(t.q('effectPreview.caption')+'.textContent')
        task=asyncio.create_task(t.c('timeline.currentFrame.set',{'frame':13}));await asyncio.sleep(.02);L.button(True,h=t.handle);L.button(False,h=t.handle);await task;await asyncio.sleep(.7)
        after=t.js(t.q('effectPreview.caption')+'.textContent');await t.c('timeline.currentFrame.set',{'frame':20});await asyncio.sleep(.5);later=t.js(t.q('effectPreview.caption')+'.textContent');reads=t.js('window.__followReads');toggle=t.js('window.__followToggle');t.rec('race',{'before':before,'after':after,'later':later,'reads':reads,'toggle':toggle});t.check('Follow clear retains shown frame12',before=='Frame 12' and after==before and later==before)
        overlap=bool(toggle and any(x['start']<toggle[0]['at']<x['end'] for x in reads));t.check('picture read in flight at toggle',overlap,{'reads':reads,'toggle':toggle})
        await t.c('playback.range.set',{'start':1,'end':96});await t.c('fx.preview.cache.delete',{});t.js('window.__rangeCaptions=[];new MutationObserver(()=>window.__rangeCaptions.push({at:performance.now(),caption:'+t.q('effectPreview.caption')+'?.textContent})).observe('+t.q('effectPreview.caption')+',{subtree:true,childList:true,characterData:true});true');t.click('effectPreview.render')
        for _ in range(400):
            status=await t.c('fx.preview.status.get',{})
            if not status.get('jobId'):break
            await asyncio.sleep(.05)
        await asyncio.sleep(.8);captions=t.js('window.__rangeCaptions');t.rec('rangeCaptions',captions);t.check('range advances with Follow off',len({x['caption'] for x in captions})>3 and t.js(t.q('effectPreview.caption')+'.textContent')=='Frame 96')
        t.click('effectPreview.follow');await t.c('timeline.currentFrame.set',{'frame':95});await asyncio.sleep(.5);t.check('Follow on follows again',t.js(t.q('effectPreview.caption')+'.textContent')=='Frame 95');await shot(t,'follow')
    elif n in (4,104):
        await t.c('element.visibility.set',{'elementIds':[t.ids['Nature'],t.ids['Action']],'scope':'scene','visible':False})
        rows=[];effects=[]
        for i in range(20):
            fx=(await t.c('fx.create',{'type':'natureParticles','name':'Artwork '+str(i),'startFrame':1,'duration':96}))['effectIds'][0];effects.append(fx);await t.c('element.parent.remove',{'elementIds':[fx]});bid=(await t.c('fx.block.get',{'effectId':fx,'frame':24}))['id'];await t.c('fx.block.type.set',{'blockId':bid,'type':'hail'});await t.c('fx.block.set',{'blockId':bid,'values':{'maxParticles':4,'simulationStart':-100,'lifetimeFrames':-1,'fade':False}})
            el=(await t.c('element.create',{'type':'drawing','name':'Artwork drawing '+str(i)}))['elementIds'][0];await t.c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':96});r=await t.c('draw.rectangle.add',{'elementId':el,'frame':1,'from':{'x':-1000-i,'y':-1000},'to':{'x':1000,'y':1000+i},'layer':'new','thickness':2});await t.c('colour.paint.apply',{'objectIds':r['zoneIds'],'colourId':t.cols['Bob']});await t.c('fx.paramElement.add',{'effectId':fx,'slot':'sprites','elementIds':[el]})
        for label,visible in [('all',effects),('first half',effects[:10]),('second half',effects[10:]),('all again',effects)]:
            await t.c('element.visibility.set',{'elementIds':effects,'scope':'scene','visible':False});await t.c('element.visibility.set',{'elementIds':visible,'scope':'scene','visible':True});await asyncio.sleep(3);samples=[]
            for _ in range(15):samples.append(t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)'));await asyncio.sleep(.1)
            modes=[(s.get('effects',{}).get('shows'),s.get('effects',{}).get('label')) for s in samples]
            row={'case':label,'summary':samples[-1],'memory':memory_read(t),'fallbackChanges':sum(modes[k]!=modes[k-1] for k in range(1,len(modes)))};rows.append(row)
            t.check(label+' no fallback oscillation',row['fallbackChanges']==0,row['fallbackChanges'])
            if row['memory']['available']:
                total=sum(x['allSheetBytes'] for x in row['memory']['stores'])+sum(row['memory']['scopeBytes']);t.check(label+' shared bound',total<=256*1024*1024,{'bytes':total,'memory':row['memory']})
        t.rec('memoryCases',rows);await shot(t,'memory')
        if not all(x['memory']['available'] for x in rows):t.rec('notDoneCause','The live shared particle-plus-scope resident figure was not reachable through the diagnostic interface or a read-only heap query.')
    elif n in (7,107):
        import os,threading,subprocess,hashlib
        from PIL import ImageGrab,Image,ImageDraw
        watch=load('cold_play',ROOT/'scripts/c73b-cold-playback.py');t.js(watch.WATCH);t.js(watch.TOLD);runs=[]
        t.rec('machine',os.environ.get('COMPUTERNAME'))
        await t.c('playback.range.set',{'start':1,'end':96});await t.c('playback.loop.set',{'enabled':False})
        for label in (('cold','warm','loop') if n==7 else ('loop',)):
            await t.c('timeline.currentFrame.set',{'frame':1});await asyncio.sleep(.5)
            if label=='loop':await t.c('playback.loop.set',{'enabled':True})
            t.js('Object.assign(window.__ttCold,{asks:[],shown:[],told:[],long:[]});true')
            r=t.rect('cameraView.canvas');origin=D.wintypes.POINT();D.u32.ClientToScreen(t.handle,L.ctypes.byref(origin));ratio=t.js('devicePixelRatio');box=tuple(round(v) for v in (origin.x+r['x']*ratio,origin.y+r['y']*ratio,origin.x+r['right']*ratio,origin.y+r['bottom']*ratio));frames=[];stop=threading.Event()
            def grab():
                while not stop.is_set():
                    a=time.perf_counter();im=ImageGrab.grab(bbox=box).convert('RGB');im.thumbnail((430,230));frames.append((a,time.perf_counter(),im));time.sleep(.001)
            L.front(t.handle);await asyncio.sleep(.15);thread=threading.Thread(target=grab);thread.start();zero=time.perf_counter();t.click('mainToolbar.playStop');await asyncio.sleep(8.5 if label=='loop' else 4.8);state=await t.c('playback.state.get',{})
            if state.get('playing'):t.click('mainToolbar.playStop')
            stop.set();thread.join();got=t.js('window.__ttCold');analysis=watch.analyse(got) if label!='loop' else {'sampleCount':len(got['shown'])};intervals=[1000*(frames[k][1]-frames[k-1][1]) for k in range(1,len(frames))];runs.append({'case':label,'analysis':analysis,'samples':got,'physicalCaptures':len(frames),'captureWorstGapMs':max(intervals) if intervals else None})
            # Physical captures nearest 32/33, 48/49, 64/65 and the loop's start.
            picks=[]
            for f in (30,31,32,33,34,47,48,49,50,63,64,65,66,94,95,96,1,2):
                told=[x[0] for x in got['told'] if x[1]==f]
                if told:
                    end=t.js('performance.now()');wall=time.perf_counter();target=wall+(told[-1]-end)/1000;p=min(frames,key=lambda x:abs(x[1]-target));picks.append((f,p))
            sheet=Image.new('RGB',(6*300,3*190),'white');dr=ImageDraw.Draw(sheet)
            for j,(f,p) in enumerate(picks):im=p[2].copy();im.thumbnail((295,165));x=j%6*300;y=j//6*190;sheet.paste(im,(x,y+20));dr.text((x+3,y+3),label+' near '+str(f),fill='black')
            sheet.save(OUT/('step07-'+label+'.jpg'),quality=73,optimize=True)
            if n==107:
                path=OUT/'step07-loop-recording.webm';rate=len(frames)/(frames[-1][1]-frames[0][0]);movie=subprocess.Popen(['ffmpeg','-hide_banner','-loglevel','error','-f','rawvideo','-pixel_format','rgb24','-video_size','320x180','-framerate',str(rate),'-i','-','-an','-c:v','libvpx-vp9','-crf','44','-b:v','0','-y',str(path)],stdin=subprocess.PIPE,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE);_,err=movie.communicate(b''.join(x[2].resize((320,180)).tobytes() for x in frames),timeout=60)
                if movie.returncode:raise RuntimeError('recording encode failed: '+err.decode(errors='replace'))
                if path.stat().st_size>=300000:raise RuntimeError('recording over capture limit')
                t.rec('recording',{'file':path.name,'frames':len(frames),'durationSeconds':round(frames[-1][1]-frames[0][0],3),'bytes':path.stat().st_size,'captureTimesMs':[round((x[1]-frames[0][0])*1000,2) for x in frames],'hashes':[hashlib.sha256(x[2].tobytes()).hexdigest() for x in frames]})
        t.rec('playback',runs)
        if n==7:t.rec('notDoneCause','The first physical capture pass had occasional gaps over 41.7 ms. A consecutive capture recording is needed for the visual inspection; the settled timings alone do not establish physical drops.')
    elif n in (8,108):
        from run import fresh_session
        from contextlib import AsyncExitStack
        first=RUNTIME/'baseline.animpkg';second=RUNTIME/'other.animpkg'
        await t.c('fx.preset.apply',{'presetId':'builtin.rain.heavy','effectId':t.ids['Nature'],'blockId':t.blocks[0]['id']});await t.c('project.saveAs',{'path':str(second),'onExists':'overwrite'});await t.c('project.open',{'path':str(first),'onUnsaved':'discard'});await asyncio.sleep(.7)
        async with AsyncExitStack() as sessions:
            for switch in (False,True):
                for mode in ('visible','far','range'):
                    await t.c('project.open',{'path':str(first),'onUnsaved':'discard'});await t.c('app.context.set',{'elementId':t.ids['Nature'],'frame':24});await asyncio.sleep(.6)
                    if mode=='far':
                        for b in reversed(t.blocks[1:]):await t.c('fx.block.remove',{'blockId':b['id']})
                        await t.c('fx.block.set',{'blockId':t.blocks[0]['id'],'values':{'duration':100000,'simulationStart':-998,'maxParticles':3000,'lifetimeFrames':-1}});await t.c('timeline.currentFrame.set',{'frame':90000})
                        for _ in range(150):
                            if t.js(t.q('cameraView.particlesNotice')+'?.textContent??null'):break
                            await asyncio.sleep(.01)
                    elif mode=='range':
                        await t.c('fx.preview.open',{});await asyncio.sleep(.4);t.select('effectPreview.size','full');t.select('effectPreview.range','playbackRange');t.click('effectPreview.render')
                    prior={'notice':t.js(t.q('cameraView.particlesNotice')+'?.textContent??null'),'panel':t.tree('effectPreview'),'jobs':await t.c('job.list',{'all':True})}
                    t.check(mode+' restart precondition '+str(switch),bool(prior['notice']) if mode=='far' else bool(prior['jobs'].get('jobs')) if mode=='range' else t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue).particles?.settled') is True,{'notice':prior['notice'],'jobCount':len(prior['jobs'].get('jobs',[]))})
                    if switch:
                        await t.c('project.saveAs',{'path':str(RUNTIME/('restart-'+mode+'-before-switch.animpkg')),'onExists':'overwrite'})
                        await t.c('project.open',{'path':str(second),'onUnsaved':'discard'})
                    trigger=RUNTIME/f'step{n:02}/degrade.trigger';trigger.write_text('stop\n',encoding='utf-8');start=time.perf_counter();env=await e.run_cmd(t.t.s,'element.rename',{'elementId':t.ids['Bob'],'name':'Restart trigger'})
                    for _ in range(100):
                        if t.js('!!'+t.q('engineNotResponding')):break
                        await asyncio.sleep(.1)
                    else:raise RuntimeError('engine-stop banner did not appear')
                    t.click('engine.restart');await asyncio.sleep(.3);t.click('message.restart')
                    for _ in range(150):
                        if not t.js('!!'+t.q('engineNotResponding')) and t.js('!!'+t.q('startScreen')):break
                        await asyncio.sleep(.2)
                    await asyncio.sleep(.4)
                    session=await sessions.enter_async_context(fresh_session(n));t.t.s=session
                    async def command(name,params=None):
                        if name=='job.list' and (params or {}).get('all'):
                            v=t.js('window.__TAURI_INTERNALS__.invoke("run_command",{json:JSON.stringify({command:"job.list",params:{all:true}})}).then(v=>v instanceof ArrayBuffer?JSON.parse(new TextDecoder().decode(v)):typeof v==="string"?JSON.parse(v):v)');r=v.get('result') or [];return {'jobs':r} if isinstance(r,list) else r
                        return await t.t.cmd(name,params or {})
                    t.c=command
                    empty=await t.c('app.state.get',{});jobs=await t.c('job.list',{'all':True});reset={'state':empty,'jobs':jobs,'notice':t.js(t.q('cameraView.particlesNotice')+'?.textContent??null'),'panel':t.tree('effectPreview'),'page':t.tree('properties.effect')}
                    t.check(mode+' switch '+str(switch)+' no project after restart',empty.get('project') is None,empty)
                    t.check(mode+' switch '+str(switch)+' no stale jobs',not jobs.get('jobs'),jobs)
                    await t.c('project.open',{'path':str(second if switch else first),'onUnsaved':'discard'});await t.c('app.context.set',{'elementId':t.ids['Nature'],'frame':24});await asyncio.sleep(1);restored=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)');t.check(mode+' switch '+str(switch)+' particles return',bool(restored.get('particles',{}).get('settled')),restored.get('particles'))
                    await t.c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});await asyncio.sleep(.3);t.click('properties.page.element');await asyncio.sleep(.3);expected='rain' if switch else 'snow';t.check(mode+' switch '+str(switch)+' page returns right',t.js(t.q('properties.effect.type.'+expected)+'.getAttribute("aria-pressed")')=='true')
                    await t.c('fx.preview.open',{});await asyncio.sleep(.5);preview=await t.c('fx.preview.status.get',{});caption=t.js(t.q('effectPreview.caption')+'.textContent');t.check(mode+' switch '+str(switch)+' panel has no old picture or progress',preview.get('cacheUsedMB')==0 and not preview.get('jobId') and caption=='No preview of frame 24 at this size yet.',{'status':preview,'caption':caption})
                    reset['reopenedPage']=t.tree('properties.effect.block.place');reset['reopenedPanel']={'status':preview,'caption':caption}
                    t.out.setdefault('restarts',[]).append({'mode':mode,'switch':switch,'before':prior,'triggerError':env.get('error'),'restartSeconds':round(time.perf_counter()-start,2),'reset':reset,'restored':restored});await shot(t,mode+('-switch' if switch else ''))
    elif n in (9,109,209):
        prior=load('prior_cases',ROOT/'source/review-c73b-r1/cases.py')
        groups=[(t.ids['Nature'],('rain','snow','hail','fog','cloud','eruption'),24),(t.ids['Action'],('shatter','magic','explosion','splash','fire','celestial'),60)]
        for fx,types,frame in (groups[:1] if n==9 else groups[1:] if n==109 else []):
            await t.c('app.context.set',{'elementId':fx,'frame':frame});bid=(await t.c('fx.block.get',{'effectId':fx,'frame':frame}))['id']
            for ty in types:
                await t.c('fx.block.type.set',{'blockId':bid,'type':ty});await asyncio.sleep(.4)
                sliders=[r['id'] for r in t.tree('properties.effect') if r['id'].endswith('.slider') and not r.get('disabled')]
                for ident in sliders:
                    reach(t,ident);r=t.rect(ident);v=t.js('(()=>{let e='+t.q(ident)+';return {v:+e.value,min:+e.min,max:+e.max}})()');a=[r['x']+8+(r['width']-16)*(v['v']-v['min'])/(v['max']-v['min']),r['y']+r['height']/2];fraction=.2 if abs((v['v']-v['min'])/(v['max']-v['min'])-.65)<.1 else .65;p=await position(t);t.drag(a,[r['x']+8+(r['width']-16)*fraction,a[1]]);delta=await position(t)-p;t.check(ty+' '+ident+' one step',delta==1)
                    if delta!=1:raise RuntimeError('slider input did not make one step: '+ty+' '+ident+' before '+str(v)+' after '+str(t.tree(ident))+' foreground '+str(D.u32.GetForegroundWindow())+' expected '+str(t.handle))
                    await t.c('edit.undo',{})
        if n!=209:return
        await t.c('app.context.set',{'elementId':t.ids['Nature'],'frame':24});await asyncio.sleep(.4)
        await prior.run(t,8)
        await prior.run(t,312)
        await t.c('fx.block.type.set',{'blockId':t.blocks[0]['id'],'type':'hail'})
        await prior.run(t,4)
        await prior.run(t,13)
        # These are the last twenty actual block, peg, sprite and drawing edits above.
        await t.c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});await asyncio.sleep(.3);t.click('properties.page.element');p=await position(t);positions=[]
        for redo in (False,True):
            for i in range(20):
                want=p-19+i if redo else p-i-1;L.key(0x59 if redo else 0x5a,0x11,h=t.handle,pause=.1)
                for _ in range(40):
                    got=await position(t)
                    if got==want:break
                    await asyncio.sleep(.05)
                else:raise RuntimeError('undo/redo did not reach '+str(want)+'; got '+str(got)+'; focus '+str(t.js('document.activeElement.dataset.ttId')))
                positions.append(got)
            t.check('twenty '+('redo' if redo else 'undo')+' of mixed edits',await position(t)==(p if redo else p-20))
        t.rec('mixedHistoryPositions',positions);await asyncio.sleep(1)
        await t.c('project.save',{});before=D.c42.png_of(await e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));await t.c('project.open',{'path':str(RUNTIME/'baseline.animpkg'),'onUnsaved':'discard'});await asyncio.sleep(1);after=D.c42.png_of(await e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));t.check('save reopen same picture',before==after);await shot(t,'regression')
    else:raise RuntimeError('step implementation pending')
