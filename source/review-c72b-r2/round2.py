import asyncio, base64, contextlib, hashlib, io, json, time
from pathlib import Path
import numpy as np
from PIL import Image
from run import L, D, OUT, RUNTIME, effect, position, held, pic, reach
import cases as old

VIEWS = ['cameraView', 'drawingView', 'topView', 'sideView']

def outside(a,b):
    def one(p,q):
        pad=np.pad(q,((1,1),(1,1),(0,0)),mode='edge');h,w=q.shape[:2]
        near=np.stack([pad[1+y:1+y+h,1+x:1+x+w] for y in (-1,0,1) for x in (-1,0,1)])
        return np.maximum(near.min(axis=0)-p,p-near.max(axis=0)).max(axis=2)
    return np.maximum(0,np.maximum(one(a,b),one(b,a)))

def thin_way(a,b):
    to=np.array([32,128,255])-b;by=a-b
    share=np.clip((by*to).sum(axis=2)/np.maximum((to*to).sum(axis=2),1),0,1)
    rest=np.abs(by-share[...,None]*to).max(axis=2)
    return (rest<=2)&(share>.02)

async def capture(t, view):
    if view not in VIEWS:
        r=t.rect(view)
        clip={k:r[k] for k in ('x','y','width','height')}
        return base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png','clip':{**clip,'scale':1}})['result']['data'])
    return D.c42.png_of(await L.e.run_cmd(t.t.s, 'inspect.screenshot', {'target': view}))

async def show(t, view):
    await t.c('window.panel.set', {'panelId': view, 'visible': True, 'floating': False, 'focus': True})
    await t.c('window.panel.move', {'panelId': view, 'area': 'central'})
    for other in VIEWS:
        if other != view:
            await t.c('window.panel.set', {'panelId': other, 'visible': False})
    await t.c('view.active.set', {'viewId': view})
    await asyncio.sleep(.5)

async def setup_ab(t):
    fx = {}
    for ty in old.TYPES:
        children={'blur':[t.ids['Peg']],'dropShadow':[t.ids['Ann']]}.get(ty)
        fx[ty] = (await t.c('fx.create', {'type': ty, 'duration': 24, **({'childIds':children} if children else {})}))['effectIds'][0]
    await t.c('fx.params.set', {'effectId': fx['blur'], 'frame': 4, 'values': {'radius': 12}})
    await t.c('project.saveAs', {'path': str(RUNTIME/'A.animpkg'), 'onExists': 'overwrite'})
    await t.c('project.saveAs', {'path': str(RUNTIME/'B.animpkg'), 'onExists': 'overwrite'})
    await t.c('app.context.set', {'elementId': t.ids['Bob'], 'frame': 4})
    await t.c('colour.swatch.set', {'colourId': t.out['colours']['Bob'], 'rgba': '#2080CCFF'})
    await t.c('colour.swatch.set', {'colourId': t.out['colours']['Ink'], 'rgba': '#CC2080FF'})
    await t.c('element.drawing.create', {'elementId':t.ids['Bob'],'name':'Other','exposeFrom':4,'exposeTo':4})
    await t.c('draw.rectangle.add', {'from': {'x': -90, 'y': 10}, 'to': {'x': 100, 'y': 180}, 'layer': 'new', 'thickness': 20})
    await t.c('fx.params.set', {'effectId': fx['dropShadow'], 'values': {'colour': '#00BB44FF'}, 'frame': 4})
    await t.c('fx.dropShadow.transform.set', {'effectId':fx['dropShadow'],'offset':{'x':2,'y':-1}})
    await t.c('project.save', {})
    await t.c('project.open', {'path': str(RUNTIME/'A.animpkg'), 'onUnsaved': 'save'})
    for i in range(15):
        await t.c('fx.params.set', {'effectId': fx['blur'], 'frame': 4, 'values': {'radius': 14+i}})
    t.rec('fixtureEffects', fx)
    return fx

async def step1(t):
    fx = await setup_ab(t)
    # Same drawing and project ids survive Save As; each opening has its own cache generation.
    rows = []
    for view in VIEWS:
        for enabled in (True, False):
            await show(t, view)
            await t.c('fx.allEffects.set', {'enabled': enabled})
            for dest in ('B', 'A'):
                await t.c('project.open', {'path': str(RUNTIME/(dest+'.animpkg')), 'onUnsaved': 'save'})
                await t.c('app.context.set', {'elementId': t.ids['Bob'], 'frame': 4})
                for phase in ('opened', 'frame', 'undo'):
                    if phase == 'frame':
                        await t.c('timeline.currentFrame.set', {'frame': 5})
                    if phase == 'undo':
                        await t.c('fx.params.set', {'effectId': fx['blur'], 'frame': 5, 'values': {'radius': 33}})
                        await t.c('edit.undo', {})
                    await asyncio.sleep(.35)
                    before = await capture(t, view)
                    await show(t, 'drawingView' if view != 'drawingView' else 'cameraView')
                    await show(t, view)
                    after = await capture(t, view)
                    a=np.asarray(Image.open(io.BytesIO(before)).convert('RGB'), dtype=np.int16)
                    b=np.asarray(Image.open(io.BytesIO(after)).convert('RGB'), dtype=np.int16)
                    same=a.shape==b.shape and np.array_equal(a,b)
                    row={'view':view,'effects':enabled,'project':dest,'phase':phase,'sameAsFreshView':same}
                    rows.append(row);t.check(str(row),same)
                    if not same:
                        im=Image.new('RGB',(a.shape[1]*2,a.shape[0]));im.paste(Image.fromarray(a.astype('uint8')));im.paste(Image.fromarray(b.astype('uint8')),(a.shape[1],0));im.save(OUT/('step01-'+view+'-'+dest+'-'+phase+'.png'),optimize=True)
            await t.c('checkpoint.create', {'name': 'review'})
            await t.c('fx.params.set', {'effectId':fx['blur'],'frame':5,'values':{'radius':45}})
            await t.c('checkpoint.restore', {'name':'review'})
            await asyncio.sleep(.4)
            before=await capture(t,view)
            await show(t,'drawingView' if view!='drawingView' else 'cameraView');await show(t,view)
            t.check(view+' checkpoint '+str(enabled),before==await capture(t,view))
            await t.c('project.create',{'name':'New review','onUnsaved':'save'})
            await asyncio.sleep(.4);before=await capture(t,view)
            await show(t,'drawingView' if view!='drawingView' else 'cameraView');await show(t,view)
            t.check(view+' new '+str(enabled),before==await capture(t,view))
            await t.c('project.open',{'path':str(RUNTIME/'A.animpkg'),'onUnsaved':'save'})
    t.rec('viewRows',rows)
    await show(t,'cameraView');await t.c('tool.active.set',{'toolId':'grabber'})
    for dest in ('B','A'):
        await t.c('project.open',{'path':str(RUNTIME/(dest+'.animpkg')),'onUnsaved':'save'})
        await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});await t.c('fx.allEffects.set',{'enabled':True})
        x,y=map(round,await old.place(t,640));await asyncio.sleep(.4)
        view=np.asarray(Image.open(io.BytesIO(await pic(t))).convert('RGB'),dtype=np.int16)
        file=RUNTIME/(dest+'-final.png');await t.c('render.frame.run',{'frame':4,'width':640,'output':'file','path':str(file),'onConflict':'overwrite'})
        final=np.asarray(Image.open(file).convert('RGB'),dtype=np.int16);h,w=final.shape[:2];seen=view[y:y+h,x:x+w]
        mask=old.inner_mask(final);mask[:4]=False;mask[-4:]=False;mask[:,:4]=False;mask[:,-4:]=False
        off=np.abs(seen-final).max(axis=2);t.check(dest+' Camera renderer interior',int(off[mask].max())<=6,{'worst':int(off[mask].max())})
        await t.c('window.panel.set',{'panelId':'colour','visible':True,'focus':True});await asyncio.sleep(.4);await t.state(dest+' palette',compare=True)
        t.click('properties.page.cells');await asyncio.sleep(.4);t.rec(dest+'cells',t.tree('properties.cells'))
        await t.c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.4);t.rec(dest+'sheet',t.tree('xsheet'))
        await t.c('app.context.set',{'elementId':fx['blur'],'frame':4});t.click('properties.page.element');await asyncio.sleep(.3);t.rec(dest+'effect',t.tree('properties.effect'))

