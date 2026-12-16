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

def inv(m,x,y):
    a,b,c,d,e,f=m;det=a*d-b*c
    return ((d*(x-e)-c*(y-f))/det,(-b*(x-e)+a*(y-f))/det)

async def expected(t,samples,style):
    checks=[]
    for k,s in samples.items():
        name=k.rstrip('0123456789');sw=await get(t,name);v=sw['swatch']['values'][style]
        if 'rgba' in v:rgba=v['rgba'];want=tuple(int(rgba[j:j+2],16) for j in (1,3,5))
        else:
            mp=await mapping(t,name);mat=mp.get('mapping',mp);mat=mat.get('matrix',mat) if isinstance(mat,dict) else mat
            x,y=inv(mat,*s['drawing'])
            if name=='Tex':want=([(255,0,0),(0,255,0),(0,0,255),(255,255,0)] if style==t.ids['day'] else [(128,0,128),(0,128,128),(128,128,0),(200,80,40)])[int(x>=.5)+2*int(y>=.5)]
            else:
                z=min(1,max(0,math.hypot(x-.5,y-.5)*2 if name=='Glow' else x));st=v['stops'];a,b=st[0]['rgba'],st[-1]['rgba'];want=tuple(round(int(a[j:j+2],16)*(1-z)+int(b[j:j+2],16)*z) for j in (1,3,5))
        got=s['rgb'];checks.append({'sample':k,'expected':want,'actual':got,'pass':got is not None and max(abs(a-b) for a,b in zip(got,want))<=6})
    t.check('samples match independently computed style',all(r['pass'] for r in checks),checks)

async def held_case(t,name,handle,label,view='drawingView',cancel=False,external=False):
    import numpy as np
    await t.c('view.active.set',{'viewId':view});await t.c('tool.active.set',{'toolId':'editTexture'});await pick(t,name,view)
    before=await mapping(t,name);history=await t.c('edit.history.get',{})
    _,im0=await pixels(t,label+'-before',view);a=handles(t,view)[handle];b=[a[0]+24,a[1]-17];drag(t,a,b,True)
    _,held=await pixels(t,label+'-held',view);t.rec(label+'HeldMapping',await mapping(t,name));t.check(label+' pending mapping unchanged',(await mapping(t,name))==before)
    if cancel:key(0x1b,h=t.handle)
    if external:
        # A document change while the button is held, using the allowed interleaving path.
        task=asyncio.create_task(t.c('colour.paint.apply',{'objectIds':[t.ids['GreenZone']],'colourId':t.ids['Glass']}));await asyncio.sleep(.3)
    button(False,h=t.handle)
    if external:t.rec(label+'External',await task)
    await asyncio.sleep(.7);after=await mapping(t,name);_,released=await pixels(t,label+'-released',view)
    aa=np.asarray(held,dtype=int);bb=np.asarray(released,dtype=int);delta=np.abs(aa-bb)
    t.rec(label+'Comparison',{'maxChannelDifference':int(delta.max()),'changedPixels':int(np.any(np.asarray(im0)!=np.asarray(held),axis=2).sum()),'beforeMapping':before,'afterMapping':after,'historyBefore':history,'historyAfter':await t.c('edit.history.get',{}),'notice':t.js('document.body.innerText.slice(-1800)')})
    if not cancel and not external:t.check(label+' held equals released',delta.max()<=2)
    if cancel:
        t.check(label+' Escape mapping',before==after);t.check(label+' Escape no step',(await t.c('edit.history.get',{}))['position']==history['position'])

