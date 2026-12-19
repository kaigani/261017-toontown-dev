import asyncio,time,json,io
from run import L,D,ROOT,RUNTIME,OUT,reach,shot,position,float_page,file_path,native_menu,fast_click,fresh_session

async def run(t,n):
    t.rec('controls',t.tree('properties.effect'))
    t.rec('tools',t.tree('effectTools'))
    t.rec('timeline',t.tree('timeline'))
    if n==1:await shot(t,'initial')
    if n==1:
        for route in ('tools','add','addEffect','native'):
            for ty,kind,default in [('particleNature','natureParticles','rain'),('particleImpact','actionParticles','shatter')]:
                before={a['id'] for a in (await t.c('element.list',{}))['elements']};p=await position(t)
                if route=='tools':t.click('effectTools.'+kind)
                elif route=='native':
                    handle=D.u32.GetMenu(t.handle)
                    for label in ('Element','Add','Particle Nature' if ty=='particleNature' else 'Particle Impact'):
                        labels=D.menu_labels(handle);i=labels.index(label);r=D.wintypes.RECT()
                        if not D.u32.GetMenuItemRect(t.handle,handle,i,L.ctypes.byref(r)):raise RuntimeError('native menu item rectangle absent: '+label)
                        L.move_screen((r.left+r.right)//2,(r.top+r.bottom)//2,h=t.handle);L.button(True,h=t.handle);L.button(False,h=t.handle);time.sleep(.35)
                        handle=D.u32.GetSubMenu(handle,i)
                else:
                    t.click('timeline.'+route);t.click('timeline.'+route+'Menu.timeline.'+route+'Menu.'+ty)
                await asyncio.sleep(.7)
                new=[a for a in (await t.c('element.list',{}))['elements'] if a['id'] not in before and a['type'] in ('particleNature','particleImpact')]
                t.check(route+' '+ty+' creates exactly one',len(new)==1,new)
                if len(new)!=1:raise RuntimeError('creation did not produce one element')
                el=new[0];fx=await t.c('fx.get',{'effectId':el['id']});state=await t.c('app.state.get',{})
                t.rec(route+ty,{'fx':fx,'app':state,'page':t.tree('properties.effect.block.place'),'row':t.tree('timeline.row.'+el['id'])})
                t.check(route+' '+ty+' default',fx['blocks'][0]['type']==default)
                t.check(route+' '+ty+' current',state['element']['id']==el['id'])
                t.check(route+' '+ty+' page',bool(t.tree('properties.effect.block.place')))
                t.check(route+' '+ty+' one history step',await position(t)==p+1)
                L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4)
                t.check(route+' '+ty+' undo', {a['id'] for a in (await t.c('element.list',{}))['elements']}==before)
        def menus(h):
            return [{'label':label,'children':menus(D.u32.GetSubMenu(h,i)) if D.u32.GetSubMenu(h,i) else []} for i,label in enumerate(D.menu_labels(h))]
        t.rec('nativeMenu',menus(D.u32.GetMenu(t.handle)))
    elif n in (2,3,103,203):
        import numpy as np
        from PIL import Image,ImageDraw
        await t.c('element.visibility.set',{'elementIds':[t.ids['Nature'],t.ids['Action']],'scope':'scene','visible':False})
        presets={'Snow':'builtin.snow.light','Rain':'builtin.rain.normal','Fog':'builtin.fog.normal','Autumn Leaves':'builtin.snow.leaves','Blast':'builtin.explosion.blast.normal','Flame':'builtin.fire.flame.normal','Fireworks':'builtin.explosion.fireworks.normal','Bubbles':'builtin.magic.bubbles.normal','Glass small':'builtin.shatter.glass.small'}
        scopes={'Blur':[('blur',{'radius':8})],'Clip content':[('clipping',{})],'Clip mask':[('clipping',{})],'Shadow':[('dropShadow',{'colour':'#203050FF','opacity':60})],'Colour':[('colourTransform',{'multAlpha':.5,'flatten':False})],'Flatten':[('colourTransform',{'multAlpha':.5,'flatten':True})],'Shake':[('shake',{'axis':'xy','amplitude':.6,'waveTime':8})],'Peg':[],'Nest':[('clipping',{}),('blur',{'radius':4}),('dropShadow',{'colour':'#203050FF','opacity':60})]}
        cases=list(presets) if n==2 else list(scopes);rows=[];t.rec('pictureComparisons',rows)
        for index,label in enumerate(cases):
            if n==103 and index<7:continue
            if n==203 and index<2:continue
            preset=presets[label] if n==2 else presets['Snow'];ty=preset.split('.')[1]
            fx=(await t.c('fx.create',{'type':'natureParticles' if ty in ('snow','rain','fog') else 'actionParticles','name':label,'startFrame':1,'duration':96}))['effectIds'][0]
            await t.c('element.parent.remove',{'elementIds':[fx]});await t.c('element.visibility.set',{'elementIds':[fx],'scope':'scene','visible':True})
            bid=(await t.c('fx.block.get',{'effectId':fx,'frame':1}))['id'];await t.c('fx.preset.apply',{'presetId':preset,'effectId':fx,'blockId':bid})
            await t.c('fx.block.set',{'blockId':bid,'values':{'duration':96}})
            made=[fx]
            if n!=2:
                for kind,params in scopes[label]:
                    mask=t.ids['Bob'];children=[fx]
                    if kind=='clipping':
                        shape=(await t.c('element.create',{'type':'drawing','name':'Scope shape '+label}))['elementIds'][0];await t.c('element.parent.remove',{'elementIds':[shape]})
                        await t.c('element.drawing.create',{'elementId':shape,'name':'1','exposeFrom':1,'exposeTo':96})
                        box=(-2400,-1600,2400,1600) if label=='Clip mask' else (-300,-200,340,180)
                        r=await t.c('draw.rectangle.add',{'elementId':shape,'frame':1,'from':{'x':box[0],'y':box[1]},'to':{'x':box[2],'y':box[3]},'layer':'new','thickness':2});await t.c('colour.paint.apply',{'objectIds':r['zoneIds'],'colourId':t.cols['Bob']})
                        mask=shape
                        if label=='Clip mask':children=[shape];mask=fx
                    outer=(await t.c('fx.create',{'type':kind,'childIds':children if len(made)==1 else [made[-1]],'startFrame':1,'duration':96,'params':params}))['effectIds'][0]
                    await t.c('element.parent.remove',{'elementIds':[outer]});await t.c('element.visibility.set',{'elementIds':[outer],'scope':'scene','visible':True})
                    if kind=='clipping':await t.c('fx.paramElement.add',{'effectId':outer,'slot':'mask','elementIds':[mask]})
                    made.append(outer)
                if label=='Peg':
                    peg=(await t.c('element.create',{'type':'peg','name':'Turned mirrored'}))['elementIds'][0]
                    await t.c('element.parent.set',{'elementIds':[fx],'parentId':peg});await t.c('anim.transform.set',{'nodeIds':[peg],'target':'static','rotation':25,'scale':{'x':-1.2,'y':.8}});made.append(peg)
            sheet=Image.new('RGB',(1440,9*157),(235,235,235));draw=ImageDraw.Draw(sheet)
            k=0
            for width in (640,960,2560):
                await t.c('view.transform.reset',{'viewId':'cameraView'})
                await asyncio.sleep(.2);summary=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)');frame=summary['cameraFrame']
                await t.c('view.zoom.set',{'viewId':'cameraView','zoom':width/(frame[1][0]-frame[0][0])});await asyncio.sleep(.4)
                for f in (1,24,60):
                    await t.c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.6)
                    raw=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));seen=Image.open(io.BytesIO(raw)).convert('RGB')
                    summary=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)');(x0,y0),(x1,y1)=summary['cameraFrame']
                    p=RUNTIME/f'picture-{n}-{index}-{width}-{f}.png'
                    await t.c('render.frame.run',{'frame':f,'width':width,'output':'file','path':str(p),'onConflict':'overwrite'})
                    want=Image.open(p).convert('RGB');cw,ch=seen.size
                    left=max(0,round(x0)+3);top=max(0,round(y0)+3);right=min(cw,round(x1)-3);bottom=min(ch,round(y1)-3)
                    a=seen.crop((left,top,right,bottom));b=want.crop((left-round(x0),top-round(y0),right-round(x0),bottom-round(y0)))
                    delta=np.abs(np.asarray(a,dtype=int)-np.asarray(b,dtype=int)).max(axis=2)
                    rows.append({'case':label,'width':width,'frame':f,'meanAllPixels':round(float(delta.mean()),3),'max':int(delta.max()),'settled':summary.get('particles'),'crop':[left,top,right,bottom]})
                    for j,im in enumerate((a,b)):
                        im.thumbnail((700,132));sheet.paste(im,(j*720,k*157+23))
                    draw.text((2,k*157+2),f'{label}, {width}px, frame {f}: Camera left; final right',fill=(0,0,0));k+=1
            p=OUT/f'step{2 if n==2 else 3:02}-{index+1:02}.jpg';sheet.save(p,quality=64,optimize=True)
            if p.stat().st_size>=300000:sheet.save(p,quality=40,optimize=True)
            t.out.setdefault('captures',[]).append(p.name)
            await t.c('element.visibility.set',{'elementIds':[made[-1]],'scope':'scene','visible':False})
        t.rec('pictureComparisons',rows)
    elif n in (4,104):
        from PIL import Image
        import numpy as np
        fx=t.ids['Nature'];made=[]
        spriteColour=(await t.c('colour.swatch.create',{'paletteId':(await t.c('colour.palette.list',{}))['palettes'][0]['id'],'name':'Sprite Colour','kind':'solid','value':{'rgba':'#DC283CFF'}}))['colourId'];spriteCols=[spriteColour,t.cols['Bob'],t.cols['Ink']]
        await t.c('element.collapsed.set',{'elementIds':[t.ids['Action']],'collapsed':True})
        for i in range(3):
            el=(await t.c('element.create',{'type':'drawing','name':'Sprite '+str(i+1)}))['elementIds'][0]
            await t.c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':96})
            r=await t.c('draw.rectangle.add',{'elementId':el,'frame':1,'from':{'x':-12-i*2,'y':-12},'to':{'x':12,'y':12+i*2},'layer':'new','thickness':2})
            await t.c('colour.paint.apply',{'objectIds':r['zoneIds'],'colourId':spriteCols[i]});made.append(el)
        els=(await t.c('element.list',{}))['elements'];slot=next(x['id'] for x in els if x.get('parentId')==fx and x['type']=='effectParameter')
        for el in made:
            a='timeline.row.'+el;b='timeline.row.'+slot;reach(t,a);reach(t,b)
            t.drag(t.centre(a),t.centre(b));els=(await t.c('element.list',{}))['elements']
            parent=next(x.get('parentId') for x in els if x['id']==el);t.check('sprite drop '+el,parent==slot,parent)
            if parent!=slot:raise RuntimeError('real row drop did not attach to Sprites')
        await t.c('app.context.set',{'elementId':fx,'frame':24});await asyncio.sleep(.5)
        reach(t,'properties.effect.spriteSetId');t.rec('customSet',t.tree('properties.effect.spriteSetId'));t.check('set disabled with three',t.js(t.q('properties.effect.spriteSetId')+'.disabled') and '3' in t.js(t.q('properties.effect.spriteSetId')+'.title'))
        await t.c('fx.block.set',{'blockId':t.blocks[0]['id'],'values':{'simulationStart':-200}});await asyncio.sleep(.7)
        before=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}))
        await t.c('app.context.set',{'elementId':made[0],'frame':1});await t.c('window.panel.set',{'panelId':'drawingView','visible':True,'focus':True});await t.c('view.active.set',{'viewId':'drawingView'});await t.c('tool.active.set',{'toolId':'brush'});await asyncio.sleep(.5)
        r=t.rect('drawingView.canvas');p=await position(t);t.drag([r['x']+r['width']*.48,r['y']+r['height']*.48],[r['x']+r['width']*.55,r['y']+r['height']*.55]);t.check('sprite drawing stroke committed',await position(t)==p+1)
        await t.c('window.panel.set',{'panelId':'cameraView','visible':True,'focus':True});await t.c('view.active.set',{'viewId':'cameraView'});await t.c('app.context.set',{'elementId':fx,'frame':24});await asyncio.sleep(.8)
        after=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));t.check('sprite drawing edit reaches particles',before!=after)
        await t.c('colour.editor.open',{'colourId':spriteColour});await asyncio.sleep(.7);saved=t.page,t.handle;t.page=D.Cdp(D.CDP_PORT,surface='colourEditor');t.handle=D.u32.FindWindowW(None,'Colour Editor');L.front(t.handle)
        t.click('colourEditor.axis.b');r=t.rect('colourEditor.slider');v=t.js('({v:document.querySelector("[data-tt-id=colourEditor\\.slider]")?.value})') if False else t.js(t.q('colourEditor.slider')+'.value');fraction=float(v)/255
        if r['height']>r['width']:a=[r['x']+r['width']/2,r['y']+8+(r['height']-16)*(1-fraction)];b=[a[0],r['y']+r['height']*.2]
        else:a=[r['x']+8+(r['width']-16)*fraction,r['y']+r['height']/2];b=[r['x']+r['width']*.8,a[1]]
        t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12)
        await asyncio.sleep(.8);held=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));t.check('held colour reaches particles',held!=after)
        L.button(False,h=t.handle);t.click('colourEditor.ok');t.page,t.handle=saved;await asyncio.sleep(.8);released=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));a=np.asarray(Image.open(io.BytesIO(held)).convert('RGB'),dtype=int);b=np.asarray(Image.open(io.BytesIO(released)).convert('RGB'),dtype=int);off=np.abs(a-b).max(axis=2);t.check('held colour equals committed particles',int(off.max())<=1,{'worst':int(off.max()),'over1':int((off>1).sum())});await shot(t,'sprites')
        for el in made:await t.c('element.parent.remove',{'elementIds':[el]})
        await t.c('app.context.set',{'elementId':fx,'frame':24});await asyncio.sleep(.5);reach(t,'properties.effect.spriteSetId');t.check('set enabled after detach',not t.js(t.q('properties.effect.spriteSetId')+'.disabled'))
    elif n in (204,304):
        fx=t.ids['Nature'];made=[]
        for i in range(3):
            el=(await t.c('element.create',{'type':'drawing','name':'Remove sprite '+str(i)}))['elementIds'][0];await t.c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':96});await t.c('draw.rectangle.add',{'elementId':el,'frame':1,'from':{'x':-10,'y':-10},'to':{'x':10,'y':10},'layer':'new'});made.append(el)
        await t.c('fx.paramElement.add',{'effectId':fx,'slot':'sprites','elementIds':made});await t.c('element.collapsed.set',{'elementIds':[t.ids['Action']],'collapsed':True});await t.c('edit.selection.set',{'context':'timeline','ids':made});await asyncio.sleep(.5);row='timeline.row.'+made[0];reach(t,row);t.click(row,right=True);ident='timeline.rowMenu.timeline.row.detach';reach(t,ident);t.click(ident);await asyncio.sleep(.5)
        els=(await t.c('element.list',{}))['elements'];slot=next(x['id'] for x in els if x.get('parentId')==fx and x['type']=='effectParameter');parents=[{'id':el,'parent':next(x for x in els if x['id']==el).get('parentId')} for el in made];t.rec('parentsAfterDetach',parents);t.check('remove all sprite drawings from row',all(x['parent']!=slot for x in parents),parents)
        await t.c('app.context.set',{'elementId':fx,'frame':24});await asyncio.sleep(.4);t.click('properties.page.element');reach(t,'properties.effect.spriteSetId');t.check('sprite set enabled after removing drawings',not t.js(t.q('properties.effect.spriteSetId')+'.disabled'))
    elif n==705:
        from PIL import Image
        import numpy as np,hashlib
        fx=t.ids['Nature'];bid=t.blocks[0]['id'];await t.c('fx.block.type.set',{'blockId':bid,'type':'hail'});await t.c('fx.block.set',{'blockId':bid,'values':{'simulationStart':-200,'maxParticles':500}});await asyncio.sleep(.8)
        async def stable():
            last=None
            for _ in range(40):
                p=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue).particles');raw=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}))
                if p and p.get('settled') and raw==last:return raw
                last=raw;await asyncio.sleep(.1)
            raise RuntimeError('held picture did not settle')
        rows=[]
        for param in ('intensity','scale','bounciness','speedMin','speedMax','directionEW','directionNS','directionFB','maxParticles','lifetimeFrames','areaWidth','areaHeight','areaDepth','floorLevel','simulationStart'):
            ident='properties.effect.'+param+'.slider';reach(t,ident);r=t.rect(ident);v=t.js('(()=>{let e='+t.q(ident)+';return {v:+e.value,min:+e.min,max:+e.max}})()');before=await stable();p=await position(t);a=[r['x']+8+(r['width']-16)*(v['v']-v['min'])/(v['max']-v['min']),r['y']+r['height']/2];fraction=.1 if param=='lifetimeFrames' else .7;b=[r['x']+8+(r['width']-16)*fraction,a[1]]
            t.move(*a);L.button(True,h=t.handle)
            for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1])
            held=await stable();t.check(param+' preview adds no undo',await position(t)==p);L.button(False,h=t.handle);released=await stable();aa=np.asarray(Image.open(io.BytesIO(held)).convert('RGB'),dtype=int);bb=np.asarray(Image.open(io.BytesIO(released)).convert('RGB'),dtype=int);off=np.abs(aa-bb).max(axis=2);row={'param':param,'beforeHash':hashlib.sha256(before).hexdigest(),'heldHash':hashlib.sha256(held).hexdigest(),'releasedHash':hashlib.sha256(released).hexdigest(),'visibleChange':before!=released,'heldReleaseWorst':int(off.max()),'pixelsOver1':int((off>1).sum())};rows.append(row);t.check(param+' held equals release',int(off.max())<=1,row);await t.c('edit.undo',{});await asyncio.sleep(.4)
        t.rec('heldFieldPictures',rows)
    elif n==706:
        from PIL import Image
        import numpy as np
        fx=t.ids['Nature'];bid=t.blocks[0]['id'];await t.c('fx.preset.apply',{'presetId':'builtin.snow.leaves','effectId':fx,'blockId':bid});await asyncio.sleep(.8);before=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));reach(t,'properties.effect.type.fog');fast_click(t,'properties.effect.type.fog')
        for _ in range(50):
            if t.js(t.q('properties.effect.type.fog')+'.getAttribute("aria-pressed")')=='true':break
            await asyncio.sleep(.005)
        changed=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));t.rec('typeChange',{'oldPictureRetained':before==changed,'canvas':t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)')});t.check('old type picture clears',before!=changed)
        capacity=[]
        for ty in ('cloud','eruption'):
            reach(t,'properties.effect.type.'+ty);t.click('properties.effect.type.'+ty);await asyncio.sleep(.5);await t.c('fx.preset.create',{'effectId':fx,'blockId':bid,'name':'Tenth '+ty});await asyncio.sleep(.4)
            ids={x['id'] for x in (await t.c('fx.preset.list',{}))['presets'] if x.get('particleType')==ty};buttons=[]
            for pid in ids:
                ident='properties.effect.presets.'+pid
                if t.js('!!'+t.q(ident)):
                    visible=t.js('(()=>{let e='+t.q(ident)+';let r=e.getBoundingClientRect();return r.width>0&&r.y>=0&&r.bottom<=innerHeight&&e.contains(document.elementFromPoint(r.x+2,r.bottom-2))})()');buttons.append({'id':pid,'visible':visible,'rect':t.rect(ident)})
            count=sum(x['visible'] for x in buttons);capacity.append({'type':ty,'count':count,'buttons':buttons});t.check(ty+' ten presets fit',count>=10,{'visible':count,'total':len(buttons)})
            if count<10:await shot(t,'types')
        t.rec('tenPresetCapacity',capacity)
        fx=t.ids['Action'];await t.c('app.context.set',{'elementId':fx,'frame':60});await asyncio.sleep(.5);facts=(await t.c('fx.types.get',{'effectType':'actionParticles'}))['particleTypes'];rows=[]
        for ty in ('shatter','magic','explosion','splash','fire','celestial'):
            ident='properties.effect.type.'+ty;reach(t,ident)
            if not t.js(t.q(ident)+'.disabled'):t.click(ident)
            await asyncio.sleep(.4);got=await t.c('fx.params.get',{'effectId':fx,'frame':60});expected={k:v['default'] for k,v in next(x for x in facts if x['type']==ty)['paramsSchema']['properties'].items() if 'default' in v};diff={k:[v,got['values'].get(k)] for k,v in expected.items() if got['values'].get(k)!=v};t.check(ty+' action type defaults',not diff,diff);rows.append({'type':ty,'expected':expected,'actual':got['values']})
        t.rec('actionTypeDefaults',rows)
    elif n==605:
        fx=t.ids['Action'];await t.c('app.context.set',{'elementId':fx,'frame':60});await asyncio.sleep(.5);reach(t,'properties.effect.type.magic');t.click('properties.effect.type.magic');await asyncio.sleep(.5)
        reach(t,'properties.effect.variant');t.select('properties.effect.variant','bubbles');b=await t.c('fx.block.get',{'effectId':fx,'frame':60});t.check('Variant changes block',b['variant']=='bubbles')
        ident='properties.effect.spriteSetId';reach(t,ident);values=t.js('[...'+t.q(ident)+'.options].map(o=>o.value)');was=t.js(t.q(ident)+'.value');chosen=next(x for x in values if x!=was);p=await position(t);t.select(ident,chosen);b=await t.c('fx.block.get',{'effectId':fx,'frame':60});t.check('sprite set changes block',b['spriteSetId']==chosen and await position(t)==p+1);t.rec('variantAndSet',b)
    elif n in (305,405,505):
        fx=t.ids['Nature'];await t.c('fx.params.set',{'effectId':fx,'frame':24,'values':{'intensity':100 if n==405 else 800}});await asyncio.sleep(.8)
        t.js('window.__reviewKeys=[];for(let k of ["keydown","keyup"])document.addEventListener(k,e=>window.__reviewKeys.push({type:e.type,key:e.key,code:e.code,target:e.target.dataset.ttId}),true);true')
        ident='properties.effect.intensity.slider';reach(t,ident);r=t.rect(ident);p=await position(t);t.page.calls.clear()
        a=[r['right']-8,r['y']+r['height']/2];b=[r['x']+r['width']*.3,a[1]];t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1])
        t.rec('heldFocus',t.js('({id:document.activeElement.dataset.ttId,tag:document.activeElement.tagName})'));t.rec('heldValue',t.js(t.q(ident)+'.value'));t.rec('historyBefore',p)
        L.key(0x1b,h=t.handle);await asyncio.sleep(.2);t.rec('escapedValue',t.js(t.q(ident)+'.value'));L.button(False,h=t.handle);await asyncio.sleep(.6)
        t.rec('after',await t.c('fx.params.get',{'effectId':fx,'frame':24}));t.rec('historyAfter',await position(t));t.rec('keys',t.js('window.__reviewKeys'));t.rec('calls',[x for x in t.page.calls if x.get('command') in ('fx.params.set','fx.block.set')]);await shot(t,'escape')
    elif n in (5,105,205):
        fx=t.ids['Nature'];bid=t.blocks[0]['id'];prefix='properties.effect.'
        await t.c('fx.block.type.set',{'blockId':bid,'type':'hail'});await asyncio.sleep(.5)
        fields=[('intensity','19','1000'),('scale','115','200'),('bounciness','25','100'),('speedMin','16','200'),('speedMax','40','200'),('directionEW','100','1001'),('directionNS','-80','-1001'),('directionFB','60','1001'),('maxParticles','400','-1'),('lifetimeFrames','300','513'),('areaWidth','1111','2000'),('areaHeight','1200','-1'),('areaDepth','500','2000'),('floorLevel','20','-1'),('firstFrame','2','0'),('duration','31','0'),('simulationStart','-10','-1000')]
        results=[]
        for param,good,bad in ([] if n==205 else fields[:1] if n==105 else fields):
            ident=prefix+param;reach(t,ident)
            row={'param':param,'before':t.js(t.q(ident)+'.value')}
            p=await position(t);t.typefield(ident,good);row['focusBeforeEnter']=t.js('document.activeElement.dataset.ttId');row['typed']=t.js(t.q(ident)+'.value');L.key(0x0d,h=t.handle);await asyncio.sleep(1)
            row['after']=t.js(t.q(ident)+'.value');row['historyDelta']=await position(t)-p
            row['agentAfter']=await t.c('fx.params.get',{'effectId':fx,'frame':24})
            t.check(param+' typed accepted',row['after']==good,row)
            if row['after']!=good:t.rec('fields',results+[row]);raise RuntimeError('typed value did not show: '+param+'; active '+str(row['focusBeforeEnter'])+'; typed '+str(row['typed'])+'; shown '+row['after'])
            t.typefield(ident,bad);L.key(0x0d,h=t.handle);await asyncio.sleep(.25)
            row['refusedText']=t.js(t.q(ident)+'.value');row['error']=t.js(t.q(ident)+'.closest(".effect-row").innerText')
            row['refusedTextRetained']=row['refusedText']==bad
            L.key(0x1b,h=t.handle)
            slider=ident+'.slider'
            if t.js('!!'+t.q(slider)) and not t.js(t.q(slider)+'.disabled'):
                reach(t,slider);r=t.rect(slider);v=t.js('(()=>{let e='+t.q(slider)+';return {v:+e.value,min:+e.min,max:+e.max}})()')
                a=[r['x']+8+(r['width']-16)*(v['v']-v['min'])/(v['max']-v['min']),r['y']+r['height']/2];b=[r['x']+r['width']*.6,a[1]]
                p=await position(t);t.page.calls.clear();t.move(*a);L.button(True,h=t.handle)
                for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1])
                await asyncio.sleep(.25)
                row['heldField']=t.js(t.q(ident)+'.value');row['heldCalls']=[c for c in t.page.calls if c.get('command') in ('fx.params.set','fx.block.set')]
                t.check(param+' nothing committed while held',not row['heldCalls'] and await position(t)==p)
                L.button(False,h=t.handle);await asyncio.sleep(.4)
                row['dragHistoryDelta']=await position(t)-p;t.check(param+' drag one step',row['dragHistoryDelta']==1,row)
                L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.3)
            results.append(row)
        t.rec('fields',results)
        reach(t,prefix+'maxParticles');t.typefield(prefix+'maxParticles','5000');L.key(0x0d,h=t.handle);await asyncio.sleep(.4)
        t.check('cap clamps and shows',t.js(t.q(prefix+'maxParticles')+'.value')=='3000')
        for param,value,other in [('speedMin','90','speedMax'),('speedMax','5','speedMin')]:
            reach(t,prefix+param);t.typefield(prefix+param,value);L.key(0x0d,h=t.handle);await asyncio.sleep(.3)
            t.check(param+' pushes '+other,t.js(t.q(prefix+other)+'.value')==value)
        for value in ('darkSkyGradient','lightSkyGradient','transparent'):
            reach(t,prefix+'background');t.select(prefix+'background',value)
            t.check(value+' selected',(await t.c('fx.params.get',{'effectId':fx,'frame':24}))['values']['background']==value)
        reach(t,prefix+'fade');old=t.js(t.q(prefix+'fade')+'.checked');t.click(prefix+'fade');await asyncio.sleep(.4);t.check('Fade toggles',t.js(t.q(prefix+'fade')+'.checked')!=old)
        reach(t,prefix+'seed');t.typefield(prefix+'seed','1234');L.key(0x0d,h=t.handle);await asyncio.sleep(.6)
        t.check('typed seed',t.js(t.q(prefix+'seed')+'.value')=='1234');t.click(prefix+'seed.new');await asyncio.sleep(.6);t.check('New Seed changes seed',t.js(t.q(prefix+'seed')+'.value')!='1234')
        reach(t,prefix+'reset');t.click(prefix+'reset');await asyncio.sleep(.6);t.rec('afterReset',await t.c('fx.params.get',{'effectId':fx,'frame':24}))
        await t.c('fx.params.set',{'effectId':fx,'frame':24,'values':{'intensity':800}});await asyncio.sleep(.5)
        reach(t,prefix+'intensity');p=await position(t);t.page.calls.clear();t.click(prefix+'intensity');L.key(0x09,0x10,h=t.handle);L.key(0x10,h=t.handle);await asyncio.sleep(.4)
        t.check('beyond-end focus and inert key keep value',(await t.c('fx.params.get',{'effectId':fx,'frame':24}))['values']['intensity']==800 and await position(t)==p)
        r=t.rect(prefix+'intensity.slider');a=[r['right']-8,r['y']+r['height']/2];b=[r['x']+r['width']*.3,a[1]]
        t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1])
        L.key(0x1b,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.5)
        t.check('Escape restores held intensity',(await t.c('fx.params.get',{'effectId':fx,'frame':24}))['values']['intensity']==800 and await position(t)==p)
        await shot(t,'fields')
    elif n==6:
        fx=t.ids['Nature'];bid=t.blocks[0]['id']
        for old in (await t.c('fx.preset.list',{}))['presets']:
            if old['source']=='user':await t.c('fx.preset.delete',{'presetId':old['id'],'confirm':True})
        (RUNTIME/'live-preset.json').unlink(missing_ok=True)
        t.rec('facts',await t.c('fx.types.get',{'effectType':'natureParticles'}))
        results=[]
        for ty in ('rain','snow','hail','fog','cloud','eruption'):
            await t.c('fx.params.set',{'effectId':fx,'frame':24,'values':{'intensity':991,'scale':17}});await asyncio.sleep(.2)
            ident='properties.effect.type.'+ty;reach(t,ident)
            if t.js(t.q(ident)+'.disabled'):
                other='snow' if ty=='rain' else 'rain';t.click('properties.effect.type.'+other);await asyncio.sleep(.3)
            t.click(ident);await asyncio.sleep(.6)
            block=await t.c('fx.block.get',{'effectId':fx,'frame':24})
            t.check(ty+' type set',block['type']==ty)
            buttons=t.tree('properties.effect.type.');t.check(ty+' sole pressed button',[a['id'] for a in buttons if a['pressed']=='true']==[ident])
            rows=t.tree('properties.effect.presets.builtin.');visible=[r for r in rows if r['rect']['width'] and r['rect']['bottom']<=t.js('innerHeight') and r['rect']['top']>=0]
            results.append({'type':ty,'block':block,'buttons':buttons,'visiblePresets':len(visible),'presets':[{k:r[k] for k in ('id','text','rect')} for r in rows]})
        t.rec('types',results)
        reach(t,'properties.effect.presets.type.snow');t.click('properties.effect.presets.type.snow');await asyncio.sleep(.3)
        ident='properties.effect.presets.builtin.snow.leaves';reach(t,ident);t.click(ident);await asyncio.sleep(.6)
        t.check('preset under other heading changes type',(await t.c('fx.block.get',{'effectId':fx,'frame':24}))['type']=='snow')
        grid='properties.effect.presets';reach(t,grid+'.save');t.click(grid+'.save');await asyncio.sleep(.5)
        t.typefield('fx.savePreset.value','Live Review Preset');t.click('fx.savePreset.submit');await asyncio.sleep(.6)
        async def users():return [x for x in (await t.c('fx.preset.list',{}))['presets'] if x['source']=='user']
        own=await users();t.check('user preset saved',len(own)==1,own);pid=own[0]['id']
        async def menu(item):
            reach(t,grid+'.'+pid);t.click(grid+'.'+pid,right=True);await asyncio.sleep(.3);t.click(grid+'.contextMenu.'+item);await asyncio.sleep(.4)
        await menu('rename');t.typefield('fx.renamePreset.value','Live Review Renamed');t.click('fx.renamePreset.submit');await asyncio.sleep(.6)
        t.check('user preset renamed',(await users())[0]['name']=='Live Review Renamed')
        path=RUNTIME/'live-preset.json';await menu('export');await file_path(t,path);t.check('user preset exported',path.exists())
        await menu('delete');t.click('message.delete');await asyncio.sleep(.5);t.check('user preset deleted',not await users())
        reach(t,grid+'.menu');t.click(grid+'.menu');t.click(grid+'.contextMenu.import');await file_path(t,path)
        own=await users();t.check('user preset imported',len(own)==1,own)
        t.rec('userPreset',own)
        await shot(t,'types')
    elif n==707:
        await t.c('timeline.view.set',{'zoomLevel':3,'firstFrame':1});await asyncio.sleep(.5)
        r=t.rect('timeline.ruler');y=r['y']+r['height']/2
        for a,b,index,start,end in [(24,33,2,33,64),(33,65,3,65,96),(65,24,1,1,32)]:
            t.drag([r['x']+(a-.5)*6,y],[r['x']+(b-.5)*6,y]);await asyncio.sleep(.5)
            state=await t.c('app.state.get',{});head=t.js(t.q('properties.effect.block.place')+'.textContent')
            t.check('real scrub to '+str(b),state['frame']==b and head==f'Block {index} of 3, frames {start} to {end}',{'frame':state['frame'],'header':head})
    elif n==7:
        for f,index,start,end in [(1,1,1,32),(24,1,1,32),(33,2,33,64),(60,2,33,64),(65,3,65,96),(96,3,65,96),(110,3,65,84)]:
            if f==110:await t.c('fx.block.set',{'blockId':t.blocks[2]['id'],'values':{'duration':20}})
            await t.c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.5)
            head=t.js(t.q('properties.effect.block.place')+'.textContent')
            t.check('frame '+str(f)+' block header',head==f'Block {index} of 3, frames {start} to {end}',head)
            if f==110:
                t.rec('outside',t.tree('properties.effect'))
                t.check('outside values disabled',t.js(t.q('properties.effect.intensity')+'.disabled'))
                t.check('outside reason',any('Move the current frame' in (r.get('title') or r.get('text') or '') for r in t.tree('properties.effect')))
        reach(t,'properties.effect.block.previous');t.click('properties.effect.block.previous');await asyncio.sleep(.5)
        t.check('previous outside moves to prior block',(await t.c('app.state.get',{}))['frame']==33)
        t.click('properties.effect.block.next');await asyncio.sleep(.5)
        t.check('next moves to third',(await t.c('app.state.get',{}))['frame']==65)
        await shot(t,'outside')
    elif n==408:
        fx=t.ids['Nature'];await t.c('timeline.view.set',{'zoomLevel':3,'firstFrame':1});await asyncio.sleep(.5)
        row='timeline.row.'+fx;reach(t,row);r=t.rect('timeline.tracks');rr=t.rect(row);x=r['x']+23.5*6;y=rr['y']+rr['height']/2
        t.move(x,y);L.button(True,right=True,h=t.handle);L.button(False,right=True,h=t.handle);await asyncio.sleep(.4);t.rec('cellMenu',t.tree('timeline.cellMenu'));p=await position(t)
        t.click('timeline.cellMenu.timeline.cell.removeBlock');await asyncio.sleep(.4);t.check('cell menu removes one block with one undo',len((await t.c('fx.block.list',{'effectId':fx}))['blocks'])==2 and await position(t)==p+1);L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.3)
        one=(await t.c('fx.create',{'type':'natureParticles','name':'Menu reasons','startFrame':1,'duration':96}))['effectIds'][0];await t.c('app.context.set',{'elementId':one,'frame':1});await asyncio.sleep(.5);row='timeline.row.'+one;reach(t,row);t.click(row,right=True);menu=t.tree('timeline.rowMenu');t.rec('disabledRowMenu',menu)
        for action in ('splitBlock','removeBlock'):
            e=next(x for x in menu if x['id']=='timeline.rowMenu.timeline.row.'+action);t.check(action+' disabled reason in row menu',(e.get('disabled') or e.get('ariaDisabled')=='true') and bool(e.get('title')),e)
        L.key(0x1b,h=t.handle)
    elif n in (8,108):
        fx=t.ids['Nature'];bid=t.blocks[0]['id'];pfx='properties.effect.'
        for frame,action in [(24,'block.add'),(24,'block.remove'),(110,'block.add')]:
            await t.c('timeline.currentFrame.set',{'frame':frame});await asyncio.sleep(.4)
            reach(t,pfx+action);p=await position(t);before=await t.c('fx.block.list',{'effectId':fx})
            t.click(pfx+action);await asyncio.sleep(.4)
            t.rec(str(frame)+action,{'before':before,'after':await t.c('fx.block.list',{'effectId':fx}),'button':t.tree(pfx+action)})
            t.check(str(frame)+action+' one step',await position(t)==p+1)
            L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.3)
        await t.c('timeline.currentFrame.set',{'frame':24});await t.c('timeline.view.set',{'zoomLevel':3,'firstFrame':1});await asyncio.sleep(.5)
        row='timeline.row.'+fx;reach(t,row);t.click(row,right=True);t.rec('rowMenu',t.tree('timeline.rowMenu'))
        ident='timeline.rowMenu.timeline.row.removeBlock';reach(t,ident);t.click(ident);await asyncio.sleep(.4)
        t.check('menu remove one step',len((await t.c('fx.block.list',{'effectId':fx}))['blocks'])==2)
        L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.3)
        tracks=t.rect('timeline.tracks');rr=t.rect(row);y=rr['y']+rr['height']/2;cw=6
        for a,b,expected in [(33,37,37),(37,2,2),(2,33,33)]:
            if a==2:
                await t.c('timeline.view.set',{'zoomLevel':6,'firstFrame':1});await asyncio.sleep(.5);cw=16;tracks=t.rect('timeline.tracks')
            p=await position(t);t.drag([tracks['x']+(a-1)*cw-2,y],[tracks['x']+(b-1)*cw-2,y])
            blocks=(await t.c('fx.block.list',{'effectId':fx}))['blocks'];t.rec('edge'+str(a),blocks)
            t.check('edge to '+str(b),blocks[1]['firstFrame']==expected,blocks)
            t.check('edge one undo step',await position(t)==p+1)
        a=[tracks['x']+32*cw-2,y];b=[a[0]+32,y];p=await position(t)
        t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,y)
        L.key(0x1b,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.5)
        t.check('edge Escape no step',await position(t)==p)
        t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,y)
        await t.c('fx.block.set',{'blockId':bid,'values':{'duration':31}});p=await position(t);L.button(False,h=t.handle);await asyncio.sleep(.5)
        t.check('concurrent change refuses release',await position(t)==p);t.rec('concurrentRefusal',t.js('document.body.innerText.slice(-900)'));L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4)
        await shot(t,'blocks')
    elif n in (208,308):
        fx=t.ids['Nature'];pfx='properties.effect.'
        await t.c('fx.block.set',{'blockId':t.blocks[2]['id'],'values':{'duration':20}});await t.c('timeline.currentFrame.set',{'frame':96});await asyncio.sleep(.5);reach(t,pfx+'block.add');t.check('outside Add Block name',t.js(t.q(pfx+'block.add')+'.textContent')=='Add Block');p=await position(t);t.click(pfx+'block.add');await asyncio.sleep(.5);blocks=(await t.c('fx.block.list',{'effectId':fx}))['blocks'];t.check('append starts just after last',blocks[-1]['firstFrame']==85 and await position(t)==p+1,blocks);L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4)
        many=(await t.c('fx.create',{'type':'natureParticles','name':'Forty short blocks','startFrame':21,'duration':40}))['effectIds'][0]
        for f in range(22,61):await t.c('fx.block.add',{'effectId':many,'frame':f})
        for el in (t.ids['Action'],t.ids['Nature']):await t.c('element.collapsed.set',{'elementIds':[el],'collapsed':True})
        await t.c('app.context.set',{'elementId':many,'frame':20});await t.c('timeline.view.set',{'zoomLevel':2,'firstFrame':1});await asyncio.sleep(.5);row='timeline.row.'+many;reach(t,row);tracks=t.rect('timeline.tracks');rr=t.rect(row);y=rr['y']+rr['height']/2
        for label,a,b in [('body',80,96),('right',119,127),('left',41,33)]:
            p=await position(t);t.drag([tracks['x']+a,y],[tracks['x']+b,y]);blocks=(await t.c('fx.block.list',{'effectId':many}))['blocks'];t.rec('many '+label,blocks);t.check('many '+label+' one step',await position(t)==p+1)
            t.check('many '+label+' consecutive',all(blocks[i]['firstFrame']+blocks[i]['duration']==blocks[i+1]['firstFrame'] for i in range(len(blocks)-1)) and all(b['duration']>=1 for b in blocks))
            if label=='body':t.check('forty short blocks move',len(blocks)==40 and blocks[0]['firstFrame']==29)
            if label=='right':t.check('right end extends last',blocks[-1]['firstFrame']+blocks[-1]['duration']-1==64)
            L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5)
        one=(await t.c('fx.create',{'type':'natureParticles','name':'One block reasons','startFrame':1,'duration':96}))['effectIds'][0];await t.c('app.context.set',{'elementId':one,'frame':1});await asyncio.sleep(.5);reach(t,pfx+'block.add');t.rec('disabled page block buttons',t.tree(pfx+'block'))
        t.check('Split on first disabled with reason',t.js(t.q(pfx+'block.add')+'.disabled') and bool(t.js(t.q(pfx+'block.add')+'.title')));t.check('last Remove disabled with reason',t.js(t.q(pfx+'block.remove')+'.disabled') and bool(t.js(t.q(pfx+'block.remove')+'.title')))
        await shot(t,'short-blocks')
    elif n==9:
        for f in (8,24):
            await t.c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.4)
            reach(t,'properties.effect.key');t.click('properties.effect.key')
        t.rec('keys',await t.c('fx.keyframe.list',{'effectId':t.ids['Nature']}))
        await t.c('timeline.currentFrame.set',{'frame':16});await asyncio.sleep(.5)
        t.rec('between',t.tree('properties.effect'))
        reach(t,'properties.effect.intensity');t.typefield('properties.effect.intensity','17');L.key(0x0d,h=t.handle);await asyncio.sleep(.5)
        keys=await t.c('fx.keyframe.list',{'effectId':t.ids['Nature']});t.rec('editedBetween',keys)
        reach(t,'properties.effect.key.previous');t.click('properties.effect.key.previous');await asyncio.sleep(.4)
        t.rec('previousFrame',await t.c('app.state.get',{}))
        t.click('properties.effect.key.next');await asyncio.sleep(.4)
        t.rec('nextFrame',await t.c('app.state.get',{}))
        t.click('properties.effect.key');await asyncio.sleep(.4)
        t.rec('removed',await t.c('fx.keyframe.list',{'effectId':t.ids['Nature']}))
        await t.c('timeline.currentFrame.set',{'frame':24});await asyncio.sleep(.4);reach(t,'properties.effect.intensity');t.typefield('properties.effect.intensity','42');L.key(0x0d,h=t.handle);await asyncio.sleep(.6)
        t.check('edit existing key',(await t.c('fx.params.get',{'effectId':t.ids['Nature'],'frame':24}))['values']['intensity']==42)
        t.rec('barKeys',await t.c('timeline.rows.list',{}))
        reach(t,'properties.effect.duration');t.typefield('properties.effect.duration','12');L.key(0x0d,h=t.handle);await asyncio.sleep(.6)
        t.rec('shortenedKeys',await t.c('fx.keyframe.list',{'effectId':t.ids['Nature']}));t.rec('lossWarning',t.js('document.body.innerText.slice(-700)'))
        await shot(t,'keys')
    elif n in (110,210,310,410,510):
        fx=t.ids['Nature'];bid=t.blocks[0]['id']
        for b in reversed(t.blocks[1:]):await t.c('fx.block.remove',{'blockId':b['id']})
        await t.c('element.visibility.set',{'elementIds':[t.ids['Action']],'scope':'scene','visible':False});await asyncio.sleep(.6)
        if n>=210:await t.c('timeline.currentFrame.set',{'frame':96});await asyncio.sleep(.5)
        noticeSelector=t.q('cameraView.particlesNotice')
        t.js('window.__reviewWait=[];window.__reviewWaitRun=true;let look=()=>{let c='+t.q('cameraView.canvas')+';let b='+t.q('status.jobs')+';let s=c?JSON.parse(c.dataset.ttValue):{};window.__reviewWait.push({t:performance.now(),notice:'+noticeSelector+'?.textContent??null,jobs:b?.textContent,disabled:b?.disabled,particles:s.particles,drawings:s.drawings});if(window.__reviewWaitRun)requestAnimationFrame(look)};look();true')
        async def notice():return t.js(noticeSelector+'?.textContent??null')
        async def pending():
            for _ in range(30):
                text=await notice()
                if text:return text
                await asyncio.sleep(.01)
            return None
        await t.c('fx.block.set',{'blockId':bid,'values':{'simulationStart':-998,'maxParticles':3000,'lifetimeFrames':-1}});await t.c('fx.params.set',{'effectId':fx,'frame':96 if n>=210 else 24,'values':{'intensity':999}});await t.c('timeline.currentFrame.set',{'frame':96})
        if n>=210:
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':96});await asyncio.sleep(1.5);t.rec('readyBeforeNewSeed',await notice());beforeCancel=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));await t.c('fx.block.seed.set',{'blockId':bid,'seed':12456789})
        p=await position(t);t.rec('pendingBeforeCancel',await pending())
        try:
            fast_click(t,'status.jobs')
            for _ in range(20):
                cancels=[r for r in t.tree('jobsWindow.cancel.') if not r.get('disabled')]
                if cancels:break
                await asyncio.sleep(.005)
            else:raise RuntimeError('simulation finished before Cancel became reachable')
            t.rec('jobsWhileRunning',t.tree('jobsWindow'));t.page.calls.clear();fast_click(t,cancels[0]['id']);t.rec('cancelInputAt',t.js('performance.now()'));await asyncio.sleep(.2);t.rec('cancelCalls',[x for x in t.page.calls if x.get('command')=='job.cancel']);t.rec('cancelledNotice',await notice());await asyncio.sleep(.7);t.rec('cancelledNoticeAfterWait',await notice());t.check('Cancel persists until frame changes','cancelled' in (await notice() or '').lower())
            if n>=210:
                from PIL import Image,ImageDraw
                import numpy as np
                afterCancel=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));aa=Image.open(io.BytesIO(beforeCancel)).convert('RGBA');bb=Image.open(io.BytesIO(afterCancel)).convert('RGBA');off=np.abs(np.asarray(aa,dtype=int)-np.asarray(bb,dtype=int)).max(axis=2);mask=np.ones(off.shape,dtype=bool);nr=t.rect('cameraView.particlesNotice');cr=t.rect('cameraView.canvas');ratio=aa.width/cr['width'];box=[max(0,int((nr['x']-cr['x'])*ratio)-2),max(0,int((nr['y']-cr['y'])*ratio)-2),min(aa.width,int((nr['right']-cr['x'])*ratio)+3),min(aa.height,int((nr['bottom']-cr['y'])*ratio)+3)];mask[box[1]:box[3],box[0]:box[2]]=False;t.check('last ready picture stays on Cancel',int(off[mask].max())==0,{'outsideNoticeWorst':int(off[mask].max()),'rawWorst':int(off.max()),'noticeBox':box,'differentOutsideNotice':int((off[mask]>0).sum())});cancelPair=Image.new('RGB',(aa.width*2,aa.height+22),'white');cancelPair.paste(aa.convert('RGB'),(0,22));cancelPair.paste(bb.convert('RGB'),(aa.width,22));dr=ImageDraw.Draw(cancelPair);dr.text((3,4),'Last ready, before new seed',fill='black');dr.text((aa.width+3,4),'Cancelled: retained picture',fill='black')
        except RuntimeError as ex:t.rec('cancelNotDone',str(ex))
        t.check('simulation job adds no undo',await position(t)==p)
        if n==510:
            t.js('window.__reviewWaitRun=false;true');t.rec('waitingSamples',t.js('window.__reviewWait'));return
        await t.c('timeline.currentFrame.set',{'frame':95});await asyncio.sleep(1.3);t.check('ready ends notice',await notice() is None)
        await t.c('fx.block.seed.set',{'blockId':bid,'seed':12345});t.rec('beforeOff',await pending());await t.c('fx.allEffects.set',{'enabled':False});await asyncio.sleep(.1);t.check('effects off ends notice',await notice() is None);await t.c('fx.allEffects.set',{'enabled':True});await asyncio.sleep(1.2)
        await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':96});before=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));await t.c('fx.block.seed.set',{'blockId':bid,'seed':12346});t.rec('beforeBobEdit',await pending());t.rec('BobEditClock',t.js('({at:performance.now(),drawings:JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue).drawings})'));began=time.perf_counter();await t.c('draw.rectangle.add',{'elementId':t.ids['Bob'],'frame':1,'from':{'x':-180,'y':-80},'to':{'x':-140,'y':-40},'layer':'new'});after=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));t.rec('BobEdit',{'elapsedMs':(time.perf_counter()-began)*1000,'pictureChanged':before!=after,'noticeAfter':await notice()});await asyncio.sleep(1)
        await t.c('fx.block.seed.set',{'blockId':bid,'seed':12347});t.rec('beforeDelete',await pending());await t.c('element.delete',{'elementIds':[fx]});await asyncio.sleep(.1);t.check('delete ends notice',await notice() is None);await t.c('edit.undo',{});await asyncio.sleep(1)
        await t.c('fx.block.seed.set',{'blockId':bid,'seed':12348});t.rec('beforeLeave',await pending());await t.c('project.save',{});await t.c('project.close',{'onUnsaved':'fail'});await asyncio.sleep(.3);t.rec('rawNoticeAfterLeave',await notice());visible=t.js('(()=>{let e='+noticeSelector+';if(!e)return false;let r=e.getBoundingClientRect();return !!r.width&&!!r.height&&e.contains(document.elementFromPoint(r.x+2,r.y+2))})()');t.rec('noticeVisibleAfterLeave',visible);t.check('project left ends visible notice',not visible);t.js('window.__reviewWaitRun=false;true');t.rec('waitingSamples',t.js('window.__reviewWait'));await shot(t,'waiting')
        if 'cancelPair' in locals():cancelPair.save(OUT/f'step{n:02}-waiting.jpg',quality=68,optimize=True)
        await t.c('window.panel.set',{'panelId':'activity','visible':True,'focus':True});await asyncio.sleep(.5);t.rec('activityAfterViewJobs',t.tree('activity'));t.rec('activityQuery',await t.c('agent.activity.list',{'limit':100}));t.check('view simulation absent from visible activity','fx.simulation.run' not in json.dumps(t.out['activityAfterViewJobs']))
    elif n==10:
        fx=t.ids['Nature'];bid=t.blocks[0]['id']
        await t.c('element.visibility.set',{'elementIds':[t.ids['Action']],'scope':'scene','visible':False})
        await t.c('fx.block.set',{'blockId':bid,'values':{'duration':96,'simulationStart':-998,'maxParticles':3000,'lifetimeFrames':-1}})
        await t.c('fx.params.set',{'effectId':fx,'frame':24,'values':{'intensity':999}})
        p=await position(t);await t.c('timeline.currentFrame.set',{'frame':96})
        samples=[]
        for _ in range(15):
            samples.append(t.js('({time:performance.now(),notice:document.querySelector(".particle-notice")?.textContent,canvas:JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)})'));await asyncio.sleep(.02)
        t.rec('waitingSamples',samples);t.rec('jobs',await t.c('job.list',{'all':True}));t.check('view simulation no undo',await position(t)==p)
        for enabled in (False,True):await t.c('fx.allEffects.set',{'enabled':enabled});await asyncio.sleep(.3)
        await shot(t,'waiting')
    elif n in (11,211,311,411):
        import os,numpy as np
        from timing import figures
        t.rec('machine',os.environ.get('COMPUTERNAME'))
        if n==411:
            await t.c('timeline.currentFrame.set',{'frame':96});await asyncio.sleep(2);await t.c('timeline.currentFrame.set',{'frame':1});await asyncio.sleep(1)
        t.js('window.__reviewFrames=[];new MutationObserver(()=>{let v=JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue);window.__reviewFrames.push([performance.now(),v.particles,v.frame,v.timing]);}).observe('+t.q('cameraView.canvas')+',{attributes:true,attributeFilter:["data-tt-value"]});true')
        t.js('(async()=>{window.__reviewTold=[];let id=window.__TAURI_INTERNALS__.transformCallback(e=>{let p=typeof e.payload==="string"?JSON.parse(e.payload):e.payload;for(let x of Array.isArray(p)?p:[p])if(x?.name==="shell.playbackFrame")window.__reviewTold.push([performance.now(),x.payload?.frame,x.payload?.playing]);});await window.__TAURI_INTERNALS__.invoke("plugin:event|listen",{event:"engine-event",target:{kind:"Any"},handler:id});return true;})()')
        runs=[]
        scenarios=[('whole',1,96,False),('boundary',28,38,False),('preroll',28,38,True)]
        for label,start,end,pre in (scenarios[:1] if n in (311,411) else scenarios):
            if pre:await t.c('fx.block.set',{'blockId':t.blocks[1]['id'],'values':{'simulationStart':-200}})
            await t.c('playback.range.set',{'start':start,'end':end});await t.c('playback.loop.set',{'enabled':label!='whole'});await t.c('timeline.currentFrame.set',{'frame':start});await asyncio.sleep(.6)
            t.js('window.__reviewFrames=[[performance.now(),{frame:'+str(start)+',settled:true},null,null]];window.__reviewTold=[];true');before=t.js(t.q('properties.effect.block.place')+'.textContent');t.click('mainToolbar.playStop');await asyncio.sleep(2.2 if label=='whole' else .7)
            during=t.js(t.q('properties.effect.block.place')+'.textContent')
            if n==311:
                for _ in range(80):
                    p=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue).particles')
                    if p and p.get('frame',0)>=65 and not p.get('settled'):
                        t.rec('gapNotice',t.js('document.body.innerText.slice(-500)'));await shot(t,'gap');break
                    await asyncio.sleep(.01)
                await asyncio.sleep(1.5)
            else:await asyncio.sleep(2.3 if label=='whole' else 1.3)
            state=await t.c('playback.state.get',{})
            if state.get('playing'):t.click('mainToolbar.playStop')
            samples=t.js('window.__reviewFrames');distinct=[]
            for row in samples:
                if row[1] and row[1].get('settled') and (not distinct or row[1]['frame']!=distinct[-1][1]['frame']):distinct.append(row)
            times=[distinct[i][0]-distinct[i-1][0] for i in range(1,len(distinct))];told=t.js('window.__reviewTold')
            runs.append({'case':label,'samples':samples,'clock':told,'figures':figures(told,samples,start,end,label=='whole'),'frameIntervalsMs':{'n':len(times),'p50':float(np.median(times)) if times else None,'p95':float(np.quantile(times,.95)) if times else None,'worst':max(times) if times else None},'pageBefore':before,'pageDuring':during,'playback':state})
            t.check(label+' Properties stays still',before==during)
        t.rec('playbackRuns',runs);await shot(t,'playback')
    elif n in (112,212,312):
        from PIL import Image
        import numpy as np
        fx=t.ids['Nature'];await t.c('fx.block.set',{'blockId':t.blocks[0]['id'],'values':{'simulationStart':-200}})
        peg=(await t.c('element.create',{'type':'peg','name':'Held Particle Peg'}))['elementIds'][0];await t.c('element.parent.set',{'elementIds':[fx],'parentId':peg});await t.c('app.context.set',{'elementId':peg,'frame':24});await t.c('edit.selection.set',{'context':'staging','ids':[peg]});await t.c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.7)
        if n in (212,312):
            await t.c('element.parent.set',{'elementIds':[t.ids['Bob']],'parentId':peg});await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':24});mapping=(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];await t.c('element.select',{'elementIds':[peg]});await t.c('app.context.set',{'elementId':peg,'frame':24});await t.c('edit.selection.set',{'context':'staging','ids':[peg]});await asyncio.sleep(.6)
        if n==312:await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':24});await t.c('anim.tool.set',{'tool':'select'});await asyncio.sleep(.5)
        raw=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));summary=t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)');t.rec('pegCanvas',summary);frame=summary['cameraFrame'];r=t.rect('cameraView.canvas');a=[r['x']+(frame[0][0]+frame[1][0])/2,r['y']+(frame[0][1]+frame[1][1])/2];b=[a[0]+25,a[1]+18]
        if n in (212,312):pt=D.c42.apply(mapping,-160,-20);a=[r['x']+pt[0],r['y']+pt[1]];b=[a[0]+25,a[1]+18]
        p=await position(t);t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12)
        await asyncio.sleep(.5);held=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));L.button(False,h=t.handle);await asyncio.sleep(.6);released=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));aa=np.asarray(Image.open(io.BytesIO(held)).convert('RGB'),dtype=int);bb=np.asarray(Image.open(io.BytesIO(released)).convert('RGB'),dtype=int);off=np.abs(aa-bb).max(axis=2);t.check('peg drag moves particles',raw!=held and await position(t)==p+1);t.check('held peg equals release',int(off.max())<=1,{'worst':int(off.max()),'over1':int((off>1).sum())})
        if n==312:
            im1=Image.open(io.BytesIO(held)).convert('RGB');im2=Image.open(io.BytesIO(released)).convert('RGB');sheet=Image.new('RGB',(im1.width*2,im1.height));sheet.paste(im1,(0,0));sheet.paste(im2,(im1.width,0));sheet.save(OUT/'step12-working.jpg',quality=74,optimize=True)
        await t.c('fx.block.type.set',{'blockId':t.blocks[0]['id'],'type':'fog'});await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':24});await t.c('edit.selection.set',{'context':'staging','ids':[]});await t.c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.7);r=t.rect('cameraView.canvas');t.drag([r['x']+240,r['y']+160],[r['x']+240,r['y']+160]);sel=await t.c('edit.selection.get',{'context':'staging'});t.check('particle pick selects effect',sel.get('ids')==[fx],sel)
    elif n==12:
        fx=t.ids['Nature'];peg=(await t.c('element.create',{'type':'peg','name':'Particle Peg'}))['elementIds'][0];await t.c('element.parent.set',{'elementIds':[fx],'parentId':peg})
        for blur in (False,True):
            if blur:await t.c('fx.create',{'type':'blur','childIds':[t.ids['Bob'],peg],'startFrame':1,'duration':96,'params':{'radius':8}})
            await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':24});await t.c('tool.active.set',{'toolId':'brush'});await asyncio.sleep(.5)
            r=t.rect('cameraView.canvas');p=await position(t);t.drag([r['x']+r['width']*.4,r['y']+r['height']*.4],[r['x']+r['width']*.5,r['y']+r['height']*.5]);t.check('Bob stroke '+str(blur),await position(t)==p+1)
            await t.c('anim.tool.set',{'tool':'transform'});await t.c('edit.selection.set',{'context':'staging','ids':[t.ids['Bob']]});await asyncio.sleep(.4)
            m=(await t.c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];pt=D.c42.apply(m,-160,-20);a=[r['x']+pt[0],r['y']+pt[1]];p=await position(t);t.drag(a,[a[0]+18,a[1]+12]);t.check('Bob transform '+str(blur),await position(t)==p+1);t.rec('transform'+str(blur),await t.c('edit.history.get',{'limit':3}))
        await shot(t,'working')
    elif n==713:
        await t.c('fx.preview.open',{});await asyncio.sleep(.5)
        t.select('effectPreview.size','quarter');t.select('effectPreview.range','playbackRange');t.click('effectPreview.render')
        for _ in range(100):
            status=await t.c('fx.preview.status.get',{})
            if not status.get('jobId'):break
            await asyncio.sleep(.1)
        t.rec('completedRange',status);await asyncio.sleep(.5)
        if not t.js(t.q('effectPreview.follow')+'.checked'):t.click('effectPreview.follow')
        await t.c('timeline.view.set',{'zoomLevel':3,'firstFrame':1});await asyncio.sleep(.3);rr=t.rect('timeline.ruler');y=rr['y']+rr['height']/2
        t.drag([rr['x']+23.5*6,y],[rr['x']+59.5*6,y]);await asyncio.sleep(.4);caption=t.js(t.q('effectPreview.caption')+'.textContent');t.check('follow on real scrub',caption=='Frame 60',caption)
        t.click('effectPreview.follow');t.drag([rr['x']+59.5*6,y],[rr['x']+23.5*6,y]);await asyncio.sleep(.4);held=t.js(t.q('effectPreview.caption')+'.textContent');t.check('follow off real scrub',held==caption,held);t.click('effectPreview.follow')
        await t.c('timeline.currentFrame.set',{'frame':1});await asyncio.sleep(.3);t.click('mainToolbar.playStop');await asyncio.sleep(.55)
        on=t.js(t.q('effectPreview.caption')+'.textContent');t.rec('playingFollowOn',{'caption':on,'state':await t.c('app.state.get',{})});t.click('mainToolbar.playStop')
        t.click('effectPreview.follow');before=t.js(t.q('effectPreview.caption')+'.textContent');await t.c('timeline.currentFrame.set',{'frame':1});t.click('mainToolbar.playStop');await asyncio.sleep(.55);after=t.js(t.q('effectPreview.caption')+'.textContent');t.click('mainToolbar.playStop');t.check('follow off holds during playback',before==after,{'before':before,'after':after});t.check('follow on shows played frame',on.startswith('Frame ') and on!='Frame 1',on)
        t.click('effectPreview.clear');t.select('effectPreview.size','full');t.click('effectPreview.render');await asyncio.sleep(.08);t.rec('rangeFollowOff',t.tree('effectPreview'))
        t.js('window.__stopStates=[];window.__stopObserver=new MutationObserver(()=>{let e=document.querySelector("[data-tt-id=\\"effectPreview.stop\\"]");if(e)window.__stopStates.push({text:e.textContent,disabled:e.disabled})});window.__stopObserver.observe(document.body,{subtree:true,childList:true,attributes:true,characterData:true})')
        if t.js('!!'+t.q('effectPreview.stop')):fast_click(t,'effectPreview.stop');await asyncio.sleep(.5)
        t.rec('stopStates',t.js('window.__stopObserver.disconnect();window.__stopStates'));t.check('Stop shows disabled Stopping',any(x['text']=='Stopping' and x['disabled'] for x in t.out['stopStates']))
        t.click('effectPreview.follow');t.click('effectPreview.render');await asyncio.sleep(.15);t.rec('rangeFollowOn',t.tree('effectPreview'))
        if t.js('!!'+t.q('effectPreview.stop')):t.click('effectPreview.stop');await asyncio.sleep(.4)
    elif n==13:
        await t.c('fx.preview.open',{});await asyncio.sleep(.7)
        t.rec('empty',t.tree('effectPreview'))
        t.check('empty cache disabled',t.js(t.q('effectPreview.clear')+'.disabled'))
        for size,w,h in [('quarter',480,270),('half',960,540),('full',1920,1080)]:
            t.select('effectPreview.size',size)
            text=t.js(t.q('effectPreview.size')+'.selectedOptions[0].textContent')
            t.check(size+' pixel dimensions',str(w) in text and str(h) in text,text)
            t.select('effectPreview.range','single');t.click('effectPreview.render');await asyncio.sleep(2)
            t.rec(size,{'status':await t.c('fx.preview.status.get',{}),'panel':t.tree('effectPreview')})
            import base64,numpy as np
            from PIL import Image
            encoded=t.js(t.q('effectPreview.picture')+'.toDataURL("image/png")');a=Image.open(io.BytesIO(base64.b64decode(encoded.split(',',1)[1]))).convert('RGBA')
            path=RUNTIME/f'preview-{size}.png';await t.c('render.frame.run',{'frame':24,'width':w,'output':'file','path':str(path),'onConflict':'overwrite'});b=Image.open(path).convert('RGBA')
            same=a.size==b.size;delta=np.abs(np.asarray(a,dtype=int)-np.asarray(b,dtype=int)).max(axis=2) if same else None
            t.check(size+' panel pixels equal final',same and int(delta.max())==0,{'panel':a.size,'final':b.size,'max':int(delta.max()) if same else None,'differentPixels':int((delta>0).sum()) if same else None})
        t.click('effectPreview.follow');await t.c('timeline.currentFrame.set',{'frame':60});await asyncio.sleep(.5)
        t.rec('followOff',t.tree('effectPreview'))
        t.click('effectPreview.follow');await asyncio.sleep(.5)
        t.rec('followOn',t.tree('effectPreview'))
        for value in ('playbackRange','fromCurrent'):
            t.select('effectPreview.range',value);t.click('effectPreview.render');await asyncio.sleep(.2)
            t.rec(value,t.tree('effectPreview'))
            if t.js('!!'+t.q('effectPreview.stop')):t.click('effectPreview.stop')
            await asyncio.sleep(.8)
        t.click('effectPreview.clear');await asyncio.sleep(.5)
        t.check('cache cleared',t.js(t.q('effectPreview.clear')+'.disabled'))
        await t.c('fx.preview.options.set',{'size':'quarter','followCurrentFrame':False,'defaultRange':'single'});await asyncio.sleep(.5)
        t.check('agent size reaches page',t.js(t.q('effectPreview.size')+'.value')=='quarter')
        t.check('agent follow reaches page',not t.js(t.q('effectPreview.follow')+'.checked'))
        t.select('effectPreview.size','full');t.select('effectPreview.range','playbackRange');t.click('effectPreview.render');await asyncio.sleep(.2)
        await t.c('draw.rectangle.add',{'elementId':t.ids['Bob'],'frame':1,'from':{'x':-60,'y':-60},'to':{'x':20,'y':20},'layer':'new'})
        t.rec('duringEdit',t.tree('effectPreview'));t.click('tab.effectPreview.hide');await asyncio.sleep(.3)
        t.rec('closedDuringRender',await t.c('fx.preview.status.get',{}));t.rec('jobsAfterClose',await t.c('job.list',{'all':True}))
        await t.c('fx.preview.open',{});await asyncio.sleep(.5)
        await shot(t,'preview')
    elif n in (113,213):
        await t.c('fx.preview.open',{});await asyncio.sleep(.5);t.select('effectPreview.size','full');t.select('effectPreview.range','playbackRange');t.click('effectPreview.render');await asyncio.sleep(.2)
        await t.c('draw.rectangle.add',{'elementId':t.ids['Bob'],'frame':1,'from':{'x':-60,'y':-60},'to':{'x':20,'y':20},'layer':'new'})
        t.rec('duringEdit',t.tree('effectPreview'));t.rec('beforeClose',await t.c('fx.preview.status.get',{}));t.click('tab.effectPreview.hide');await asyncio.sleep(.3)
        t.rec('closedDuringRender',await t.c('fx.preview.status.get',{}));await t.c('fx.preview.open',{});await asyncio.sleep(.6)
        await t.c('timeline.currentFrame.set',{'frame':96});await asyncio.sleep(.7)
        if t.js('!!'+t.q('effectPreview.picture')):
            import base64,numpy as np
            from PIL import Image
            raw=t.js(t.q('effectPreview.picture')+'.toDataURL("image/png")');a=Image.open(io.BytesIO(base64.b64decode(raw.split(',',1)[1]))).convert('RGBA');path=RUNTIME/'preview-edited.png';await t.c('render.frame.run',{'frame':96,'width':1920,'output':'file','path':str(path),'onConflict':'overwrite'});b=Image.open(path).convert('RGBA');delta=np.abs(np.asarray(a,dtype=int)-np.asarray(b,dtype=int)).max(axis=2);t.check('remaining range frames use edited state',int(delta.max())==0,{'worst':int(delta.max()),'differentPixels':int((delta>0).sum())})
        t.rec('reopened',t.tree('effectPreview'));await shot(t,'preview')
    elif n in (414,514,614):
        second=RUNTIME/'second-hook.animpkg';presets=(await t.c('fx.preset.list',{}))['presets'];chosen=[]
        for block,ty in zip(t.blocks,('hail','cloud','eruption')):
            preset=next(x for x in presets if x.get('particleType')==ty and x['source']=='builtin');await t.c('fx.preset.apply',{'effectId':t.ids['Nature'],'blockId':block['id'],'presetId':preset['id']});chosen.append(preset['id'])
        await t.c('project.saveAs',{'path':str(second),'onExists':'overwrite'});await t.c('app.context.set',{'elementId':t.ids['Bob'],'frame':24});await asyncio.sleep(.7);t.rec('secondPresets',chosen)
        if n==514:
            bid=t.blocks[0]['id'];await t.c('fx.block.set',{'blockId':bid,'values':{'simulationStart':-998,'maxParticles':3000}});await t.c('fx.params.set',{'effectId':t.ids['Nature'],'frame':24,'values':{'intensity':999}});await asyncio.sleep(1);await t.c('fx.block.seed.set',{'blockId':bid,'seed':223344});await asyncio.sleep(.02)
        if n==614:
            await t.c('fx.preview.open',{});await t.c('fx.preview.options.set',{'size':'full','defaultRange':'playbackRange'});await L.e.run_cmd(t.t.s,'fx.preview.render',{'startFrame':1,'endFrame':96,'size':'full'});t.rec('beforeRestartPreview',await t.c('fx.preview.status.get',{}))
        t.rec('beforeRestartCanvas',t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)'));t.rec('beforeRestartNotice',t.js(t.q('cameraView.particlesNotice')+'?.textContent??null'));t.rec('restart',t.js('window.__TAURI_INTERNALS__.invoke("restart_engine",{})'));await asyncio.sleep(2)
        t.rec('afterRestartCanvas',t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)'));t.rec('afterRestartPreview',t.tree('effectPreview'));t.rec('afterRestartPage',t.tree('properties.effect'))
        async with fresh_session(n) as s:
            async def read(command,params=None):
                env=await L.e.run_cmd(s,command,params or {})
                if env.get('status')!='ok':raise RuntimeError('fresh read refused: '+str(env))
                return env.get('result')
            block=await read('fx.block.get',{'effectId':t.ids['Nature'],'frame':24});t.rec('restartedBlock',block);t.check('restart keeps second project type',block['type']=='hail');t.check('restart changes canvas generation',t.out['afterRestartCanvas']['generation']>t.out['beforeRestartCanvas']['generation']);status=await read('fx.preview.status.get');t.check('restart clears preview frames',not status['cachedFrames'])
            native_menu(t,['File','Close Project']);await asyncio.sleep(.5)
            if t.js('!!'+t.q('message.discard')):t.click('message.discard');await asyncio.sleep(.5)
            state=await read('app.state.get');t.check('close project',state['project'] is None);t.rec('closedState',state)
    elif n in (14,114,714):
        first=RUNTIME/'baseline.animpkg';second=RUNTIME/'second.animpkg'
        for bid,ty in zip([b['id'] for b in t.blocks],('hail','cloud','eruption')):
            if n==714:
                presets=(await t.c('fx.preset.list',{}))['presets'];preset=next(x for x in presets if x.get('particleType')==ty and x['source']=='builtin');await t.c('fx.preset.apply',{'effectId':t.ids['Nature'],'blockId':bid,'presetId':preset['id']})
            else:await t.c('fx.block.type.set',{'blockId':bid,'type':ty})
        await t.c('project.saveAs',{'path':str(second),'onExists':'overwrite'})
        for situation in ('visible','waiting','rendering'):
            await t.c('project.open',{'path':str(first),'onUnsaved':'discard'});await t.c('app.context.set',{'elementId':t.ids['Nature'],'frame':24})
            if situation=='waiting':await t.c('fx.block.set',{'blockId':t.blocks[0]['id'],'values':{'simulationStart':-998,'maxParticles':3000}})
            if situation=='rendering':
                await t.c('fx.preview.open',{});await t.c('fx.preview.options.set',{'defaultRange':'playbackRange','size':'full'})
                await L.e.run_cmd(t.t.s,'fx.preview.render',{'startFrame':1,'endFrame':96,'size':'full'})
            if n in (114,714):await t.c('project.save',{})
            await t.c('project.open',{'path':str(second),'onUnsaved':'discard'});await t.c('app.context.set',{'elementId':t.ids['Nature'],'frame':24});await asyncio.sleep(.8)
            block=await t.c('fx.block.get',{'effectId':t.ids['Nature'],'frame':24});t.check(situation+' shows second type',block['type']=='hail');t.rec(situation,{'page':t.tree('properties.effect.block'),'types':t.tree('properties.effect.type.'),'preview':t.tree('effectPreview'),'canvas':t.js('JSON.parse('+t.q('cameraView.canvas')+'.dataset.ttValue)')})
        if n==714:
            native_menu(t,['File','Close Project']);await asyncio.sleep(.5)
            if t.js('!!'+t.q('message.discard')):t.click('message.discard');await asyncio.sleep(.5)
            state=await t.c('app.state.get',{});t.check('close second project',state['project'] is None,state);t.rec('closedPreview',t.tree('effectPreview'));return
        await shot(t,'second');t.rec('restartAnswer',t.js('window.__TAURI_INTERNALS__.invoke("restart_engine",{})'));await asyncio.sleep(2)
        t.rec('afterRestart',{'page':t.tree('properties.effect'),'preview':t.tree('effectPreview'),'body':t.js('document.body.innerText.slice(-1500)')});await shot(t,'restart')
    elif n==15:
        import zipfile
        from PIL import Image
        import numpy as np
        before={}
        for f in (24,48,80):
            await t.c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.7);before[f]=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}))
        src=RUNTIME/'baseline.animpkg';dst=RUNTIME/'unknown.animpkg';changed=[]
        with zipfile.ZipFile(src) as z,zipfile.ZipFile(dst,'w') as out:
            for name in z.namelist():
                raw=z.read(name)
                if name.endswith('.json') and b'particleType' in raw:
                    data=json.loads(raw)
                    def change(v):
                        if isinstance(v,dict):
                            if v.get('id')==t.blocks[1]['id'] and 'particleType' in v:v['particleType']='aurora';changed.append(name)
                            for x in v.values():change(x)
                        elif isinstance(v,list):
                            for x in v:change(x)
                    change(data);raw=json.dumps(data).encode()
                out.writestr(name,raw)
        t.check('second block patched in file',len(changed)==1,changed)
        if not changed:raise RuntimeError('file block representation not located')
        await t.c('project.open',{'path':str(dst),'onUnsaved':'discard'});await t.c('app.context.set',{'elementId':t.ids['Nature'],'frame':48});await asyncio.sleep(.7)
        t.rec('unknownPage',t.tree('properties.effect'));t.rec('unknownRows',await t.c('timeline.rows.list',{}));await shot(t,'unknown')
        comparisons=[]
        for f in (24,48,80):
            await t.c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.7);after=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));a=np.asarray(Image.open(io.BytesIO(before[f])).convert('RGB'),dtype=int);b=np.asarray(Image.open(io.BytesIO(after)).convert('RGB'),dtype=int);off=np.abs(a-b).max(axis=2);comparisons.append({'frame':f,'differentPixels':int((off>0).sum()),'worst':int(off.max())})
            t.check('unknown frame '+str(f)+' isolation',bool((off>0).any()) if f==48 else int(off.max())==0,comparisons[-1])
        t.rec('unknownPictures',comparisons);await t.c('timeline.currentFrame.set',{'frame':48});await asyncio.sleep(.5)
        t.click('properties.effect.type.snow');await asyncio.sleep(.5)
        t.check('type resolves unknown',(await t.c('fx.block.get',{'effectId':t.ids['Nature'],'frame':48}))['type']=='snow')
        L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5)
        t.check('undo restores unknown',(await t.c('fx.block.get',{'effectId':t.ids['Nature'],'frame':48}))['type']=='aurora')
        t.click('properties.effect.presets.type.rain');await asyncio.sleep(.3)
        t.click('properties.effect.presets.builtin.rain.normal');await asyncio.sleep(.5)
        t.check('preset resolves unknown',(await t.c('fx.block.get',{'effectId':t.ids['Nature'],'frame':48}))['type']=='rain')
        L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4)
        await t.c('project.save',{});await t.c('project.open',{'path':str(dst),'onUnsaved':'discard'})
        t.check('save reopen preserves unknown',(await t.c('fx.block.get',{'effectId':t.ids['Nature'],'frame':48}))['type']=='aurora')
    elif n in (16,116,616,716):
        await t.c('fx.preview.open',{});await asyncio.sleep(.5)
        for width in ((160,) if n in (616,716) else (330,160)):
            for panel in (('properties',) if n in (616,716) else ('properties','effectPreview')):
                ratio=t.js('devicePixelRatio');saved=t.page,t.handle
                await t.c('window.panel.set',{'panelId':panel,'visible':True,'floating':True,'geometry':{'x':120,'y':120,'width':round(width*ratio),'height':round(900*ratio)}});await asyncio.sleep(.8)
                t.page=float_page(panel);t.handle=D.u32.GetForegroundWindow()
                if t.handle==t.mainhandle:raise RuntimeError('floating panel did not become foreground')
                if panel=='properties':t.click('properties.page.element')
                t.rec(panel+str(width),t.tree(panel))
                await shot(t,panel+str(width))
                t.rec(panel+str(width)+'overflow',t.js('({innerWidth,body:document.body.scrollWidth,panel:document.querySelector('+json.dumps('[data-tt-id="'+panel+'"]')+').scrollWidth,dpr:devicePixelRatio})'))
                t.rec(panel+str(width)+'scrollports',t.js('[...document.querySelectorAll("*")].filter(e=>e.clientWidth>0&&e.scrollWidth>e.clientWidth+1&&["auto","scroll"].includes(getComputedStyle(e).overflowX)).map(e=>({id:e.dataset.ttId,cls:e.className,client:e.clientWidth,scroll:e.scrollWidth,rect:e.getBoundingClientRect().toJSON()}))'))
                if n==716:t.rec('narrowTypeBoxes',t.js('[...document.querySelectorAll("[data-tt-id^=\\"properties.effect.type.\\"]")].map(e=>({id:e.dataset.ttId,button:e.getBoundingClientRect().toJSON(),group:e.closest("fieldset").getBoundingClientRect().toJSON()}))'))
                t.page,t.handle=saved;await t.c('window.panel.set',{'panelId':panel,'visible':True,'floating':False});await asyncio.sleep(.5)
    elif n in (117,217):
        peg=(await t.c('element.create',{'type':'peg','name':'Function Peg'}))['elementIds'][0]
        for f,rotation in ((1,0),(96,30)):await t.c('anim.transform.set',{'nodeIds':[peg],'frame':f,'target':'key','rotation':rotation})
        await t.c('anim.functionEditor.open',{'nodeId':peg,'channel':'rotation'});await asyncio.sleep(.6);t.rec('functionEditor',t.tree('functionEditor'));t.check('peg function editor opens',bool(t.tree('functionEditor')));await t.c('window.panel.set',{'panelId':'functionEditor','visible':False})
        fx=(await t.c('fx.create',{'type':'blur','startFrame':1,'duration':96,'childIds':[t.ids['Bob']],'params':{'radius':11} if n==217 else {}}))['effectIds'][0];await t.c('app.context.set',{'elementId':fx,'frame':24});await asyncio.sleep(.5);t.click('properties.page.element')
        presets=[p for p in (await t.c('fx.preset.list',{}))['presets'] if p.get('effectType')=='blur' and p['source']=='builtin'];preset=presets[0];ident='properties.effect.presets.'+preset['id'];reach(t,ident);p=await position(t);t.click(ident);await asyncio.sleep(.6);t.check('Blur preset one step',await position(t)==p+1);t.rec('Blur preset',{'preset':await t.c('fx.preset.get',{'presetId':preset['id']}),'values':await t.c('fx.params.get',{'effectId':fx,'frame':24})})
        for i in range(20):await t.c('element.rename',{'elementId':t.ids['Bob'],'name':'Last twenty '+str(i)})
        t.click('properties.page.element');p=await position(t);positions=[]
        for redo in (False,True):
            for i in range(20):
                want=p-19+i if redo else p-i-1;L.key(0x59 if redo else 0x5a,0x11,h=t.handle,pause=.1)
                for _ in range(20):
                    got=await position(t)
                    if got==want:break
                    await asyncio.sleep(.05)
                else:raise RuntimeError('undo/redo key had no effect; wanted '+str(want)+' got '+str(got)+' focus '+str(t.js('document.activeElement.dataset.ttId')))
                positions.append(got)
            t.check('twenty '+('redo' if redo else 'undo'),await position(t)==(p if redo else p-20))
        t.rec('twenty positions',positions)
    elif n==17:
        for kind in ('colourTransform','dropShadow','blur','shake'):
            fx=(await t.c('fx.create',{'type':kind,'startFrame':1,'duration':96,'childIds':[t.ids['Bob']]}))['effectIds'][0]
            await t.c('app.context.set',{'elementId':fx,'frame':24});await asyncio.sleep(.6)
            sliders=[r for r in t.tree('properties.effect') if r['id'].endswith('.slider') and not r.get('disabled')]
            if not sliders:raise RuntimeError('no enabled slider on '+kind)
            ident=sliders[0]['id'];reach(t,ident);r=t.rect(ident);p=await position(t);t.drag([r['x']+r['width']*.3,r['y']+r['height']/2],[r['x']+r['width']*.6,r['y']+r['height']/2]);t.check(kind+' slider one step',await position(t)==p+1)
            t.rec(kind,t.tree('properties.effect'))
        for i in range(20):await t.c('element.rename',{'elementId':t.ids['Bob'],'name':'Bob '+str(i)})
        p=await position(t)
        for _ in range(20):L.key(0x5a,0x11,h=t.handle,pause=.05)
        t.check('twenty undo',await position(t)==p-20)
        for _ in range(20):L.key(0x59,0x11,h=t.handle,pause=.05)
        t.check('twenty redo',await position(t)==p)
        await t.c('project.save',{});before=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}))
        await t.c('project.open',{'path':str(RUNTIME/'baseline.animpkg'),'onUnsaved':'discard'});await asyncio.sleep(.8)
        after=D.c42.png_of(await L.e.run_cmd(t.t.s,'inspect.screenshot',{'target':'cameraView'}));t.check('reopen same picture',before==after)
        t.click('effectTools.allEffects');await asyncio.sleep(.5);t.rec('effectsOff',await t.c('fx.allEffects.get',{}));t.click('effectTools.allEffects');await asyncio.sleep(.5);t.rec('effectsOn',await t.c('fx.allEffects.get',{}));await shot(t,'neighbours')