async def step3(t):
    for cause in ('immediate','long','undo','other'):
        await old.reopened(t,False);fx=await effect(t,'blur',{'radius':10})
        other=(await t.c('fx.create',{'type':'shake','duration':24}))['effectIds'][0]
        await t.c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.3)
        held(t,'properties.effect.radius.slider',.43)
        await t.c('fx.params.set',{'effectId':other if cause=='other' else fx,'frame':4,'values':{'amplitude':.7} if cause=='other' else {'radius':22}})
        if cause=='undo':await t.c('edit.undo',{})
        if cause=='long':await asyncio.sleep(2)
        p=await position(t);L.button(False,h=t.handle);await asyncio.sleep(.5)
        value=(await t.c('fx.params.get',{'effectId':fx,'frame':4}))['values']['radius']
        accept=cause in ('undo','other')
        t.check(cause+' release history',await position(t)==p+int(accept))
        t.check(cause+' no overwrite',value!=22 if accept else value==22)
        body=t.js(t.q('properties.effect')+'.innerText');t.rec(cause,{'radius':value,'line':body})
        if not accept:t.check(cause+' visible refusal','changed' in body.lower())
    for ratio in (.3,.6):
        p=await position(t);held(t,'properties.effect.radius.slider',ratio);L.button(False,h=t.handle);await asyncio.sleep(.05)
        t.check('quick drag '+str(ratio),await position(t)==p+1)
    old.field(t,'properties.effect.radius',17);p=await position(t)
    held(t,'properties.effect.radius.slider',.51);L.button(False,h=t.handle);await asyncio.sleep(.4)
    t.check('typed then slider',await position(t)==p+1)
    p=await position(t);held(t,'properties.effect.radius.slider',.2);L.key(0x1b,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.3)
    t.check('Escape cancels',await position(t)==p)
    t.click('properties.effect.radius.slider');p=await position(t)
    L.front(t.handle);inp=D.INPUT(type=1);inp.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(0x27,0),9,0,None);D.u32.SendInput(1,L.ctypes.byref(inp),L.ctypes.sizeof(inp));await asyncio.sleep(.4)
    t.check('held arrow no step',await position(t)==p)
    L.front(t.handle);inp.ki.dwFlags=11;D.u32.SendInput(1,L.ctypes.byref(inp),L.ctypes.sizeof(inp));await asyncio.sleep(.4)
    t.check('released arrow one step',await position(t)==p+1)

def start_drag(t,a,b):
    t.move(*a);L.button(True,h=t.handle)
    for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h=t.handle)

async def stroke(t, release=False):
    await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4})
    await t.c('tool.active.set',{'toolId':'brush'});await asyncio.sleep(.3)
    m=(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];r=t.rect('cameraView.canvas')
    a=D.c42.apply(m,-235,-100);b=D.c42.apply(m,-110,55)
    start_drag(t,[r['x']+a[0],r['y']+a[1]],[r['x']+b[0],r['y']+b[1]])
    if release:L.button(False,h=t.handle);await asyncio.sleep(.3)

async def step2(t):
    await setup_ab(t)
    for kind in ('brush fail','brush save','shadow','slider','drawing','cell','released brush'):
        await t.c('project.open',{'path':str(RUNTIME/'A.animpkg'),'onUnsaved':'save'})
        fx=await effect(t,'dropShadow' if kind=='shadow' else 'blur',{'opacity':80} if kind=='shadow' else {'radius':10})
        await t.c('project.save',{})
        p=await position(t)
        if kind.startswith('brush') or kind=='released brush':await stroke(t,kind=='released brush')
        elif kind=='slider':held(t,'properties.effect.radius.slider',.6)
        elif kind=='shadow':
            await t.c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.4)
            h=next(h for h in old.summary(t)['shadow']['handles'] if h['kind']=='corner');r=t.rect('cameraView.canvas');a=[r['x']+h['at'][0],r['y']+h['at'][1]];start_drag(t,a,[a[0]+32,a[1]+18])
        elif kind=='drawing':
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});await t.c('edit.selection.set',{'context':'staging','ids':[t.ids['Bob']]});await t.c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.4)
            m=(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];pt=D.c42.apply(m,-220,-70);r=t.rect('cameraView.canvas');a=[r['x']+pt[0],r['y']+pt[1]];start_drag(t,a,[a[0]+30,a[1]+15])
        else:
            await t.c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.4)
            row=old.rowpoint(t,t.ids['Bob']);tracks=t.rect('timeline.tracks')
            a=[tracks['x']+56,row[1]]
            t.rec('cellGeometry',{'row':row,'tracks':tracks,'from':a,'frame':4,'cellWidth':16})
            start_drag(t,a,[a[0]+32,a[1]])
        task=asyncio.create_task(L.e.run_cmd(t.t.s,'project.open',{'path':str(RUNTIME/'B.animpkg'),'onUnsaved':'fail' if kind=='brush fail' else 'save'}))
        await asyncio.sleep(.5);waiting=not task.done()
        L.button(False,h=t.handle)
        answer=await asyncio.wait_for(task,50);await asyncio.sleep(.6)
        t.rec(kind,{'waitedForRelease':waiting,'answer':answer,'beforeHistory':p,'history':await position(t),'state':await t.c('app.state.get',{})})
        if kind=='brush fail':
            t.check('held brush refuses unsaved opening','project.unsavedChanges' in json.dumps(answer));t.check('brush committed old project',await position(t)==p+1)
        else:
            t.check(kind+' opens',answer.get('status')=='ok');t.check(kind+' opened history zero',await position(t)==0)
            for view in VIEWS:
                await show(t,view);before=await capture(t,view)
                await show(t,'drawingView' if view!='drawingView' else 'cameraView');await show(t,view)
                t.check(kind+' no retained preview '+view,before==await capture(t,view))
            await show(t,'cameraView')
        p=await position(t);await stroke(t,True);t.check(kind+' next stroke works',await position(t)==p+1)