async def run_step(t,n):
    c=t.c;i=t.ids
    await hist(t,'before')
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
        for mode in ('dropper','add','palette','agent','empty'):
            await c('colour.current.set',{'colourId':i['Red']});await opened(t);colourdrag(t);main(t)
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
            if ok:t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5);t.rec('undone',await get(t));t.check('undo restores name flag values',await get(t)==before)
    elif n==8:
        before=await get(t)
        for ok in (True,False):
            await opened(t);t.select('colourEditor.kind','gradient');a=t.centre('colourEditor.stop.0');drag(t,a,[a[0]+45,a[1]]);t.select('colourEditor.kind','solid');t.select('colourEditor.kind','gradient');await close(t,ok);t.rec('after-'+str(ok),await get(t));await hist(t,'history-'+str(ok))
            if ok:t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5);t.rec('undone',await get(t));t.check('undo both styles',await get(t)==before)
            else:t.check('cancel both styles',await get(t)==before)
        await opened(t);t.select('colourEditor.kind','gradient');await c('colour.swatch.set',{'colourId':i['Green'],'rgba':'#112233FF'});t.select('colourEditor.shape','radial');await close(t,True);await hist(t,'interleaved')
        for k in range(3):t.click(t.sw('Red'));key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4);t.rec('undo'+str(k),{'red':await get(t),'green':await get(t,'Green')});await hist(t,'undoHistory'+str(k))
    elif n==9:
        await opened(t);t.typefield('colourEditor.name','');key(9,h=t.handle);await asyncio.sleep(.5);await capture(t,'empty-blur');t.click('colourEditor.ok');t.rec('emptyFocus',t.js('document.activeElement.dataset.ttId'));t.rec('emptySwatch',await get(t));t.check('empty stays open',bool(D.u32.FindWindowW(None,'Colour Editor')))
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
            await opened(t,name);prefix='textureProperties' if name=='Tex' else 'colourEditor';t.rec(name+'Controls',t.tree(prefix));await t.shot(name,prefix)
            h=t.handle;r=D.wintypes.RECT();D.u32.GetWindowRect(h,ctypes.byref(r));a=[r.right-3,r.bottom-3];b=[r.left+260,r.top+260]
            move_screen(*a,h);button(True,h=h)
            for k in range(1,13):move_screen(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h)
            button(False,h=h);await asyncio.sleep(.6);t.rec(name+'MinViewport',t.js('({w:innerWidth,h:innerHeight})'));await t.shot(name+'-minimum',None)
            # Read all field positions after real Tabs scroll each control into sight.
            ids=[x['id'] for x in t.tree(prefix) if x['rect']['width'] and x['id'].endswith(('.ok','.cancel','.name','.deformable','.tile','.replace'))]
            reached=[]
            for ident in ids:tabto(t,ident);reached.append({'id':ident,'rect':t.rect(ident)})
            t.rec(name+'Reachable',reached)
            t.click(prefix+'.cancel');await asyncio.sleep(.6);main(t)
    elif n==12:
        await opened(t);initial=fields(t);t.click('colourEditor.axis.h')
        for k,(fx,fy) in enumerate(((.06,.06),(.94,.06),(.06,.94),(.94,.94))):
            r=t.rect('colourEditor.area');a=[r['x']+r['width']*fx,r['y']+r['height']*fy]
            raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png'})['result']['data']);im=Image.open(io.BytesIO(raw)).convert('RGB');want=im.getpixel((round(a[0]),round(a[1])))
            t.move(*a);button(True,h=t.handle);button(False,h=t.handle);await asyncio.sleep(.3);got=[value(t,x) for x in 'rgb'];t.check('corner '+str(k)+' matches picture',max(abs(x-y) for x,y in zip(want,got))<=4,{'beforePixel':want,'chosen':got,'point':a});await capture(t,'corner'+str(k))
        t.click('colourEditor.previous');t.rec('restored',fields(t));t.check('previous restores',fields(t)==initial);await close(t,True);await hist(t,'previousHistory')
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
        await pixels(t,'original')
        for mode in ('tintOffset','tintBlend'):
            t.menu(mode);await asyncio.sleep(.5);prefix='colour.'+mode;t.rec(mode+'Controls',t.tree(prefix));await t.shot(mode,None)
            typed(t,prefix+('.red' if mode=='tintOffset' else '.colour.field.b'),-100 if mode=='tintOffset' else 255);await asyncio.sleep(.5);await t.shot(mode+'-preview',None);t.click(prefix+'.cancel');await pixels(t,mode+'-cancel')
        t.rec('scaling','Display settings unchanged; diagnostic 150 percent method will be inspected before claiming coverage.')
    elif n==15:
        await layout(t)
        pts={'Tex0':[205,-20],'Tex1':[255,-20],'Tex2':[205,20],'Tex3':[255,20]}
        for view in ('drawingView','cameraView'):
            for label,zoom in [('fit',.7),('400',4),('25',.25)]:
                await c('view.zoom.set',{'viewId':view,'zoom':zoom});await c('view.pan.set',{'viewId':view,'centre':{'x':230 if view=='drawingView' else 2.3,'y':0}})
                ss,_=await pixels(t,label,view,pts);await expected(t,ss,i['day'])
        await c('colour.swatch.set',{'colourId':i['Tex'],'tile':True});await c('colour.paint.apply',{'objectIds':[i['TexZone']],'colourId':i['Tex']});mp=await mapping(t,'Tex');t.rec('tileMapping',mp)
        mat=list(mp['matrix']);mat[0]=50;mat[3]=-40;await c('colour.fillMapping.set',{'objectIds':[i['TexZone']],'mapping':{'matrix':mat,'tile':True}})
        for tile in (True,False):
            await c('colour.fillMapping.set',{'objectIds':[i['TexZone']],'mapping':{'matrix':mat,'tile':tile}})
            for view in ('drawingView','cameraView'):await c('view.zoom.set',{'viewId':view,'zoom':1});await pixels(t,'tile'+str(tile),view,pts)
        t.rec('render',await c('render.frame.run',{'frame':1,'width':960,'height':540,'output':'file','path':str(OUT/'step15-render.png'),'onConflict':'overwrite'}))
    elif n==16:
        for name,index,label in [('Fade',1,'linear'),('Glow',1,'radial'),('Tex',2,'corner'),('Tex',5,'side'),('Tex',8,'rotation')]:await held_case(t,name,index,label)
    elif n==17:
        await held_case(t,'Fade',1,'escape',cancel=True);await held_case(t,'Fade',1,'external',external=True)
    elif n==18:
        await layout(t,'cameraView');peg=(await c('element.create',{'type':'peg','name':'Rotating peg'}))['elementIds'][0]
        await c('element.reparent',{'elementIds':[i['el']],'parentId':peg});await c('anim.transform.set',{'nodeIds':[peg],'target':'static','rotation':23});await c('app.context.set',{'elementId':i['el'],'frame':1});await held_case(t,'Fade',1,'peg','cameraView')
        t.rec('skeletonCause','Skeleton fixture will be built using the documented binding path before this step is assessed.')
    elif n==19:
        import psutil
        proc=psutil.Process(__import__('review_live').e.APP_PID['pid'])
        def mem():return {'mainRssMiB':round(proc.memory_info().rss/1048576,1),'treeRssMiB':round(sum(p.memory_info().rss for p in [proc]+proc.children(recursive=True) if p.is_running())/1048576,1)}
        t.rec('memoryStart',mem());await layout(t)
        for k in range(40):
            im=Image.new('RGBA',(2048,2048));cols=[((k*31)%256,30,200,255),(20,(k*37)%256,60,255),(200,140,(k*43)%256,255),(50,210,120,255)]
            for q,col in enumerate(cols):im.paste(col,((q%2)*1024,(q//2)*1024,(q%2+1)*1024,(q//2+1)*1024))
            path=FILES/f'large{k:02}.png';im.save(path)
            sw=await c('colour.swatch.create',{'paletteId':i['pal'],'name':f'Large {k:02}','kind':'texture','image':str(path),'tile':False})
            x=-350+(k%10)*70;y=100+(k//10)*70;rr=await c('draw.rectangle.add',{'from':{'x':x,'y':y},'to':{'x':x+60,'y':y+60},'layer':'new'});await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':sw['colourId']})
        await asyncio.sleep(3);t.rec('memoryLoaded',mem())
        pts={f'Large{k:02}-{q}':[-350+(k%10)*70+15+(q%2)*30,100+(k//10)*70+15+(q//2)*30] for k in range(40) for q in range(4)}
        for view in ('drawingView','cameraView'):
            await c('view.zoom.set',{'viewId':view,'zoom':.6});await c('view.pan.set',{'viewId':view,'centre':{'x':0,'y':220 if view=='drawingView' else 2.2}});await pixels(t,'forty',view,pts)
        await c('project.close',{'onUnsaved':'discard'});await asyncio.sleep(4);t.rec('memoryClosed',mem());t.rec('responsive',await c('app.state.get',{}))
    else:raise RuntimeError('step not yet implemented')
    main(t);await hist(t,'after')
