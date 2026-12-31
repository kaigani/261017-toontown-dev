import asyncio, base64, ctypes, io, json, math, time
from review_live import D, Test, key, text, front, button, OUT, FILES
from helpers import main, editor, opened, fields, value, typed, tabto, drag, colourdrag, get, hist, capture, close, mapping, summary, handles, pick
from PIL import Image

async def layout(t,central='drawingView'):
    other='cameraView' if central=='drawingView' else 'drawingView'
    await t.c('workspace.layout.set',{'layout':{'centralPanel':central,'corners':'sides','docks':{'right':[{'tabs':['colour'],'current':'colour','size':330}],'bottom':[{'tabs':[other],'current':other,'size':330}]},'floating':[],'toolPalettes':[{'id':'drawingTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]},'fullScreen':{'centralPanel':central,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}})
    for view in ('drawingView','cameraView'):
        await t.c('view.zoom.set',{'viewId':view,'zoom':.7})
    await asyncio.sleep(1)

async def pixels(t,label,view='drawingView',points=None):
    main(t);await asyncio.sleep(.4)
    r=t.rect(view+'.canvas')
    raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png','clip':{**{k:r[k] for k in ('x','y','width','height')},'scale':1}})['result']['data'])
    if len(raw)>=300000:raise RuntimeError('capture too large')
    path=OUT/f'step{t.n:02}-{label}-{view}.png';path.write_bytes(raw)
    im=Image.open(io.BytesIO(raw)).convert('RGB');m=(await t.c('draw.viewMapping.get',{'view':view}))['drawingToView']
    if points is None:
        points={}
        for name in ('Red','Green','Fade','Glow','Tex'):
            x,y=t.ids[name+'Point']
            for k,(dx,dy) in enumerate([(-25,-20),(25,-20),(-25,20),(25,20)] if name=='Tex' else [(-25,0),(25,0)] if name in ('Fade','Glow') else [(0,0)]):points[name+str(k)]=[x+dx,y+dy]
    samples={}
    for name,pt in points.items():
        x,y=D.c42.apply(m,*pt);xy=[round(x),round(y)]
        samples[name]={'drawing':pt,'xy':xy,'rgb':im.getpixel(xy) if 0<=xy[0]<im.width and 0<=xy[1]<im.height else None}
    t.rec(label+'-'+view,{'samples':samples,'mapping':m,'summary':summary(t,view),'capture':path.name})
    return samples,im

async def canvas_pixels(t,label):
    expr='new Promise(resolve=>requestAnimationFrame(()=>resolve('+t.q('drawingView.canvas')+'.querySelector("canvas").toDataURL("image/png"))))'
    ans=t.page.call('Runtime.evaluate',{'expression':expr,'returnByValue':True,'awaitPromise':True});raw=base64.b64decode(ans['result']['result']['value'].split(',',1)[1]);p=OUT/f'step{t.n:02}-{label}-canvas.png'
    if len(raw)>=300000:raise RuntimeError('canvas capture too large')
    p.write_bytes(raw);im=Image.open(io.BytesIO(raw)).convert('RGB');r=t.rect('drawingView.canvas');m=(await t.c('draw.viewMapping.get',{'view':'drawingView'}))['drawingToView'];x,y=D.c42.apply(m,*t.ids['RedPoint']);rgb=im.getpixel((round(x*im.width/r['width']),round(y*im.height/r['height'])));t.rec(label+'Canvas',{'capture':p.name,'Red':rgb});return rgb

def inv(m,x,y):
    a,b,c,d,e,f=m;det=a*d-b*c
    return ((d*(x-e)-c*(y-f))/det,(-b*(x-e)+a*(y-f))/det)

def content(sw):return {k:v for k,v in sw['swatch'].items() if k!='rev'}

async def expected(t,samples,style):
    checks=[]
    for k,s in samples.items():
        name=k.rstrip('0123456789');sw=await get(t,name);v=sw['swatch']['values'][style]
        if 'rgba' in v:rgba=v['rgba'];want=tuple(int(rgba[j:j+2],16) for j in (1,3,5))
        else:
            mp=await mapping(t,name);mat=mp.get('mapping',mp);mat=mat.get('matrix',mat) if isinstance(mat,dict) else mat
            x,y=inv(mat,*s['drawing'])
            if name=='Tex':
                if v.get('tile'):x%=1;y%=1
                want=([(255,0,0),(0,255,0),(0,0,255),(255,255,0)] if style==t.ids['day'] else [(128,0,128),(0,128,128),(128,128,0),(200,80,40)])[int(x>=.5)+2*int(y>=.5)]
            else:
                z=min(1,max(0,math.hypot(x-.5,y-.5)*2 if name=='Glow' else x));st=v['stops'];a,b=st[0]['rgba'],st[-1]['rgba'];want=tuple(round(int(a[j:j+2],16)*(1-z)+int(b[j:j+2],16)*z) for j in (1,3,5))
        got=s['rgb'];checks.append({'sample':k,'expected':want,'actual':got,'pass':got is not None and max(abs(a-b) for a,b in zip(got,want))<=6})
    t.check('samples match independently computed style',all(r['pass'] for r in checks),checks)

async def held_case(t,name,handle,label,view='drawingView',cancel=False,external=False):
    import numpy as np
    await t.c('view.active.set',{'viewId':view});await t.c('tool.active.set',{'toolId':'editTexture'});await pick(t,name,view)
    before=await mapping(t,name);history=await t.c('edit.history.get',{})
    _,im0=await pixels(t,label+'-before',view);hs=handles(t,view)
    if handle==-1:
        centre=[(hs[0][j]+hs[2][j])/2 for j in (0,1)];vx,vy=hs[0][0]-centre[0],hs[0][1]-centre[1];length=math.hypot(vx,vy);a=[hs[0][0]+12*vx/length,hs[0][1]+12*vy/length]
    else:a=hs[handle]
    b=[a[0]+24,a[1]-17];drag(t,a,b,True)
    _,held=await pixels(t,label+'-held',view);t.rec(label+'HeldMapping',await mapping(t,name));t.check(label+' pending mapping unchanged',(await mapping(t,name))==before)
    if cancel:key(0x1b,h=t.handle)
    if external:
        # A document change while the button is held, using the allowed interleaving path.
        task=asyncio.create_task(t.c('colour.paint.apply',{'objectIds':[t.ids['GreenZone']],'colourId':t.ids['Glass']}));await asyncio.sleep(.3);t.rec(label+'ExternalCompletedWhileHeld',task.done())
    button(False,h=t.handle)
    if external:t.rec(label+'External',await task)
    await asyncio.sleep(.7);after=await mapping(t,name);_,released=await pixels(t,label+'-released',view)
    aa=np.asarray(held,dtype=int);bb=np.asarray(released,dtype=int);delta=np.abs(aa-bb)
    restored_delta=int(np.abs(np.asarray(im0,dtype=int)-bb).max())
    t.rec(label+'Comparison',{'maxChannelDifference':int(delta.max()),'beforeReleasedMaxDifference':restored_delta,'changedPixels':int(np.any(np.asarray(im0)!=np.asarray(held),axis=2).sum()),'beforeMapping':before,'afterMapping':after,'historyBefore':history,'historyAfter':await t.c('edit.history.get',{}),'notice':t.js('document.body.innerText.slice(-1800)')})
    if not cancel and not external:
        t.check(label+' released mapping changed',after!=before);t.check(label+' held equals released',delta.max()<=2)
    if cancel:
        t.check(label+' Escape picture',restored_delta<=2);t.check(label+' Escape mapping',before==after);t.check(label+' Escape no step',(await t.c('edit.history.get',{}))['position']==history['position'])

def native_menu(t,path):
    from review_live import move_screen
    main(t);h=front(t.handle);menu=D.u32.GetMenu(h)
    for depth,label in enumerate(path):
        labels=D.menu_labels(menu)
        if label not in labels:raise RuntimeError('native menu missing '+label+' in '+str(labels))
        index=labels.index(label);r=D.wintypes.RECT()
        if not D.u32.GetMenuItemRect(h,menu,index,ctypes.byref(r)):raise RuntimeError('menu rect absent')
        x,y=(r.left+r.right)/2,(r.top+r.bottom)/2
        if depth:
            # Go down into this popup before crossing right; a diagonal over the adjacent menu-bar label switches menus.
            p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p));move_screen(p.x,y,h)
        move_screen(x,y,h);button(True,h=h);button(False,h=h);time.sleep(.2);menu=D.u32.GetSubMenu(menu,index)
    info=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(info).value=72;D.u32.GetGUIThreadInfo(0,ctypes.byref(info));active=bool(ctypes.c_uint.from_buffer(info,4).value&4);t.rec('nativeMenuActive',active)
    if active:raise RuntimeError('native menu still active after selection')

async def order(t,label):
    await asyncio.sleep(.5);got=[r['id'].removeprefix('colour.swatch.') for r in t.tree('colour.swatch.')];want=[s['colourId'] for s in (await t.c('colour.swatch.list',{'paletteId':t.ids['pal']}))['swatches']];t.check(label+' order',got==want,{'panel':got,'agent':want})

async def batch(t,label,steps):
    response=await D.e2e.call(t.t.s,'batch',{'label':label,'atomic':True,'steps':steps});t.rec(label,response)
    if response.get('status')=='error':raise RuntimeError('batch failed '+str(response))

async def run_step(t,n):
    c=t.c;i=t.ids
    await hist(t,'before')
    if n==13:
        import chooser_steps
        await chooser_steps.run(t);await hist(t,'after');return
    if n==310:
        from native_frames import Frames
        await opened(t);colourdrag(t);body_frames=[];original=t.page.ws.recv
        def receive_body():
            raw=original()
            try:
                event=json.loads(raw)
                if event.get('method')=='Runtime.consoleAPICalled':
                    for arg in event['params'].get('args',[]):
                        val=arg.get('value')
                        if isinstance(val,str) and val.startswith('__r2Body:'):body_frames.append(json.loads(val[len('__r2Body:'):]))
            except (ValueError,KeyError,TypeError):pass
            return raw
        t.page.ws.recv=receive_body;t.page.call('Runtime.enable',{});t.js('(()=>{let count=0;const tick=()=>{console.log("__r2Body:"+JSON.stringify({time:Date.now(),text:document.body.innerText}));if(++count<90)requestAnimationFrame(tick)};requestAnimationFrame(tick);return true})()');await asyncio.sleep(.1)
        origin=D.wintypes.POINT();D.u32.ClientToScreen(t.handle,ctypes.byref(origin));ratio=t.js('devicePixelRatio');rect=[origin.x,origin.y,round(t.js('innerWidth')*ratio),round(t.js('innerHeight')*ratio)];frames=Frames(rect);frames.start();sent=time.perf_counter();await c('colour.swatch.delete',{'colourId':i['Red']});answered=time.perf_counter();await asyncio.sleep(.5);t.rec('deletionFrames',frames.finish(sent,OUT,'step310',(15,15)));t.rec('editorAnimationFrames',body_frames);t.rec('deletedNoticeObserved',any('The colour was deleted' in row['text'] for row in body_frames));t.rec('commandMilliseconds',round((answered-sent)*1000,2));main(t);t.rec('noticeAfter',t.js('document.body.innerText.slice(-1000)'));t.rec('editorClosed',not D.u32.FindWindowW(None,'Colour Editor'));await hist(t,'after');return
    if n==1:
        await layout(t)
        for style in ('night','day'):
            t.select('colour.style',i[style])
            for view in ('drawingView','cameraView'):
                ss,_=await pixels(t,style,view);await expected(t,ss,i[style])
    elif n==2:
        await layout(t,'cameraView');t.select('colour.style',i['night'])
        await c('window.panel.set',{'panelId':'drawingView','visible':False});await c('window.panel.set',{'panelId':'drawingView','visible':True,'focus':True})
        for label in ('hide-show','frame-back','edit','save','reopen'):
            if label=='frame-back':await c('app.context.set',{'frame':2});await c('app.context.set',{'frame':1})
            if label=='edit':await c('colour.swatch.set',{'colourId':i['Green'],'styleId':i['night'],'rgba':'#005000FF'})
            if label=='save':await c('project.saveAs',{'path':str(FILES/'night.animpkg'),'onExists':'overwrite'})
            if label=='reopen':await c('project.close',{'onUnsaved':'discard'});await c('project.open',{'path':str(FILES/'night.animpkg'),'onUnsaved':'discard'})
            ss,_=await pixels(t,label);await expected(t,ss,i['night'])
        rendered=t.rec('render',await c('render.frame.run',{'frame':1,'width':960,'height':540,'output':'file','path':str(OUT/'step02-render.png'),'onConflict':'overwrite'}))
        ss,_=await pixels(t,'camera','cameraView');im=Image.open(rendered['path']).convert('RGB');comparison=[]
        for name,s in ss.items():
            x,y=inv(rendered['imageToCamera'],s['drawing'][0]/100,s['drawing'][1]/100);rgb=im.getpixel((round(x),round(y)));comparison.append({'sample':name,'camera':s['rgb'],'render':rgb,'delta':max(abs(a-b) for a,b in zip(rgb,s['rgb']))})
        t.check('frame equals Camera',all(r['delta']<=6 for r in comparison),comparison)
    elif n==3:
        await layout(t);s2=(await c('storyline.scene.create',{'name':'Night scene','makeCurrent':False}))['sceneId'];scene=(await c('app.state.get',{}))['sceneId']
        el2=(await c('library.element.duplicate',{'elementId':i['el'],'targetSceneId':s2}))['elementIds'][0]
        await c('app.context.set',{'sceneId':s2,'elementId':el2,'frame':1});await c('colour.style.select',{'paletteId':i['pal'],'styleId':i['night']})
        for label,sid,el,sty in [('day-scene',scene,i['el'],'day'),('night-scene',s2,el2,'night')]:
            await c('app.context.set',{'sceneId':sid,'elementId':el,'frame':1})
            for view in ('drawingView','cameraView'):
                ss,_=await pixels(t,label,view);await expected(t,ss,i[sty])
        t.select('colour.style',i['day']);t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.7)
        for view in ('drawingView','cameraView'):
            ss,_=await pixels(t,'undo-style',view);await expected(t,ss,i['night'])
    elif n==4:
        # Keep neighbours visible away from the current drawing.
        for name,frame,dy in [('Before',1,-110),('After',3,110)]:
            await c('element.drawing.create',{'elementId':i['el'],'name':name,'exposeFrom':frame,'exposeTo':frame})
            await c('app.context.set',{'frame':frame})
            rr=await c('draw.rectangle.add',{'from':{'x':-280,'y':dy-25},'to':{'x':-220,'y':dy+25},'layer':'new'})
            await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':i['Red']})
        await c('app.context.set',{'frame':2});await c('drawAid.onionSkin.set',{'enabled':True,'previous':1,'next':1})
        await c('drawAid.onionSkinStyle.set',{'outline':False,'transparency':False,'colourShading':False});t.select('colour.style',i['night'])
        ss,_=await pixels(t,'onions',points={'Before':[-250,-110],'After':[-250,110]});t.check('neighbours Night',all(s['rgb']==(128,0,0) for s in ss.values()),ss)
        await c('tool.active.set',{'toolId':'dropper'});await t.canvas_click(-250,0)
        t.rec('dropper',await c('colour.current.get',{}));picked=t.rec('pickedNight',await c('colour.pick',{'point':{'x':-250,'y':0},'space':'drawing','drawingId':i['drawing']}));t.check('dropper Night rgba',picked['rgba']=='#800000FF')
    elif n==5:
        await opened(t);colourdrag(t);pending=fields(t);main(t);t.click(t.sw('Green'));await asyncio.sleep(.8)
        t.rec('panelFocus',t.js('document.activeElement.dataset.ttId'));t.rec('redCommitted',await get(t));await hist(t,'retarget-history');editor(t);t.rec('target',t.tree('colourEditor'));await capture(t,'green')
        t.check('Green target',t.js(t.q('colourEditor.name')+'.value')=='Green');main(t);key(0x28,h=t.handle);await asyncio.sleep(.7);editor(t);t.check('arrow follows Glass',t.js(t.q('colourEditor.name')+'.value')=='Glass');await close(t)
    elif n==6:
        second=await c('colour.palette.create',{'name':'Second','makeCurrent':False,'swatches':[{'name':'Blue','value':{'rgba':'#0000FFFF'}}]})
        empty=await c('colour.palette.create',{'name':'Empty','makeCurrent':False,'swatches':[]})
        for sw in (await c('colour.swatch.list',{'paletteId':empty['paletteId']}))['swatches']:await c('colour.swatch.delete',{'colourId':sw['colourId']})
        for idx,mode in enumerate(('dropper','add','palette','agent','empty')):
            await c('colour.current.set',{'colourId':i['Red']});await opened(t);colourdrag(t);typed(t,'colourEditor.field.g',40+idx*25);main(t)
            if mode=='dropper':await c('tool.active.set',{'toolId':'dropper'});await t.canvas_click(-130,0)
            if mode=='add':t.click('colour.addColour')
            if mode=='palette':t.select('colour.palette',second['paletteId'])
            if mode=='agent':await c('colour.current.set',{'colourId':i['Green']})
            if mode=='empty':t.select('colour.palette',empty['paletteId'])
            await asyncio.sleep(1);t.rec(mode+'Current',await c('colour.current.get',{}));t.rec(mode+'Red',await get(t));await hist(t,mode+'History')
            if mode=='empty':t.check('empty closes',not D.u32.FindWindowW(None,'Colour Editor'))
            else:editor(t);t.rec(mode+'Target',t.tree('colourEditor'));await close(t)
            await c('colour.palette.select',{'paletteId':i['pal']})
    elif n==7:
        before=await get(t)
        for ok in (True,False):
            await opened(t);typed(t,'colourEditor.name','Crimson');t.click('colourEditor.deformable');colourdrag(t);await capture(t,'pending-'+str(ok));await close(t,ok);t.rec('after-'+str(ok),await get(t));await hist(t,'history-'+str(ok))
            if ok:t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5);t.rec('undone',await get(t));t.check('undo restores name flag values',content(await get(t))==content(before))
    elif n==8:
        before=await get(t)
        for ok in (True,False):
            await opened(t);t.select('colourEditor.kind','gradient');a=t.centre('colourEditor.stop.0');drag(t,a,[a[0]+45,a[1]]);t.select('colourEditor.kind','solid');t.select('colourEditor.kind','gradient');await close(t,ok);t.rec('after-'+str(ok),await get(t));await hist(t,'history-'+str(ok))
            if ok:t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5);t.rec('undone',await get(t));t.check('undo both styles',content(await get(t))==content(before))
            else:t.check('cancel both styles',content(await get(t))==content(before))
        await opened(t);t.select('colourEditor.kind','gradient');await c('colour.swatch.set',{'colourId':i['Green'],'rgba':'#112233FF'});t.select('colourEditor.shape','radialGradient');await close(t,True);await hist(t,'interleaved')
        for k in range(3):t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4);t.rec('undo'+str(k),{'red':await get(t),'green':await get(t,'Green')});await hist(t,'undoHistory'+str(k))
    elif n==9:
        await opened(t);t.typefield('colourEditor.name','');key(9,h=t.handle);await asyncio.sleep(.5);await capture(t,'empty-blur');tabto(t,'colourEditor.ok');t.click('colourEditor.ok');t.rec('emptyFocus',t.js('document.activeElement.dataset.ttId'));t.rec('emptySwatch',await get(t));t.check('empty stays open',bool(D.u32.FindWindowW(None,'Colour Editor')))
        typed(t,'colourEditor.name','Green');await capture(t,'duplicate');t.rec('duplicateBody',t.js('document.body.innerText'));t.click('colourEditor.ok');await asyncio.sleep(.5);main(t);t.rec('afterDuplicate',await get(t));t.rec('editorAfterDuplicate',bool(D.u32.FindWindowW(None,'Colour Editor')))
        if D.u32.FindWindowW(None,'Colour Editor'):editor(t);await close(t)
    elif n==10:
        for mode in ('delete','set'):
            target='Red' if mode=='delete' else 'Green';await opened(t,target);colourdrag(t);await capture(t,mode+'pending')
            await c('colour.swatch.delete',{'colourId':i[target]}) if mode=='delete' else await c('colour.swatch.set',{'colourId':i[target],'rgba':'#112233FF'})
            await asyncio.sleep(.7);main(t);t.rec(mode+'notice',t.js('document.body.innerText.slice(-2000)'));await pixels(t,mode+'cleared');t.rec(mode+'responsive',await c('app.state.get',{}))
            if D.u32.FindWindowW(None,'Colour Editor'):editor(t);t.rec(mode+'editorNotice',t.js('document.body.innerText'));await capture(t,mode+'notice');await close(t)
    elif n==11:
        from review_live import move_screen
        for name in ('Red','Fade','Tex'):
            await opened(t,name)
            h=t.handle;r=D.wintypes.RECT();D.u32.GetWindowRect(h,ctypes.byref(r));a=[r.right-3,r.bottom-3];b=[r.left+373,r.top+636];move_screen(*a,h);button(True,h=h)
            for k in range(1,13):move_screen(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h)
            button(False,h=h);await asyncio.sleep(.5);prefix='textureProperties' if name=='Tex' else 'colourEditor';t.rec(name+'Controls',t.tree(prefix));await t.shot(name,prefix)
            h=t.handle;r=D.wintypes.RECT();D.u32.GetWindowRect(h,ctypes.byref(r));a=[r.right-3,r.bottom-3];b=[r.left+260,r.top+260]
            move_screen(*a,h);button(True,h=h)
            for k in range(1,13):move_screen(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h)
            button(False,h=h);await asyncio.sleep(.6);t.rec(name+'MinViewport',t.js('({w:innerWidth,h:innerHeight})'));await t.shot(name+'-minimum',None)
            # Read all field positions after real Tabs scroll each control into sight.
            ids=t.js('[...document.querySelectorAll("input,select,button")].filter(e=>e.dataset.ttId&&!e.disabled&&(e.type!=="radio"||e.checked)).map(e=>e.dataset.ttId)')
            reached=[]
            for ident in ids:tabto(t,ident);reached.append({'id':ident,'rect':t.rect(ident)})
            t.rec(name+'Reachable',reached)
            t.click(prefix+'.cancel');await asyncio.sleep(.6);main(t)
    elif n==12:
        await opened(t);initial=fields(t);t.click('colourEditor.axis.h')
        for k,(fx,fy) in enumerate(((.06,.06),(.94,.06),(.06,.94),(.94,.94))):
            r=t.rect('colourEditor.area');a=[r['x']+r['width']*fx,r['y']+r['height']*fy]
            raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png'})['result']['data']);im=Image.open(io.BytesIO(raw)).convert('RGB');want=im.getpixel((round(a[0]),round(a[1])))
            t.move(*a);button(True,h=t.handle);button(False,h=t.handle);await asyncio.sleep(.3);got=[value(t,x) for x in 'rgb'];t.check('corner '+str(k)+' matches picture',max(abs(x-y) for x,y in zip(want,got))<=4,{'beforePixel':want,'chosen':got,'point':a});marker=t.js('document.querySelector(".colour-editor-marker").getBoundingClientRect().toJSON()');t.check('corner '+str(k)+' marker',abs(marker['x']+marker['width']/2-a[0])<=2 and abs(marker['y']+marker['height']/2-a[1])<=2,marker);await capture(t,'corner'+str(k))
        t.click('colourEditor.previousChip');t.rec('restored',fields(t));t.check('previous restores',fields(t)==initial);await close(t,True);await hist(t,'previousHistory')
    elif n==13:
        async def chooser_case(label,opener,field,typed_id=None):
            t.click(opener);await asyncio.sleep(.4)
            if typed_id:typed(t,typed_id,'123')
            t.click(field);await asyncio.sleep(.4);t.rec(label+'Chooser',t.tree('colourChooser'));await t.shot(label,None)
            for action in ('ok','cancel','escape'):
                if action!='ok':t.click(field)
                if action=='escape':key(0x1b,h=t.handle)
                else:t.click('colourChooser.'+action)
                t.check(label+' '+action+' closes chooser',not t.js('!!'+t.q('colourChooser.ok')))
            t.rec(label+'DialogKept',t.js('document.body.innerText.slice(-2500)'))
        await c('ui.preferences.open',{'category':'drawingAids'});await asyncio.sleep(.5)
        # Preferences are already open; select and scroll real fields by Tab.
        for label,field in [('preferences-top','pref.drawing.onionSkin.previousColour.chooser'),('preferences-bottom','pref.drawing.onionSkin.nextColour.chooser')]:
            tabto(t,field);t.click(field);t.rec(label+'Chooser',t.tree('colourChooser'));await t.shot(label,None);t.click('colourChooser.ok');t.click(field);t.click('colourChooser.cancel');t.click(field);key(0x1b,h=t.handle);t.check(label+' Escape keeps preferences',t.js('!!'+t.q('preferences')))
        t.click('preferences.cancel')
        await c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});sk=(await c('anim.skeleton.create',{'name':'Skeleton'}))['skeletonId'];await c('app.context.set',{'elementId':sk,'frame':1});await asyncio.sleep(.5);t.click('properties.page.element');tabto(t,'properties.skeleton.boneColour');t.click('properties.skeleton.boneColour');await t.shot('properties',None);t.click('colourChooser.ok');t.click('properties.skeleton.boneColour');t.click('colourChooser.cancel');t.click('properties.skeleton.boneColour');key(0x1b,h=t.handle)
        t.rec('remainingCause','Marker dialog and Element Colours routes require locating their current menu controls; no claims made for these yet.')
    elif n==14:
        for percent in (100,150):
            t.page.call('Runtime.evaluate',{'expression':'window.__TAURI_INTERNALS__.invoke("layout_check_view", {zoom:'+str(percent/100)+'})','awaitPromise':True,'returnByValue':True});await asyncio.sleep(.4);original=await canvas_pixels(t,'original'+str(percent))
            for mode in ('tintOffset','tintBlend'):
                label=mode+str(percent);t.menu(mode);await asyncio.sleep(.5);prefix='colour.'+mode;t.rec(label+'Controls',t.tree(prefix));await t.shot(label,None)
                typed(t,prefix+('.red' if mode=='tintOffset' else '.colour.field.b'),-100 if mode=='tintOffset' else 255);await asyncio.sleep(.5);preview=await canvas_pixels(t,label+'-preview');await t.shot(label+'-preview',None);tabto(t,prefix+'.cancel');t.click(prefix+'.cancel');restored=await canvas_pixels(t,label+'-cancel');t.check(label+' Cancel restores',original==restored);t.check(label+' live preview',preview!=original,{'original':original,'preview':preview})
        t.rec('scaling','Main-window captures repeated at 150 percent through the builder diagnostic zoom helper. It only changes the main window; no editor 150 percent capture is claimed.')
    elif n==15:
        await layout(t)
        pts={'Tex0':[205,-10],'Tex1':[255,-10],'Tex2':[205,10],'Tex3':[255,10]}
        rendered=t.rec('initialRender',await c('render.frame.run',{'frame':1,'width':960,'height':540,'output':'file','path':str(OUT/'step15-initial-render.png'),'onConflict':'overwrite'}));renderim=Image.open(rendered['path']).convert('RGB')
        for view in ('drawingView','cameraView'):
            for label,zoom in [('fit',.7),('400',4),('25',.25)]:
                await c('view.zoom.set',{'viewId':view,'zoom':zoom});await c('view.pan.set',{'viewId':view,'centre':{'x':230 if view=='drawingView' else 2.3,'y':0}})
                ss,_=await pixels(t,label,view,pts);await expected(t,ss,i['day']);comparison=[]
                for name,s in ss.items():
                    x,y=inv(rendered['imageToCamera'],s['drawing'][0]/100,s['drawing'][1]/100);rgb=renderim.getpixel((round(x),round(y)));comparison.append({'sample':name,'view':s['rgb'],'render':rgb,'delta':max(abs(a-b) for a,b in zip(rgb,s['rgb']))})
                t.check(view+' '+label+' equals final frame',all(r['delta']<=6 for r in comparison),comparison)
        await c('colour.swatch.set',{'colourId':i['Tex'],'tile':True});await c('colour.paint.apply',{'objectIds':[i['TexZone']],'colourId':i['Tex']});mp=await mapping(t,'Tex');t.rec('tileMapping',mp)
        mat=list(mp['matrix']);mat[0]=50;mat[3]=-40;await c('colour.fillMapping.set',{'objectIds':[i['TexZone']],'mapping':{'matrix':mat}})
        for tile in (True,False):
            await c('colour.swatch.set',{'colourId':i['Tex'],'tile':tile});await c('colour.fillMapping.set',{'objectIds':[i['TexZone']],'mapping':{'matrix':mat}})
            tp={f'Tex{q+4*j}':[192.5+(q%2)*25+(j%2)*50,30-(q//2)*20-(j//2)*40] for j in range(4) for q in range(4)};tp['Empty']=[290,60]
            for view in ('drawingView','cameraView'):
                await c('view.zoom.set',{'viewId':view,'zoom':1});ss,_=await pixels(t,'tile'+str(tile),view,tp)
                if tile:await expected(t,{k:v for k,v in ss.items() if k!='Empty'},i['day'])
                else:
                    await expected(t,{k:ss[k] for k in ('Tex0','Tex1','Tex2','Tex3')},i['day']);outside={k:v for k,v in ss.items() if k not in ('Tex0','Tex1','Tex2','Tex3','Empty')};t.check(view+' tile off outside one copy empty',all(v['rgb']==ss['Empty']['rgb'] for v in outside.values()),{'outside':outside,'empty':ss['Empty']})
        t.rec('render',await c('render.frame.run',{'frame':1,'width':960,'height':540,'output':'file','path':str(OUT/'step15-render.png'),'onConflict':'overwrite'}))
    elif n==16:
        for name,index,label in [('Fade',1,'linear'),('Glow',1,'radial'),('Tex',2,'corner'),('Tex',5,'side'),('Tex',-1,'rotation')]:await held_case(t,name,index,label)
    elif n==17:
        await held_case(t,'Fade',1,'escape',cancel=True);await held_case(t,'Fade',1,'external',external=True)
    elif n==18:
        await layout(t,'cameraView');peg=(await c('element.create',{'type':'peg','name':'Rotating peg'}))['elementIds'][0]
        await c('element.parent.set',{'elementIds':[i['el']],'parentId':peg});await c('anim.transform.set',{'nodeIds':[peg],'target':'static','rotation':23});await c('app.context.set',{'elementId':i['el'],'frame':1})
        for name,index,label in [('Fade',1,'linear'),('Glow',1,'radial'),('Tex',2,'corner'),('Tex',5,'side'),('Tex',-1,'rotation')]:await held_case(t,name,index,'peg-'+label,'cameraView')
        await c('element.parent.remove',{'elementIds':[i['el']]});await c('colour.swatch.set',{'colourId':i['Fade'],'deformable':True});sk=(await c('anim.skeleton.create',{'skinIds':[i['el']]}))['skeletonId']
        b1=(await c('anim.bone.create',{'skeletonId':sk,'root':{'x':-.6,'y':0},'tip':{'x':0,'y':0}}))['boneId'];b2=(await c('anim.bone.create',{'skeletonId':sk,'parentBoneId':b1,'tip':{'x':.6,'y':0}}))['boneId'];await c('anim.bone.pose.set',{'bones':[{'boneId':b2,'rotation':25}],'frame':1});await c('app.context.set',{'elementId':i['el'],'frame':1});await held_case(t,'Fade',1,'skin','cameraView')
    elif n==19:
        import psutil, shutil
        free=shutil.disk_usage(FILES).free;t.rec('freeDiskGiB',round(free/1073741824,1))
        if free<120_000_000_000:raise RuntimeError('free disk below required floor')
        proc=psutil.Process(__import__('review_live').e.APP_PID['pid'])
        def mem():return {'mainRssMiB':round(proc.memory_info().rss/1048576,1),'treeRssMiB':round(sum(p.memory_info().rss for p in [proc]+proc.children(recursive=True) if p.is_running())/1048576,1)}
        t.rec('memoryStart',mem());t.rec('texturePreferences',await c('prefs.get',{'keys':['display.bitmapPreviewMaxSize','display.smoothBitmaps']}));await layout(t)
        from image_observer import Images
        observer=Images(t.page)
        image_ids=[]
        for k in range(40):
            im=Image.new('RGBA',(2048,2048));cols=[((k*31)%256,30,200,255),(20,(k*37)%256,60,255),(200,140,(k*43)%256,255),(50,210,120,255)]
            for q,col in enumerate(cols):im.paste(col,((q%2)*1024,(q//2)*1024,(q%2+1)*1024,(q//2+1)*1024))
            path=FILES/f'large{k:02}.png';im.save(path)
            sw=await c('colour.swatch.create',{'paletteId':i['pal'],'name':f'Large {k:02}','kind':'texture','value':{'image':str(path),'tile':False}})
            image_ids.append((await c('colour.swatch.get',{'colourId':sw['colourId']}))['resolved']['image'])
            x=-350+(k%10)*70;y=50+(k//10)*70;rr=await c('draw.rectangle.add',{'from':{'x':x,'y':y},'to':{'x':x+60,'y':y+60},'layer':'new'});await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':sw['colourId']})
        await asyncio.sleep(3);t.rec('memoryLoaded',mem())
        pts={f'Large{k:02}-{q}':[-350+(k%10)*70+15+(q%2)*30,50+(k//10)*70+15+(q//2)*30] for k in range(40) for q in range(4)}
        for view in ('drawingView','cameraView'):
            await c('view.zoom.set',{'viewId':view,'zoom':.5});await c('view.pan.set',{'viewId':view,'centre':{'x':0,'y':180 if view=='drawingView' else 1.8}});ss,_=await pixels(t,'forty',view,pts);checks=[]
            requests=observer.result();t.rec('imageLoads',requests)
            for k in range(40):
                cols=[((k*31)%256,30,200),(20,(k*37)%256,60),(200,140,(k*43)%256),(50,210,120)]
                loads=[r for r in requests if r.get('image')==image_ids[k]];side=min([r['maxSide'] for r in loads],default=0)
                for q in range(4):
                    actual=ss[f'Large{k:02}-{q}']['rgb'];want=cols[[2,3,0,1][q]]
                    # The stated pixel tolerance applies only to full-size images. A one-pixel image is its mean.
                    if side==1:want=tuple(round(sum(col[a] for col in cols)/4) for a in range(3))
                    good=actual is not None and bool(loads) and all(r.get('ok') for r in loads) and (side not in (1,2048) or max(abs(a-b) for a,b in zip(actual,want))<=6)
                    checks.append({'shape':k,'quarter':q,'requestedSide':side,'actual':actual,'expectedFullOrMean':want,'pass':good})
            t.check(view+' every image loaded and sampled at its available detail',all(r['pass'] for r in checks),checks)
            await c('view.active.set',{'viewId':view});await c('tool.active.set',{'toolId':'select'});m=(await c('draw.viewMapping.get',{'view':view}))['drawingToView'];pt=D.c42.apply(m,310,290);rect=t.rect(view+'.canvas');drag(t,[rect['x']+pt[0],rect['y']+pt[1]],[rect['x']+pt[0],rect['y']+pt[1]]);t.rec(view+'Usability',summary(t,view))
        await c('project.saveAs',{'path':str(FILES/'stress.animpkg'),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'fail'});await asyncio.sleep(4);t.rec('memoryClosed4s',mem());await asyncio.sleep(16);t.rec('memoryClosed20s',mem());t.rec('responsive',await c('app.state.get',{}));return
    elif n==20:
        import random
        await batch(t,'two moves',[{'id':'colour.swatch.move','params':{'colourId':i['Red'],'index':2}},{'id':'colour.swatch.move','params':{'colourId':i['Green'],'index':2}}]);await order(t,'two moves')
        rng=random.Random(7126);names=['Red','Green','Glass','Fade','Glow','Tex'];k=0
        while k<20:
            count=2 if k%3==0 and k<19 else 1;steps=[{'id':'colour.swatch.move','params':{'colourId':i[rng.choice(names)],'index':rng.randrange(6)}} for _ in range(count)]
            if count==2:await batch(t,'moves'+str(k),steps)
            else:await c(steps[0]['id'],steps[0]['params'])
            k+=count;await order(t,'random '+str(k))
    elif n==21:
        a=t.centre(t.sw('Fade'));dest=t.centre(t.sw('Tex'));drag(t,a,dest,True);await c('colour.swatch.delete',{'colourId':i['Green']});await asyncio.sleep(.6);rows=t.tree('colour.swatch.');t.rec('duringDrag',rows);r=t.rect(t.sw('Glow'));end=[r['x']+r['width']/2,r['y']+r['height']];t.move(*end);await asyncio.sleep(.4);mark=t.rec('dropMark',t.js('(()=>{let e=document.querySelector(".swatch.drop-target");return e?{id:e.dataset.ttId,rect:e.getBoundingClientRect().toJSON(),shadow:getComputedStyle(e).boxShadow}:null})()'));marked_index=[row['id'] for row in rows].index(mark['id']) if mark else None;button(False,h=t.handle);await order(t,'deleted above');aftermove=[sw['colourId'] for sw in (await c('colour.swatch.list',{'paletteId':i['pal']}))['swatches']];t.check('pressed Fade occupies marked slot',marked_index is None or aftermove.index(i['Fade'])==marked_index,{'markedIndex':marked_index,'after':aftermove});await hist(t,'moved')
        before=await c('colour.swatch.list',{'paletteId':i['pal']});r=t.rect('colour.swatches');drag(t,t.centre(t.sw('Fade')),[r['x']-50,r['y']+r['height']/2]);after=await c('colour.swatch.list',{'paletteId':i['pal']});t.check('outside no move',before==after)
        await c('draw.selection.set',{'by':'ids','ids':[i['RedZone']],'mode':'replace'});t.click(t.sw('Glass'));key(0x2e,h=t.handle);await asyncio.sleep(.7);t.rec('deleteList',await c('colour.swatch.list',{'paletteId':i['pal']}));t.rec('drawingObjects',await c('draw.hitTest.get',{'point':{'x':-250,'y':0},'space':'drawing'}));await hist(t,'deleteHistory')
    elif n==22:
        for k in range(2):
            t.menu('newPalette');await asyncio.sleep(.3);t.rec('new'+str(k),t.tree(''));t.click('colour.newPalette.submit');await asyncio.sleep(.4)
        await c('colour.palette.select',{'paletteId':i['pal']})
        for item in ('renamePalette','renameStyle'):
            t.menu(item);await asyncio.sleep(.4);t.rec(item+'selection',t.js('({id:document.activeElement.dataset.ttId,text:document.activeElement.value,start:document.activeElement.selectionStart,end:document.activeElement.selectionEnd})'));text('X',h=t.handle);t.rec(item+'typed',t.js('document.activeElement.value'));key(0x1b,h=t.handle)
        await c('element.select',{'elementIds':[i['el']]});native_menu(t,['Element','Rename']);await asyncio.sleep(.4);t.rec('renameElementSelection',t.js('({id:document.activeElement.dataset.ttId,text:document.activeElement.value,start:document.activeElement.selectionStart,end:document.activeElement.selectionEnd})'));text('X',h=t.handle);t.rec('renameElementTyped',t.js('document.activeElement.value'));key(0x1b,h=t.handle)
        await opened(t,'Glass');r=t.rect('colourEditor.alphaSlider');drag(t,[r['x']+r['width']*.8,r['y']+r['height']/2],[r['x']+r['width']*.3,r['y']+r['height']/2]);t.rec('editorAlpha',fields(t));await close(t)
        await c('ui.preferences.open',{'category':'drawingAids'});await asyncio.sleep(.5);t.click('pref.drawing.onionSkin.previousColour.chooser');r=t.rect('colourChooser.alphaSlider');drag(t,[r['x']+r['width']*.8,r['y']+r['height']/2],[r['x']+r['width']*.3,r['y']+r['height']/2]);t.rec('chooserAlpha',t.tree('colourChooser'));t.click('colourChooser.cancel');t.click('preferences.cancel')
        t.menu('tintBlend');await asyncio.sleep(.4);r=t.rect('colour.tintBlend.colour.alphaSlider');drag(t,[r['x']+r['width']*.8,r['y']+r['height']/2],[r['x']+r['width']*.3,r['y']+r['height']/2]);t.rec('tintAlpha',t.tree('colour.tintBlend'));t.click('colour.tintBlend.cancel')
    elif n==23:
        from native_frames import Frames
        await opened(t);colourdrag(t);want=tuple(round(value(t,a)) for a in 'rgb');main(t);await t.shot('pending-panel','colour');t.rec('pendingPanel',t.tree('colour'));t.click('colour.showNames');await t.shot('pending-grid','colour');t.rec('pendingGrid',t.tree('colour'));t.click('colour.showNames')
        r=t.rect('colour');chip=t.js(t.q(t.sw('Red'))+'.querySelector(".chip").getBoundingClientRect().toJSON()');origin=D.wintypes.POINT();D.u32.ClientToScreen(t.mainhandle,ctypes.byref(origin));ratio=t.js('devicePixelRatio');rect=[round(origin.x+r['x']*ratio),round(origin.y+r['y']*ratio),round(r['width']*ratio),round(r['height']*ratio)];point=(round((chip['x']+chip['width']/2-r['x'])*ratio),round((chip['y']+chip['height']/2-r['y'])*ratio))
        wanted_css=t.js(t.q(t.sw('Red'))+'.querySelector(".chip").style.background');t.js('(()=>{window.__r2ChipFrames=[];const tick=()=>{let e='+t.q(t.sw('Red'))+';window.__r2ChipFrames.push({time:Date.now(),background:e?.querySelector(".chip")?.style.background});if(window.__r2ChipFrames.length<120)requestAnimationFrame(tick)};requestAnimationFrame(tick);return true})()')
        frames=Frames(rect);frames.start();editor(t);t.move(*t.centre('colourEditor.ok'));button(True,h=t.handle);released=time.perf_counter();epoch=time.time()*1000;button(False,h=t.handle);await asyncio.sleep(.5);result=frames.finish(released,OUT,'step23',point);t.rec('tenFrames',result);t.check('ten compositor frames retain pending chip',all(max(abs(a-b) for a,b in zip(row['sample'],want))<=2 for row in result),{'expected':want,'frames':result});main(t);css=t.rec('animationFrames',t.js('window.__r2ChipFrames.filter(r=>r.time>='+str(epoch)+').map(r=>({...r,millisecondsAfterRelease:r.time-'+str(epoch)+'}))'));t.check('every sampled animation frame keeps pending chip',bool(css) and all(r['background']==wanted_css for r in css),{'expected':wanted_css,'count':len(css)});t.rec('committed',await get(t))
    elif n==24:
        from review_live import move_screen
        for k,action in enumerate(('Close Project','New Project','Open')):
            await opened(t);typed(t,'colourEditor.field.g',40+k*30);main(t)
            if action=='Close Project':
                h=t.handle;rr=D.wintypes.RECT();D.u32.GetWindowRect(h,ctypes.byref(rr));move_screen(rr.right-22,rr.top+16,h);button(True,h=h);button(False,h=h)
            else:native_menu(t,['File',action])
            await asyncio.sleep(.8);t.rec(action+'Question',t.tree('message'));await t.shot(action.replace(' ','-'),None);t.rec(action+'Red',await get(t));t.click('message.cancel');t.rec(action+'Open',await c('app.state.get',{}))
        await c('project.saveAs',{'path':str(FILES/'geometry.animpkg'),'onExists':'overwrite'});await opened(t)
        h=t.handle;rr=D.wintypes.RECT();D.u32.GetWindowRect(h,ctypes.byref(rr));a=[rr.left+100,rr.top+15];b=[a[0]-70,a[1]+35];move_screen(*a,h);button(True,h=h)
        for k in range(1,13):move_screen(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h)
        button(False,h=h);D.u32.GetWindowRect(h,ctypes.byref(rr));a=[rr.right-3,rr.bottom-3];b=[a[0]+40,a[1]-30];move_screen(*a,h);button(True,h=h)
        for k in range(1,13):move_screen(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h)
        button(False,h=h);D.u32.GetWindowRect(h,ctypes.byref(rr));t.rec('rememberBounds',[rr.left,rr.top,rr.right,rr.bottom]);await close(t,True);await c('project.save',{});native_menu(t,['File','Quit']);t.rec('quitRequested',True);return
    elif n==324:
        await c('project.open',{'path':str(FILES/'geometry.animpkg'),'onUnsaved':'discard'});t.ids.update(json.loads((OUT/'step24.json').read_text())['ids']);await asyncio.sleep(.8);await opened(t);rr=D.wintypes.RECT();D.u32.GetWindowRect(t.handle,ctypes.byref(rr));old=json.loads((OUT/'step24.json').read_text())['rememberBounds'];bounds=[rr.left,rr.top,rr.right,rr.bottom];t.rec('reopenedBounds',bounds);t.check('geometry persists',bounds[:3]==old[:3] and abs(bounds[3]-old[3])<=1,{'before':old,'after':bounds,'outerFrameRoundingTolerancePx':1});await capture(t,'remembered');await close(t)
    elif n==25:
        await c('project.saveAs',{'path':str(FILES/'disabled.animpkg'),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'fail'});await asyncio.sleep(.6)
        if t.js('!!'+t.q('startScreen')):t.click('start.name');key(0x1b,h=t.handle)
        for label in ('no-project','empty-palette'):
            if label=='empty-palette':
                await t.fixture()
                for sw in (await c('colour.swatch.list',{'paletteId':i['pal']}))['swatches']:await c('colour.swatch.delete',{'colourId':sw['colourId']})
                await asyncio.sleep(.6)
                t.rec('emptyState',{'current':await c('colour.current.get',{}),'swatches':await c('colour.swatch.list',{'paletteId':i['pal']}),'controls':t.tree('colour')});await t.shot('empty-palette','colour')
            rows=t.tree('colour');disabled=[r for r in rows if r.get('disabled') or r.get('ariaDisabled')=='true'];t.rec(label+'Disabled',disabled)
            for row in disabled:
                if row['rect']['width'] and row['rect']['height']:
                    t.move(*t.centre(row['id']));await asyncio.sleep(.65);t.out.setdefault('disabledHovers',[]).append({'state':label,'id':row['id'],'title':row.get('title'),'shownText':t.js('document.body.innerText.slice(-600)')})
            t.menu();rows=t.tree('colour.contextMenu');disabled=[r for r in rows if r.get('disabled') or r.get('ariaDisabled')=='true'];t.rec(label+'MenuDisabled',disabled)
            for row in disabled:
                if row['rect']['width'] and row['rect']['height']:
                    for _ in range(80):
                        if t.js('document.activeElement.dataset.ttId')==row['id']:break
                        key(0x28,h=t.handle)
                    t.move(*t.centre(row['id']));await asyncio.sleep(.65);t.out.setdefault('disabledHovers',[]).append({'state':label,'id':row['id'],'title':row.get('title'),'shownText':t.js('document.body.innerText.slice(-600)')})
            await t.shot(label+'-menu',None);key(0x1b,h=t.handle);t.rec(label+'Editor',bool(D.u32.FindWindowW(None,'Colour Editor')))
            if label=='empty-palette':
                t.rec('emptyDeleteBefore',await c('edit.history.get',{}));t.click('colour.deleteColour');await asyncio.sleep(.5);t.rec('emptyDeleteAfter',await c('edit.history.get',{}));t.rec('emptyDeleteMessage',t.js('document.body.innerText.slice(-1200)'));await t.shot('empty-delete-result',None)
                if t.js('!!'+t.q('message.ok')):t.click('message.ok')
    elif n==26:
        await c('tool.active.set',{'toolId':'brush'});await c('colour.current.set',{'colourId':i['Red']})
        for k in range(10):
            m=(await c('draw.viewMapping.get',{'view':'drawingView'}))['drawingToView'];r=t.rect('drawingView.canvas');a=D.c42.apply(m,-250+k*45,140);b=D.c42.apply(m,-225+k*45,160);drag(t,[r['x']+a[0],r['y']+a[1]],[r['x']+b[0],r['y']+b[1]])
        drawn=await hist(t,'tenStrokes');t.check('ten strokes make ten steps',drawn['position']==t.out['before']['position']+10);await pixels(t,'drawn');await c('tool.active.set',{'toolId':'paint'});await c('colour.current.set',{'colourId':i['Green']});await t.canvas_click(-250,0);await pixels(t,'filled');key(0x5a,0x11,h=t.handle)
        await c('tool.active.set',{'toolId':'eraser'});pens=t.rec('eraserPens',await c('tool.pen.list',{'type':'eraser'}));pen=max(pens['pens'],key=lambda p:p['maxSize']);await c('tool.pen.select',{'penId':pen['penId']});await asyncio.sleep(.4);before_erase=await hist(t,'eraseBefore');r=t.rect('drawingView.canvas');m=(await c('draw.viewMapping.get',{'view':'drawingView'}))['drawingToView'];a=D.c42.apply(m,-270,150);b=D.c42.apply(m,230,150);drag(t,[r['x']+a[0],r['y']+a[1]],[r['x']+b[0],r['y']+b[1]]);after_erase=await hist(t,'eraseAfter');t.check('fully covered brush strokes erase in one step',after_erase['position']==before_erase['position']+1);await pixels(t,'erased');key(0x5a,0x11,h=t.handle);await pixels(t,'erase-undone')
        for _ in range(10):key(0x5a,0x11,h=t.handle)
        undone=await hist(t,'strokesUndone');t.check('ten strokes undo to start',undone['position']==t.out['before']['position']);await layout(t,'cameraView');await c('xsheet.exposures.set',{'columns':[{'elementId':i['el'],'from':1,'to':48,'exposures':[{'drawingId':i['drawing'],'from':1,'to':48}]}]});await c('anim.transform.set',{'nodeIds':[i['el']],'target':'key','frame':1,'position':{'x':-1,'y':0,'z':0}});await c('anim.transform.set',{'nodeIds':[i['el']],'target':'key','frame':48,'position':{'x':1,'y':0,'z':0}});await c('playback.range.set',{'start':1,'end':48});await c('playback.loop.set',{'enabled':False});await c('playback.start',{'fromFrame':1});await asyncio.sleep(.6);await pixels(t,'playing','cameraView');await asyncio.sleep(2);t.rec('playbackEnd',await c('playback.state.get',{}));await c('playback.stop',{})
        workspaces=await c('workspace.list',{});t.rec('workspaces',workspaces)
        rows=workspaces if isinstance(workspaces,list) else workspaces.get('workspaces',[])
        if len(rows)<2:await c('workspace.create',{'name':'Rev Alternate'});rows=(await c('workspace.list',{}));rows=rows if isinstance(rows,list) else rows.get('workspaces',[])
        for name in [r['name'] for r in rows[:2]]:await c('workspace.select',{'name':name});await asyncio.sleep(.4)
        await c('element.select',{'elementIds':[i['el']]})
        for path in (['File','Project Properties'],['File','Preferences'],['Element','Rename']):
            native_menu(t,path);await asyncio.sleep(.4);t.rec('dialog-'+path[-1],t.js('document.body.innerText.slice(-1200)'))
            if path[-1]=='Preferences':
                t.click('preferences.category.drawingAids');await asyncio.sleep(.4);ident='pref.drawing.onionSkin.previousColour.chooser';tabto(t,ident);t.click(ident);original=t.js(t.q('colourChooser.field.r')+'.value');typed(t,'colourChooser.field.r',17);tabto(t,'colourChooser.previousChip');t.click('colourChooser.previousChip');t.check('chooser Previous restores field',t.js(t.q('colourChooser.field.r')+'.value')==original);tabto(t,'colourChooser.cancel');t.click('colourChooser.cancel')
            key(0x1b,h=t.handle)
        await c('keymap.export',{'path':str(FILES/'shortcuts.json'),'onExists':'overwrite'});await c('ui.preferences.open',{'category':'keyboard'});await asyncio.sleep(.5)
        for k in range(5):
            t.click('keymap.import');await t.file(FILES/'shortcuts.json');await asyncio.sleep(.5);present=t.js('!!'+t.q('message.keymap.importMode'));t.check('import question '+str(k+1),present);await t.shot('import'+str(k+1),None)
            if not present:raise RuntimeError('Import question absent; state captured before any later input')
            t.click('message.merge');await asyncio.sleep(.4)
        t.click('preferences.cancel');t.rec('endState',await c('app.state.get',{}))
    else:raise RuntimeError('step not yet implemented')
    main(t);await hist(t,'after')