async def step4(t):
    frames=[]
    for empty in ('empty','missing'):
        for scope in (*old.TYPES,'nested'):
            await old.reopened(t,False)
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4})
            # A fresh cell replaces Bob's existing exposure only at this frame.
            if empty=='empty':await t.c('element.drawing.create',{'elementId':t.ids['Bob'],'name':'Empty','exposeFrom':4,'exposeTo':4})
            else:await t.c('cell.range.delete',{'elementIds':[t.ids['Bob']],'from':4,'to':4})
            parent=t.ids['Peg']
            for ty in (old.TYPES if scope=='nested' else [scope]):
                params={'radius':18} if ty=='blur' else {'multRed':.5} if ty=='colourTransform' else {}
                parent=(await t.c('fx.create',{'type':ty,'childIds':[parent],'duration':24,'params':params}))['effectIds'][0]
                if ty=='clipping':
                    await t.c('fx.paramElement.add',{'effectId':parent,'slot':'mask','elementIds':[t.ids['Mask']]});await t.c('element.visibility.set',{'elementIds':[t.ids['Mask']],'scope':'scene','visible':True})
            p=await position(t);before=await pic(t);await stroke(t)
            await asyncio.sleep(.4);a=await pic(t)
            sheet=await old.release_frames(t,empty+'-'+scope)
            await asyncio.sleep(.4);b=await pic(t)
            aa=np.asarray(Image.open(io.BytesIO(a)).convert('RGB'),dtype=np.int16);bb=np.asarray(Image.open(io.BytesIO(b)).convert('RGB'),dtype=np.int16)
            off=outside(aa,bb);mask=~thin_way(aa,bb)
            t.check(empty+' '+scope+' held matches released with brush edge tolerance',int(off[mask].max())<=2,{'worst':int(off[mask].max()),'over2':int((off[mask]>2).sum())})
            t.check(empty+' '+scope+' stroke visible',a!=before)
            for label,data in [('before',before),('held',a),('released',b)]:
                (RUNTIME/(empty+'-'+scope+'-'+label+'.png')).write_bytes(data)
            t.check(empty+' '+scope+' commit',await position(t)==p+1)
            # Small ordered frame strip; full frame measurements are in the JSON receipt.
            sheet.thumbnail((900,650));fp=RUNTIME/('step04-'+empty+'-'+scope+'-frames.png');sheet.save(fp,optimize=True);frames.append((empty+' '+scope,fp))
            (OUT/('step04-'+empty+'-'+scope+'.png')).unlink(missing_ok=True)
    contact(frames[:6],OUT/'step04-empty-frames.png',300)
    contact(frames[6:],OUT/'step04-missing-frames.png',300)

async def step5(t):
    fx=await effect(t,'dropShadow',{'opacity':80})
    for part,lo,hi,typed in [('x',-12,12,20),('y',-12,12,-20),('scaleX',-4,4,5),('scaleY',-4,4,-5),('skew',-80,80,85)]:
        ident='properties.effect.transform.'+part;sid=ident+'.slider';reach(t,sid)
        facts=t.js('(()=>{let e='+t.q(sid)+';return {min:+e.min,max:+e.max,step:e.step}})()');t.rec(part+'range',facts)
        t.check(part+' range',facts['min']==lo and facts['max']==hi)
        t.check(part+' step',float(facts['step'])==(1 if part=='skew' else .05))
        old.field(t,ident,typed);t.check(part+' typed beyond slider',float(t.js(t.q(ident)+'.value'))==typed)
        p=await position(t);held(t,sid,.5 if part.startswith('scale') else .63);a=await pic(t);L.button(False,h=t.handle);await asyncio.sleep(.4);b=await pic(t)
        await old.image_check(t,part,a,b);t.check(part+' one commit',await position(t)==p+1)
        if part.startswith('scale'):t.check(part+' never zero',float(t.js(t.q(ident)+'.value'))!=0)
    await old.reopened(t,False);fx=await effect(t,'dropShadow',{'opacity':80});await t.c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.4)
    handles=old.summary(t)['shadow']['handles']
    for item in [{'kind':'inside'},*handles,{'kind':'drawing'}]:
        part=item['kind'];label=part+str(item.get('index',''))
        await t.c('app.context.set',{'elementId':fx,'frame':4})
        if part=='drawing':
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});await t.c('edit.selection.set',{'context':'staging','ids':[t.ids['Bob']]});await asyncio.sleep(.3)
            m=(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];pt=D.c42.apply(m,-220,-70)
        elif part=='inside':
            corners=[h['at'] for h in handles if h['kind']=='corner'];pt=[sum(c[k] for c in corners)/4 for k in (0,1)]
        else:pt=item['at']
        r=t.rect('cameraView.canvas');a=[r['x']+pt[0],r['y']+pt[1]];p=await position(t);start=len(t.page.calls);before=await pic(t)
        start_drag(t,a,[a[0]+30,a[1]+18]);await asyncio.sleep(.2)
        t.check(label+' hold actually moves',before!=await pic(t))
        L.button(True,right=True,h=t.handle);L.button(False,right=True,h=t.handle);await asyncio.sleep(.2)
        t.check(label+' cancel opens no menu',not t.js('!!document.querySelector("[role=menu]")'))
        L.button(False,h=t.handle);await asyncio.sleep(.4)
        t.check(label+' cancel no step',await position(t)==p)
        t.check(label+' cancel restores picture',before==await pic(t))
        t.rec(label+'calls',[x for x in t.page.calls[start:] if x.get('command')])
        L.button(True,right=True,h=t.handle);L.button(False,right=True,h=t.handle);await asyncio.sleep(.3)
        t.check(label+' next right click opens menu',t.js('!!document.querySelector("[role=menu]")'));L.key(0x1b,h=t.handle)
    p=await position(t);await stroke(t);L.button(True,right=True,h=t.handle);L.button(False,right=True,h=t.handle);await asyncio.sleep(.2)
    t.check('brush secondary still held',await position(t)==p)
    L.button(False,h=t.handle);await asyncio.sleep(.4);t.check('brush release commits',await position(t)==p+1)

async def stroke_probes(t):
    sheets=[]
    for tool,scope,amplitude in [('rectangle','shake',.5),('rectangle','shake',0),('brush','shake',0),('brush','blur',0),('brush','none',0)]:
        await old.reopened(t,False)
        await t.c('element.drawing.create',{'elementId':t.ids['Bob'],'name':'Empty','exposeFrom':4,'exposeTo':4})
        if scope!='none':await effect(t,scope,{'amplitude':amplitude} if scope=='shake' else {'radius':18})
        await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});await t.c('tool.active.set',{'toolId':tool});await asyncio.sleep(.4)
        m=(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];r=t.rect('cameraView.canvas')
        a=D.c42.apply(m,-235,-100);b=D.c42.apply(m,-110,55)
        start_drag(t,[r['x']+a[0],r['y']+a[1]],[r['x']+b[0],r['y']+b[1]]);await asyncio.sleep(.5)
        heldpic=await pic(t);L.button(False,h=t.handle);await asyncio.sleep(.6);released=await pic(t)
        aa=np.asarray(Image.open(io.BytesIO(heldpic)).convert('RGB'),dtype=np.int16);bb=np.asarray(Image.open(io.BytesIO(released)).convert('RGB'),dtype=np.int16);off=outside(aa,bb);mask=~thin_way(aa,bb)
        name=tool+'-'+scope+'-'+str(amplitude);t.check(name+' held/released',int(off[mask].max())<=2,{'worst':int(off[mask].max()),'over2':int((off[mask]>2).sum()),'mappingBefore':m,'mappingAfter':(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView']})
        pa=RUNTIME/(name+'-held.png');pa.write_bytes(heldpic);pb=RUNTIME/(name+'-released.png');pb.write_bytes(released);sheets.extend([(name+' held',pa),(name+' released',pb)])
    contact(sheets,OUT/'step44-stroke-controls.png',260)

def contact(paths,target,width=300):
    from PIL import ImageDraw
    images=[]
    for name,p in paths:
        im=Image.open(p).convert('RGB');im.thumbnail((width,700));images.append((name,im))
    cols=min(5,len(images));h=max(im.height for _,im in images)+22
    out=Image.new('RGB',(cols*width,((len(images)+cols-1)//cols)*h),'white');draw=ImageDraw.Draw(out)
    for i,(name,im) in enumerate(images):
        x=i%cols*width;y=i//cols*h;out.paste(im,(x,y+22));draw.text((x+2,y+2),name,fill='black')
    out.save(target,optimize=True)
    if target.stat().st_size>=300000:out.quantize(colors=128).save(target,optimize=True)
    if target.stat().st_size>=300000:raise RuntimeError('contact capture exceeds 300 kB')

async def step6(t):
    fx=await effect(t,'blur',{'radius':20})
    t.js('''window.__reviewLabels=[];window.__reviewLabelGo=true;(()=>{function tick(now){
      if(!window.__reviewLabelGo)return;
      const e=document.querySelector('[data-tt-id="cameraView.canvas"]');
      const slider=document.querySelector('[data-tt-id="properties.effect.radius.slider"]');
      const png=e.querySelector('canvas').toDataURL();let hash=2166136261;
      for(let i=0;i<png.length;i++){hash^=png.charCodeAt(i);hash=Math.imul(hash,16777619)}
      window.__reviewLabels.push({now,value:+slider.value,pictureHash:hash>>>0,effects:JSON.parse(e.getAttribute('data-tt-value')).effects});
      requestAnimationFrame(tick)}requestAnimationFrame(tick)})()''')
    held(t,'properties.effect.radius.slider',.7);await asyncio.sleep(1)
    L.button(False,h=t.handle);await asyncio.sleep(.5)
    labels=t.js('window.__reviewLabelGo=false;window.__reviewLabels');t.rec('fallbackFrames',labels)
    t.check('fallback says updating',any('updating' in (r['effects'].get('label') or '') for r in labels))
    t.check('fallback reason returns',not 'updating' in (labels[-1]['effects'].get('label') or ''))
    final=labels[-1];bad=[r for r in labels if r['value']==final['value'] and 'updating' not in (r['effects'].get('label') or '') and r['pictureHash']!=final['pictureHash']]
    t.check('no unlabelled older picture at held value',not bad,bad)
    await t.shot('fallback','cameraView')
    # Every Properties page and each effect page, default dock and a 160-pixel float.
    ids={ty:(await t.c('fx.create',{'type':ty,'duration':24}))['effectIds'][0] for ty in old.TYPES}
    L.OUT=RUNTIME/'page-captures';L.OUT.mkdir(exist_ok=True)
    for width in (340,160):
        if width==160:
            await t.c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':120,'y':110,'width':160,'height':700}});await asyncio.sleep(.6)
            t.page=old.float_page('properties');t.handle=D.u32.FindWindowW(None,'Properties')
        pages=[x['id'] for x in t.tree('properties.page.')]
        captures=[]
        for page in pages:
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});reach(t,page);t.click(page);await asyncio.sleep(.3)
            box=t.rect('properties');t.move(box['x']+box['width']/2,min(box['bottom']-40,t.js('innerHeight')-40))
            for _ in range(20):L.front(t.handle);D.u32.mouse_event(0x0800,0,0,120,0);time.sleep(.01)
            p=await t.shot(str(width)+'-'+page,'properties');captures.append((page,p))
            for _ in range(20):L.front(t.handle);D.u32.mouse_event(0x0800,0,0,L.ctypes.c_ulong(-120),0);time.sleep(.01)
            p=await t.shot(str(width)+'-'+page+'-bottom','properties');captures.append((page+' bottom',p))
            bounds=t.js('(()=>{let root=document.querySelector("[data-tt-id=\\"properties\\"]"),rb=root.getBoundingClientRect();return [...root.querySelectorAll(".field-label,.effect-label,label")].flatMap(e=>[...e.childNodes].filter(n=>n.nodeType===3&&n.textContent.trim()).map(n=>{let r=new Range();r.selectNodeContents(n);let b=r.getBoundingClientRect();return {text:n.textContent.trim(),left:b.left,right:b.right,rootLeft:rb.left,rootRight:rb.right}}))})()')
            bad=[r for r in bounds if r['left']<r['rootLeft']-1 or r['right']>r['rootRight']+1]
            t.rec(str(width)+page+'labels',bounds);t.check(str(width)+page+' labels in panel',not bad,bad)
        for ty,ident in ids.items():
            await t.c('app.context.set',{'elementId':ident,'frame':4});reach(t,'properties.page.element');t.click('properties.page.element');await asyncio.sleep(.3)
            p=await t.shot(str(width)+'-'+ty,'properties');captures.append((ty,p))
            reach(t,'properties.effect.presets.save');p=await t.shot(str(width)+'-'+ty+'-bottom','properties');captures.append((ty+' bottom',p))
        for index,start in enumerate(range(0,len(captures),11)):
            contact(captures[start:start+11],OUT/('step06-pages-'+str(width)+'-'+str(index)+'.png'),width)
        for _,p in captures:p.unlink()
        t.out['captures']=[p for p in t.out.get('captures',[]) if (OUT/p).exists()]

async def step7(t):
    for floating in (False,True):
        if floating:
            bounds=D.wintypes.RECT();D.u32.GetWindowRect(t.mainhandle,L.ctypes.byref(bounds))
            await t.c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':bounds.right+12,'y':bounds.top,'width':340,'height':700}});await asyncio.sleep(.5)
        async def page_tool():
            if floating:
                p=old.float_page('properties');h=D.u32.FindWindowW(None,'Properties');saved=t.page,t.handle;t.page,t.handle=p,h;t.click('properties.page.toolOptions');t.page,t.handle=saved
            else:t.click('properties.page.toolOptions')
        async def page_shows():
            p=old.float_page('properties') if floating else t.page
            return p.js('!!document.querySelector("[data-tt-id=\\"properties.effect\\"]")')
        async def created(route,action):
            await page_tool();await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});before=await position(t)
            action();await asyncio.sleep(.5)
            t.check(route+' creates '+str(floating),await position(t)==before+1)
            t.check(route+' Element page '+str(floating),await page_shows())
            await t.c('edit.undo',{})
        for ty in old.TYPES:
            await created('palette '+ty,lambda ty=ty:t.click('effectTools.'+ty))
        await t.c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.4)
        t.click('timeline.add');t.rec('addMenu'+str(floating),t.tree('timeline.addMenu'));L.key(0x1b,h=t.handle)
        menu_types=list(D.TL_ADD_TYPES)
        for ty in menu_types:
            def add(ty=ty):t.click('timeline.add');t.click('timeline.addMenu.timeline.addMenu.'+ty)
            if ty in old.TYPES:await created('Timeline Add '+ty,add)
            else:
                before=await position(t);add();await asyncio.sleep(.3);t.check('Timeline Add '+ty,await position(t)==before+1);await t.c('edit.undo',{})
        for ty in old.TYPES:
            def quick(ty=ty):t.click('timeline.addEffect');t.click('timeline.addEffectMenu.timeline.addEffectMenu.'+ty)
            await created('Timeline quick effect '+ty,quick)
        for ident in ('timeline.add.drawing','timeline.add.peg','timeline.addParentPeg'):
            await t.c('edit.selection.set',{'context':'timeline','ids':[t.ids['Bob']]});await asyncio.sleep(.2)
            before=await position(t);t.click(ident);await asyncio.sleep(.3);t.check(ident,await position(t)==before+1);await t.c('edit.undo',{})
        for label in ('Colour Transform','Clipping','Drop Shadow','Blur','Shake'):
            await created('Element menu '+label,lambda label=label:D.choose_menu(['Element','Add',label]))
        for ty in old.TYPES:
            def batch(ty=ty):
                D.choose_menu(['Element','New Elements']);time.sleep(.3);t.select('timelineNewElements.type',ty);t.click('timelineNewElements.submit')
            await created('New Elements '+ty,batch)
        for ty in old.TYPES:
            def row(ty=ty):t.click('timeline.row.'+t.ids['Bob'],right=True);t.click('timeline.rowMenu.timeline.row.add.'+ty)
            await created('Timeline row '+ty,row)
        await t.c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.4)
        def header():t.click('xsheet.header.'+t.ids['Bob'],right=True);t.click('xsheet.headerMenu.xsheet.header.add.dropShadow')
        await created('Sheet header',header)
        for el in (await t.c('element.list',{}))['elements']:
            if el['type']=='drawing':await t.c('xsheet.columnWidth.set',{'elementId':el['id'],'width':40})
        def grid():
            r=t.rect('xsheet.grid');t.move(min(r['right'],t.js('innerWidth'))-12,r['y']+12);L.button(True,right=True,h=t.handle);L.button(False,right=True,h=t.handle);time.sleep(.3)
            t.rec('emptyMenu',t.tree('xsheet.gridMenu'));t.click('xsheet.gridMenu.xsheet.grid.add.dropShadow')
        await created('Sheet empty grid',grid)
        await page_tool();await t.c('fx.create',{'type':'blur','duration':24});await asyncio.sleep(.4)
        t.check('agent moves no page '+str(floating),not await page_shows())
    await t.c('app.mode.set',{'mode':'drawing'});await asyncio.sleep(.3)
    tip=t.js(t.q('effectTools.blur')+'.title');t.click('effectTools.blur');await asyncio.sleep(.3);body=t.js('document.body.innerText');t.rec('drawingMode',{'tooltip':tip,'body':body})
    t.check('tooltip tells switch','View' in tip and 'Staging Mode' in tip)
    t.check('status tells switch','View' in body and 'Staging Mode' in body)
    D.choose_menu(['View']);t.rec('viewMenuExists',D.native_item(['View','Staging Mode']) is not None);L.key(0x1b,h=t.handle)

async def active_page_probes(t):
    point=(await t.c('anim.path.point.add',{'nodeId':t.ids['Peg'],'kind':'key','frame':12,'position':{'x':.2,'y':.1,'z':0}}))['pointId']
    L.OUT=RUNTIME/'active-page-captures';L.OUT.mkdir(exist_ok=True)
    for width in (340,160):
        if width==160:
            await t.c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':120,'y':110,'width':160,'height':700}});await asyncio.sleep(.5)
            t.page=old.float_page('properties');t.handle=D.u32.FindWindowW(None,'Properties')
        caps=[]
        for page in ('cells','motionPoint','pen'):
            if page=='cells':await t.c('cell.select',{'elementIds':[t.ids['Bob']],'from':4,'to':4})
            elif page=='motionPoint':await t.c('anim.path.point.select',{'pointIds':[point]})
            reach(t,'properties.page.'+page);t.click('properties.page.'+page);await asyncio.sleep(.3)
            if page=='pen':reach(t,'pen.advanced');t.click('pen.advanced');await asyncio.sleep(.2)
            box=t.rect('properties');t.move(box['right']-8,min(box['bottom']-30,t.js('innerHeight')-30))
            for _ in range(25):L.front(t.handle);D.u32.mouse_event(0x0800,0,0,120,0);time.sleep(.01)
            p=await t.shot(str(width)+page+'top','properties');caps.append((page+' top',p))
            for _ in range(25):L.front(t.handle);D.u32.mouse_event(0x0800,0,0,L.ctypes.c_ulong(-120),0);time.sleep(.01)
            p=await t.shot(str(width)+page+'bottom','properties');caps.append((page+' bottom',p))
            bounds=t.js('''(()=>{let e=document.querySelector('[data-tt-id="properties"]'),r=e.getBoundingClientRect();return {clientWidth:e.clientWidth,scrollWidth:e.scrollWidth,viewport:innerWidth,bad:[...e.querySelectorAll('input,select,button,p,span,label')].map(n=>({id:n.dataset.ttId,text:n.textContent?.slice(0,60),rect:n.getBoundingClientRect().toJSON()})).filter(n=>n.rect.width>0&&(n.rect.left<r.left-1||n.rect.right>r.right+1))}})()''')
            t.rec(str(width)+page,bounds);t.check(str(width)+page+' nothing sideways',not bounds['bad'],bounds['bad'])
        contact(caps,OUT/('step66-pages-'+str(width)+'.png'),width)

async def cache_probes(t):
    fx=await setup_ab(t);hashes={};sheets={}
    await t.c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True})
    await t.c('xsheet.display.set',{'thumbnails':True})
    for dest in ('A','B','A','B'):
        await t.c('project.open',{'path':str(RUNTIME/(dest+'.animpkg')),'onUnsaved':'save'})
        for frame in (4,5):
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':frame})
            await t.c('cell.select',{'elementIds':[t.ids['Bob']],'from':frame,'to':frame})
            reach(t,'properties.page.cells');t.click('properties.page.cells')
            for _ in range(40):
                info=t.js('(()=>{let e=document.querySelector(\'[data-tt-id="properties.cells.preview"]\');return e&&e.complete?{src:e.src,name:e.dataset.ttValue}:null})()')
                if info:break
                await asyncio.sleep(.1)
            if not info:raise RuntimeError('Cells preview did not load')
            drawings=(await t.c('element.drawing.list',{'elementId':t.ids['Bob'],'thumbnails':96}))['drawings']
            drawing=next(d for d in drawings if any(e['from']<=frame<=e['to'] for e in d['exposures']))
            a=Image.open(io.BytesIO(base64.b64decode(info['src'].split(',')[1]))).convert('RGBA')
            b=Image.open(io.BytesIO(base64.b64decode(drawing['thumbnail']))).convert('RGBA')
            t.check(dest+' frame '+str(frame)+' Cells thumbnail matches renderer',a.size==b.size and a.tobytes()==b.tobytes())
            hashes[dest+str(frame)]=hashlib.sha256(a.tobytes()).hexdigest()
        await t.c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.5);before=await capture(t,'xsheet')
        await t.c('window.panel.set',{'panelId':'xsheet','visible':False});await t.c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.6)
        after=await capture(t,'xsheet');t.check(dest+' Sheet thumbnails match fresh panel',before==after)
        sheets[dest]=hashlib.sha256(before).hexdigest()
        await t.c('app.context.set',{'elementId':fx['blur'],'frame':4});reach(t,'properties.page.element');t.click('properties.page.element');await asyncio.sleep(.4)
        wanted=(await t.c('fx.params.get',{'effectId':fx['blur'],'frame':4}))['values']['radius']
        t.check(dest+' effect page current value',float(t.js(t.q('properties.effect.radius')+'.value'))==wanted)
        for preset in [p for p in (await t.c('fx.preset.list',{}))['presets'] if p['effectType']=='blur']:
            ident='properties.effect.presets.'+preset['id'];reach(t,ident);await asyncio.sleep(.2)
            src=t.js(t.q(ident)+'.querySelector("img").src')
            expected=(await t.c('fx.preset.get',{'presetId':preset['id'],'includeThumbnail':True}))['thumbnail']
            t.check(dest+' preset '+preset['id'],base64.b64decode(src.split(',')[1])==base64.b64decode(expected))
    t.rec('cacheHashes',hashes);t.rec('sheetHashes',sheets)
    t.check('same drawing id shows other project ink',hashes['A5']!=hashes['B5'])
    t.check('Sheet project control differs',sheets['A']!=sheets['B'])

async def fullscreen_probe(t):
    path=['View','Full Screen'];rows=[]
    for state in (True,False):
        await t.c('window.fullScreen.set',{'enabled':state});await asyncio.sleep(.7)
        before=await t.c('app.state.get',{});start=len(t.page.calls);L.key(0x7a,h=t.handle);samples=[]
        for delay in (.1,.3,.8):
            await asyncio.sleep(delay);samples.append({'delay':delay,'fullScreen':(await t.c('app.state.get',{}))['fullScreen'],'mark':D.native_checked(path)})
        row={'initial':state,'before':before['fullScreen'],'nativeEnabled':D.native_enabled(path),'foreground':int(D.u32.GetForegroundWindow()),'expectedHandle':int(t.handle),'samples':samples,'calls':[x for x in t.page.calls[start:] if x.get('command')=='window.fullScreen.set']}
        rows.append(row);t.check('F11 from '+str(state),samples[-1]['fullScreen']==(not state) and samples[-1]['mark']==(not state),row)
    t.rec('fullscreenProbe',rows)

async def remaining_menu_marks(t):
    path=['Window','Panels','Camera View']
    await show(t,'drawingView')
    for value in (True,False,True):
        await t.c('window.panel.set',{'panelId':'cameraView','visible':value});await asyncio.sleep(.4)
        t.check('Camera native agent '+str(value),D.native_checked(path)==value)
    t.click('tab.cameraView.hide');await asyncio.sleep(.4);t.check('Camera native palette',D.native_checked(path)==False)
    await t.c('keymap.set',{'commandId':'window.panel.set','params':{'panelId':'cameraView','visible':True},'keys':'F9','onConflict':'override','replaceExisting':True});await asyncio.sleep(.3)
    L.key(0x78,h=t.handle);await asyncio.sleep(.5);t.check('Camera native assigned key',D.native_checked(path)==True)
    names=['Default','Staging','Drawing','Focused drawing']
    async def marks(name,route):
        await asyncio.sleep(.5)
        got={n:D.native_checked(['Window','Workspace',n]) for n in names}
        t.check(route+' workspace '+name,all(v==(n==name) for n,v in got.items()),got)
    for name in names:
        await t.c('workspace.select',{'name':name});await marks(name,'agent')
    for name in names:
        layout=await t.c('workspace.get',{});layout['mainToolbar']={'visible':True,'items':['workspaceList']}
        await t.c('workspace.layout.set',{'layout':layout});await asyncio.sleep(.4)
        ident='mainToolbar.workspaceList'
        moves=t.js('(()=>{let e='+t.q(ident)+';return [...e.options].findIndex(o=>o.value==='+json.dumps(name)+')-e.selectedIndex})()')
        t.click(ident)
        for _ in range(abs(moves)):L.key(0x28 if moves>0 else 0x26,h=t.handle)
        L.key(0x0d,h=t.handle);await marks(name,'palette')
    for name in names:
        await t.c('keymap.set',{'commandId':'workspace.select','params':{'name':name},'keys':'F9','onConflict':'override','replaceExisting':True});await asyncio.sleep(.4)
        L.key(0x78,h=t.handle);await marks(name,'assigned key')
    await t.c('keymap.reset',{'all':True})

async def palette_and_key_sweep(t):
    refs=json.loads((OUT/'step08.json').read_text())['nativeMarkSweep']
    await t.c('keymap.reset',{'all':True})
    layout=await t.c('workspace.get',{})
    toolbar_ids={r['params']['toolbarId'] for r in refs if r['command']=='window.toolbar.set' and r['params'].get('toolbarId')!='main'}
    for arrangement in (layout,layout['fullScreen']):
        have={p['id'] for p in arrangement['toolPalettes']}
        arrangement['toolPalettes'].extend({'id':name,'visible':False,'floating':False} for name in sorted(toolbar_ids-have))
    await t.c('workspace.layout.set',{'layout':layout});await asyncio.sleep(.4)
    path=['View','Staging Display','Effects in Views']
    for want in (False,True):
        t.click('effectTools.allEffects');await asyncio.sleep(.3)
        t.check('Effects palette '+str(want),D.native_checked(path)==want and (await t.c('fx.allEffects.get',{}))['enabled']==want)
    # The customizable main toolbar supplies the ordinary no-parameter toggle buttons.
    for item in refs:
        params=item['params'];cid=item['command']
        if len(params)!=1 or not isinstance(next(iter(params.values())),bool):continue
        layout=await t.c('workspace.get',{});layout['mainToolbar']={'visible':True,'items':[cid]};layout['fullScreen']['mainToolbar']={'visible':True,'items':[cid]}
        await t.c('workspace.layout.set',{'layout':layout});await asyncio.sleep(.25)
        ident='mainToolbar.'+cid
        if t.js(t.q(ident)+'.disabled'):
            t.rec(cid+'paletteUnavailable',t.js(t.q(ident)+'.title'));continue
        before=D.native_checked(list(item['path']));t.click(ident);await asyncio.sleep(.4 if cid!='window.fullScreen.set' else 1.2)
        t.check('custom palette '+str(item['path']),D.native_checked(list(item['path']))==(not before))
    await t.c('window.fullScreen.set',{'enabled':False});await asyncio.sleep(.7)
    await t.c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});await t.c('tool.active.set',{'toolId':'paint'});await asyncio.sleep(.4)
    reach(t,'properties.page.toolOptions');t.click('properties.page.toolOptions');await asyncio.sleep(.3)
    for mode,label in [('off','Off'),('small','Small'),('medium','Medium'),('large','Large')]:
        t.select('toolOptions.gapClosing',mode);t.check('gap palette '+mode,D.native_checked(['Colour','Auto Close Gap',label]))
    # Assign a real key to each remaining command reference in this isolated user directory.
    for item in refs:
        cid=item['command'];params=item['params'];path=list(item['path'])
        opposite={k:(not v if isinstance(v,bool) else v) for k,v in params.items()}
        radio=not any(isinstance(v,bool) for v in params.values())
        if radio:
            other=next((r for r in refs if r['command']==cid and r['params']!=params),None)
            if other:opposite=other['params']
        await t.c(cid,opposite)
        await t.c('keymap.set',{'commandId':cid,'params':params,'keys':'F9','onConflict':'override','replaceExisting':True});await asyncio.sleep(.8 if cid=='window.fullScreen.set' else .3)
        L.key(0x78,h=t.handle);await asyncio.sleep(1.2)
        want=next((v for v in params.values() if isinstance(v,bool)),True)
        t.check('assigned key '+str(item['path']),D.native_checked(path)==want)
    await t.c('keymap.reset',{'all':True})

async def toolbar_key_probe(t):
    await t.c('keymap.reset',{'all':True})
    layout=await t.c('workspace.get',{})
    for a in (layout,layout['fullScreen']):
        a['toolPalettes']=[{'id':name,'visible':False,'floating':False} for name in ('drawingTools','animationTools','boneTools','effectTools','soundTools')]
    await t.c('workspace.layout.set',{'layout':layout});rows=[]
    for fs in (False,True):
        await t.c('window.fullScreen.set',{'enabled':fs});await asyncio.sleep(.8)
        for toolbar,label in [('drawingTools','Drawing Tools'),('animationTools','Animation Tools'),('boneTools','Bone Tools'),('effectTools','Effect Tools'),('soundTools','Sound Tools')]:
            await t.c('window.toolbar.set',{'toolbarId':toolbar,'visible':False});await t.c('keymap.set',{'commandId':'window.toolbar.set','params':{'toolbarId':toolbar,'visible':True},'keys':'F9','onConflict':'override','replaceExisting':True});await asyncio.sleep(.5)
            path=['Window','Tool Palettes',label];start=len(t.page.calls);before=D.native_checked(path)
            L.key(0x78,h=t.handle);await asyncio.sleep(1)
            after=D.native_checked(path);current=await t.c('workspace.get',{})
            row={'fullScreen':fs,'toolbar':toolbar,'before':before,'after':after,'enabled':D.native_enabled(path),'foreground':int(D.u32.GetForegroundWindow()),'expectedHandle':int(t.handle),'layout':current,'calls':[x for x in t.page.calls[start:] if x.get('command')=='window.toolbar.set']}
            rows.append(row);t.check('toolbar key '+toolbar+' fullscreen '+str(fs),after==True,row)
    t.rec('toolbarKeyProbe',rows)
    await t.c('keymap.reset',{'all':True})

@contextlib.asynccontextmanager
async def second_agent(t):
    disc=json.loads((RUNTIME/f'step{t.n:02}'/'discovery.json').read_text())
    async with contextlib.AsyncExitStack() as stack:
        client=await stack.enter_async_context(L.e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+disc['token']},timeout=60))
        streams=await stack.enter_async_context(L.e.streamable_http_client(disc['endpoint'],http_client=client))
        from mcp import types
        async def roots(ctx):return types.ListRootsResult(roots=[types.Root(uri=Path(__file__).resolve().parents[2].as_uri(),name='review')])
        session=await stack.enter_async_context(L.e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await session.initialize()
        yield D.Table(session,None,RUNTIME,RUNTIME)

async def step8(t):
    fx=await effect(t,'blur',{'radius':10})
    preset=next(p for p in (await t.c('fx.preset.list',{}))['presets'] if p['effectType']=='blur' and p['source']=='builtin')
    ident='properties.effect.presets.'+preset['id'];reach(t,ident);t.click(ident,right=True);await asyncio.sleep(.3)
    rows=t.tree('properties.effect.presets.contextMenu');t.rec('builtInMenu',rows)
    rename=next(r for r in rows if r['id'].endswith('.rename'))
    t.check('built-in Rename disabled',rename['ariaDisabled']=='true' or rename['disabled']);t.check('built-in Rename reason',bool(rename['title']) or 'built-in' in rename['text'].lower())
    L.key(0x1b,h=t.handle)
    own=(await t.c('fx.preset.create',{'name':'Round 2 own','effectId':fx,'onConflict':'replace'}))['presetId']
    ident=None
    for _ in range(50):
        choices=[r['id'] for r in t.tree('properties.effect.presets.') if r['text']=='Round 2 own']
        if choices:ident=choices[0];break
        await asyncio.sleep(.1)
    if ident is None:raise RuntimeError('Own preset not in the displayed grid after creation')
    reach(t,ident);t.click(ident,right=True);await asyncio.sleep(.3)
    rename=next(r for r in t.tree('properties.effect.presets.contextMenu') if r['id'].endswith('.rename'))
    t.check('own Rename enabled',rename['ariaDisabled']!='true' and not rename['disabled']);L.key(0x1b,h=t.handle)
    for at in (0,1):
        held(t,'properties.effect.radius.slider',at);L.button(False,h=t.handle);await asyncio.sleep(.3)
        t.check('slider end '+str(at),(await t.c('fx.params.get',{'effectId':fx,'frame':4}))['values']['radius']==100*at)
        t.rec('sliderStyle'+str(at),t.js('(()=>{let e='+t.q('properties.effect.radius.slider')+',s=getComputedStyle(e);return {value:e.value,paddingLeft:s.paddingLeft,paddingRight:s.paddingRight}})()'))
        style=t.out['sliderStyle'+str(at)];t.check('range padding zero '+str(at),style['paddingLeft']=='0px' and style['paddingRight']=='0px')
        await t.shot('thumb-'+str(at),'properties')
    await old.run_case(t,19)
    # Snapshot the native menu tree to inventory all marked items and their actual command references.
    env=await L.e.tree(t.t.s)
    def walk(n,path=()):
        label=n.get('label') or n.get('name') or '';p=(*path,label) if label and n.get('role') in ('menu','menuitem') else path
        if 'checked' in n and n.get('role')=='menuitem':yield {'path':p,**{k:v for k,v in n.items() if k!='children'}}
        for ch in n.get('children',[]):yield from walk(ch,p)
    root=(env.get('result') or {}).get('root') or {}
    inventory=list(walk(root));t.rec('nativeMarkedInventory',inventory)
    sweep=[]
    for item in inventory:
        if not item.get('enabled') or not item.get('command'):continue
        ref=item['command'];cid=ref['commandId'];params=ref.get('params') or {}
        if cid=='workspace.select':continue
        if cid=='window.panel.set' and params.get('panelId') in VIEWS and not params.get('visible',True):
            await show(t,'drawingView' if params['panelId']!='drawingView' else 'cameraView')
        answer=await L.e.run_cmd(t.t.s,cid,params);await asyncio.sleep(.15)
        got=await L.e.tree(t.t.s);fresh=next((r for r in walk((got.get('result') or {}).get('root') or {}) if r.get('id')==item.get('id')),None)
        want=next((params[k] for k in ('enabled','visible','value') if isinstance(params.get(k),bool)),True)
        native_path=[p.replace('&','').split('\t')[0].rstrip('\u2026.').strip() for p in item['path']]
        try:
            native=D.native_item(native_path);actual=bool(D.u32.GetMenuState(native[0],native[1],0x400)&8)
        except Exception as ex:actual=None
        row={'path':item['path'],'command':cid,'params':params,'status':answer.get('status'),'expected':want,'model':fresh.get('checked') if fresh else None,'native':actual}
        sweep.append(row)
        if answer.get('status')=='ok':t.check('agent native mark '+str(item['path']),actual==want,row)
        else:row['refusal']=answer.get('error')
        if answer.get('status')!='ok':continue
        controls=t.js('''[...document.querySelectorAll('button[data-tt-command],input[type=checkbox][data-tt-command]')].filter(e=>!e.disabled).map(e=>({id:e.dataset.ttId,command:e.dataset.ttCommand,params:e.dataset.ttParams||'{}',rect:e.getBoundingClientRect().toJSON()})).filter(e=>e.id&&e.rect.width>0&&e.rect.y>=0&&e.rect.bottom<=innerHeight)''')
        choices=[]
        for control in controls:
            if control['command']!=cid:continue
            cp=json.loads(control['params'])
            if set(cp)!=set(params):continue
            if any(not isinstance(v,bool) and cp[k]!=v for k,v in params.items()):continue
            choices.append(control)
        if choices:
            control=choices[0];before=D.native_checked(native_path)
            try:
                t.click(control['id']);await asyncio.sleep(.2);after=D.native_checked(native_path)
                row['palette']={'control':control['id'],'before':before,'after':after}
                want_palette=not before if any(isinstance(v,bool) for v in params.values()) else True
                t.check('palette native mark '+str(item['path']),after==want_palette,row['palette'])
            except RuntimeError as ex:row['palette']={'cause':str(ex)}
        else:row['palette']={'cause':'No enabled, visible palette button has this command and parameter keys in this workspace.'}
        shortcut=item.get('shortcut')
        if shortcut:
            names=shortcut.split('+');mods=[];vk=None
            for name in names:
                if name in ('Primary','Ctrl','Control'):mods.append(0x11)
                elif name=='Shift':mods.append(0x10)
                elif name in ('Alt','Option'):mods.append(0x12)
                elif len(name)==1:vk=ord(name.upper())
                elif name.startswith('F') and name[1:].isdigit():vk=0x6f+int(name[1:])
                else:vk={'Space':0x20,'Tab':9,'Enter':13,'Escape':27,'Home':0x24,'End':0x23,'Left':0x25,'Right':0x27}.get(name)
            if vk is not None:
                await asyncio.sleep(.7)
                before=D.native_checked(native_path);L.key(vk,*mods,h=t.handle);await asyncio.sleep(1.2);after=D.native_checked(native_path)
                row['key']={'shortcut':shortcut,'before':before,'after':after}
                want_key=not before if any(isinstance(v,bool) for v in params.values()) else True
                t.check('key native mark '+str(item['path']),after==want_key,row['key'])
            else:row['key']={'cause':'Shortcut key spelling is unsupported by this scan-code harness.','shortcut':shortcut}
        else:row['key']={'cause':'This native item has no assigned key.'}
    t.rec('nativeMarkSweep',sweep)

async def step9(t):
    fx=await setup_ab(t)
    await t.c('project.open',{'path':str(RUNTIME/'A.animpkg'),'onUnsaved':'save'})
    parent=fx['blur']
    for _ in range(6):
        parent=(await t.c('fx.create',{'type':'blur','childIds':[parent],'duration':24,'params':{'radius':36}}))['effectIds'][0]
    await t.c('project.save',{})
    t.js('window.__reviewTicks=[];window.__reviewTicking=true;(()=>{let prev=performance.now();function tick(now){if(!window.__reviewTicking)return;window.__reviewTicks.push(now-prev);prev=now;requestAnimationFrame(tick)}requestAnimationFrame(tick)})()')
    render_time={}
    async def large_render():
        answer=await t.c('render.frame.run',{'frame':4,'width':8000,'output':'file','path':str(RUNTIME/'large.png'),'onConflict':'overwrite'})
        render_time['answered']=time.perf_counter()
        return answer
    async with second_agent(t) as opener:
        task=asyncio.create_task(large_render())
        await asyncio.sleep(.04)
        start=time.perf_counter();await opener.cmd('project.open',{'path':str(RUNTIME/'B.animpkg'),'onUnsaved':'fail'});open_time=time.perf_counter();opened=open_time-start
        # A second caller must be answered during any replacement work.
        responses=[]
        while not task.done():
            start=time.perf_counter();await opener.cmd('app.state.get',{});responses.append(time.perf_counter()-start);await asyncio.sleep(.05)
        answer=await task;t.rec('largeAnswer',answer)
    ticks=t.js('window.__reviewTicking=false;window.__reviewTicks')
    t.rec('largeResponsiveness',{'openSeconds':opened,'renderAfterOpen':render_time['answered']>=open_time,'longestFrameMs':max(ticks),'longestStateReadSeconds':max(responses,default=0),'samples':len(responses),'timingsIndicative':'Another checkout may compile on this machine.'})
    if render_time['answered']<open_time:raise RuntimeError('The large render completed before the opening; replacement was not exercised.')
    await t.c('render.frame.run',{'frame':4,'width':640,'output':'file','path':str(RUNTIME/'B-small.png'),'onConflict':'overwrite'})
    large=Image.open(RUNTIME/'large.png').convert('RGB');small=Image.open(RUNTIME/'B-small.png').convert('RGB');a=np.asarray(large.resize(small.size,Image.Resampling.LANCZOS),dtype=np.int16);b=np.asarray(small,dtype=np.int16);mask=old.inner_mask(b)
    diff=np.abs(a-b).max(axis=2);t.rec('largePixels',{'dimensions':list(large.size),'worstInterior':int(diff[mask].max()),'over6':int((diff[mask]>6).sum())})
    t.check('large picture is B interior',int((diff[mask]>6).sum())==0)
    await playback_probe(t)

async def playback_probe(t):
    await old.reopened(t,False)
    fx=await effect(t,'blur',{'radius':{'keyframes':[{'frame':1,'value':4},{'frame':24,'value':36}]}})
    shake=(await t.c('fx.create',{'type':'shake','childIds':[fx],'params':{'amplitude':.5,'waveTime':8},'duration':8}))['effectIds'][0]
    await t.c('anim.loop.set',{'nodeId':shake,'loops':3})
    await t.c('fx.create',{'type':'dropShadow','childIds':[shake],'params':{'opacity':70},'duration':24})
    await t.c('app.context.set',{'elementId':fx,'frame':1});t.click('properties.page.element');await t.c('playback.loop.set',{'enabled':True})
    t.js('window.__reviewPlaybackTicks=[];window.__reviewPlaying=true;(()=>{let prev=performance.now();function tick(now){if(!window.__reviewPlaying)return;window.__reviewPlaybackTicks.push(now-prev);prev=now;requestAnimationFrame(tick)}requestAnimationFrame(tick)})()')
    before=await pic(t);start=len(t.page.calls);await t.c('playback.start',{'fromFrame':1});await asyncio.sleep(.25);rows=[]
    for _ in range(8):
        rows.append({'state':await t.c('playback.state.get',{}),'page':t.js(t.q('properties.effect.radius')+'.value')});await asyncio.sleep(.25)
    during=await pic(t);calls=t.page.calls[start:];await t.c('playback.stop',{});await asyncio.sleep(.3)
    ticks=t.js('window.__reviewPlaying=false;window.__reviewPlaybackTicks');ticks=sorted(ticks)
    t.rec('playback',{'samples':rows,'displayCallbackMs':{'n':len(ticks),'p50':ticks[len(ticks)//2],'p95':ticks[int(len(ticks)*.95)],'max':max(ticks)},'timingsIndicative':'Another checkout may compile on this machine.'})
    t.check('playback page still',len({r['page'] for r in rows})==1)
    t.check('playback no parameter reads',not any(x.get('command') in ('fx.get','fx.params.get') for x in calls))
    t.check('animated blur, looped shake and shadow picture changes',before!=during)

async def step10(t):
    for ty in old.TYPES:
        await old.reopened(t,False);fx=await effect(t,ty)
        if ty=='clipping':
            await t.c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.4)
            row=old.rowpoint(t,fx);tracks=t.rect('timeline.tracks');a=[tracks['x']+56,row[1]];p=await position(t);t.drag(a,[a[0]+32,a[1]])
        else:
            p=await position(t);held(t,'properties.effect.'+old.SLIDERS[ty]+'.slider',.4);L.button(False,h=t.handle);await asyncio.sleep(.3)
        t.check(ty+' drag one step',await position(t)==p+1);await t.c('edit.undo',{});t.check(ty+' undo',await position(t)==p)
        presets=[p for p in (await t.c('fx.preset.list',{}))['presets'] if p['effectType']==ty]
        if presets:
            ident='properties.effect.presets.'+presets[0]['id'];reach(t,ident);t.click(ident);await asyncio.sleep(.3);t.check(ty+' preset applied',any(x.get('command')=='fx.preset.apply' for x in t.page.calls))
    await t.c('tool.active.set',{'toolId':'grabber'});await t.c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.3)
    before=await pic(t);await t.c('project.saveAs',{'path':str(RUNTIME/'last.animpkg'),'onExists':'overwrite'});await t.c('project.open',{'path':str(RUNTIME/'last.animpkg'),'onUnsaved':'fail'});await asyncio.sleep(.6)
    t.check('saved reopened same picture',before==await pic(t))
    await colour_over_effect(t,fx)

async def colour_over_effect(t,fx):
    layout={'centralPanel':'cameraView','corners':'sides','docks':{'left':[{'tabs':['colour'],'current':'colour','size':240}],'right':[{'tabs':['properties'],'current':'properties','size':340}]},'floating':[],'toolPalettes':[{'id':'effectTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
    await t.c('workspace.layout.set',{'layout':layout})
    await t.c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.6)
    reach(t,'properties.page.element');t.click('properties.page.element');await asyncio.sleep(.4)
    t.rec('editorBackgroundState',await t.c('app.state.get',{}));t.rec('editorBackgroundPage',t.tree('properties'))
    t.check('effect page behind colour editor',t.js('!!'+t.q('properties.effect')))
    ident='colour.swatch.'+t.out['colours']['Bob'];t.click(ident,double=True);await t.editor_close();t.check('colour editor closes over effect page',t.js('!!'+t.q('properties.effect')))

async def run_case(t,n):
    if n==1:await step1(t)
    elif n==2:await step2(t)
    elif n==3:await step3(t)
    elif n==4:await step4(t)
    elif n==5:await step5(t)
    elif n==6:await step6(t)
    elif n==7:await step7(t)
    elif n==8:await step8(t)
    elif n==9:await step9(t)
    elif n==10:await step10(t)
    elif n==44:await stroke_probes(t)
    elif n==66:await active_page_probes(t)
    elif n==101:await cache_probes(t)
    elif n==88:await fullscreen_probe(t)
    elif n==110:
        fx=await effect(t,'blur');await colour_over_effect(t,fx)
    elif n==81:await remaining_menu_marks(t)
    elif n==99:await playback_probe(t)
    elif n==82:await palette_and_key_sweep(t)
    elif n==83:await toolbar_key_probe(t)
    else:raise RuntimeError('round 2 step not yet implemented '+str(n))
