import asyncio, base64, io, json, time
from pathlib import Path
from PIL import Image
import numpy as np
from run import L,D,OUT,RUNTIME,effect,position,held,pic,reach

TYPES=['colourTransform','clipping','dropShadow','blur','shake']
SLIDERS={'colourTransform':'multRed','dropShadow':'opacity','blur':'radius','shake':'amplitude'}

def writes(t):return [x for x in t.page.calls if x.get('command') in ['fx.params.set','fx.dropShadow.transform.set'] and not x.get('dryRun')]

async def remount_view(t):
    layout={'centralPanel':'drawingView','corners':'sides','docks':{'right':[{'tabs':['properties'],'current':'properties','size':340}]},'floating':[],'toolPalettes':[{'id':'effectTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
    await t.c('workspace.layout.set',{'layout':layout});await asyncio.sleep(.4)
    layout['centralPanel']='cameraView';await t.c('workspace.layout.set',{'layout':layout});await asyncio.sleep(.7)
    await t.c('view.active.set',{'viewId':'cameraView'})

async def reopened(t,remount=True):
    await t.c('project.saveAs',{'path':str(RUNTIME/'scratch.animpkg'),'onExists':'overwrite'})
    await t.c('project.open',{'path':str(RUNTIME/'baseline.animpkg'),'onUnsaved':'fail'});await asyncio.sleep(.6)
    if remount:
        await remount_view(t)

def field(t,ident,value):
    reach(t,ident);t.typefield(ident,str(value));L.key(0x0d,h=t.handle);time.sleep(.3)

async def image_check(t,ty,a,b):
    aa=np.asarray(Image.open(io.BytesIO(a)).convert('RGB'),dtype=np.int16);bb=np.asarray(Image.open(io.BytesIO(b)).convert('RGB'),dtype=np.int16)
    diff=np.abs(aa-bb).max(axis=2)
    result={'worst':int(diff.max()),'over2':int((diff>2).sum()),'pixels':int(diff.size)}
    t.check(ty+' held equals released',result['worst']<=2,result)
    # One compact paired artifact, both are actual window captures.
    im=Image.new('RGB',(aa.shape[1]*2,aa.shape[0]));im.paste(Image.fromarray(aa.astype('uint8')),(0,0));im.paste(Image.fromarray(bb.astype('uint8')),(aa.shape[1],0))
    path=OUT/f'step{t.n:02}-{ty}.png';im.save(path,optimize=True)
    if path.stat().st_size>=300000:raise RuntimeError('capture exceeds 300 kB')
    t.out.setdefault('captures',[]).append(path.name)

def summary(t):return t.js('JSON.parse('+t.q('cameraView.canvas')+'.getAttribute("data-tt-value"))')

async def shadow_drag(t,part,click=None):
    await t.c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.5)
    seen=summary(t);t.rec('shadow'+part,seen.get('shadow'))
    handles=seen['shadow']['handles']
    if part=='inside':
        cs=[h['at'] for h in handles if h['kind']=='corner'];at=[sum(p[k] for p in cs)/len(cs) for k in (0,1)]
    else:at=next(h['at'] for h in handles if h['kind']==part and h['index']==1)
    canvas=t.rect('cameraView.canvas');a=[canvas['x']+at[0],canvas['y']+at[1]];b=[a[0]+36,a[1]+20]
    before=await pic(t);t.move(*a);L.button(True,h=t.handle)
    for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h=t.handle)
    await asyncio.sleep(.7);aa=await pic(t);L.button(False,h=t.handle);await asyncio.sleep(.7);bb=await pic(t)
    await image_check(t,'shadow-'+part,aa,bb)
    t.check('shadow '+part+' picture actually moved',before!=aa)

async def place(t,width):
    await t.c('view.transform.reset',{'viewId':'cameraView'});await asyncio.sleep(.5)
    await t.c('view.zoom.set',{'viewId':'cameraView','zoom':width/1920})
    for _ in range(30):
        await asyncio.sleep(.2);(x0,y0),(x1,y1)=summary(t)['cameraFrame']
        if abs(x1-x0-width)<.02:break
    else:raise RuntimeError('Camera frame did not reach requested width '+str(width)+'; actual '+str(x1-x0))
    for _ in range(3):
        await asyncio.sleep(.3);(x0,y0),_=summary(t)['cameraFrame']
        await t.c('view.pan.set',{'viewId':'cameraView','by':{'x':round(x0)-x0,'y':round(y0)-y0}})
    await asyncio.sleep(.5);(x0,y0),(x1,y1)=summary(t)['cameraFrame']
    t.check('camera width '+str(width)+' aligned',abs(x1-x0-width)<.02 and max(abs(v-round(v)) for v in (x0,y0))<.02)
    return [x0,y0]

def inner_mask(a):
    edge=np.zeros(a.shape[:2],dtype=bool)
    edge[:-1,:]|=np.abs(a[:-1,:]-a[1:,:]).max(axis=2)>3
    edge[:,:-1]|=np.abs(a[:,:-1]-a[:,1:]).max(axis=2)>3
    pad=np.pad(edge,3,mode='constant',constant_values=True)
    wide=np.zeros_like(edge)
    for y in range(7):
        for x in range(7):wide|=pad[y:y+edge.shape[0],x:x+edge.shape[1]]
    return ~wide

def rowpoint(t,element):
    ident='timeline.row.'+element
    for _ in range(50):
        area=t.rect('timeline.layers');exists=t.js('!!'+t.q(ident))
        if exists:
            r=t.rect(ident)
            if r['y']>=area['y'] and r['bottom']<=area['bottom']:return [r['right']-24,r['y']+r['height']/2]
        t.move(area['x']+area['width']/2,area['y']+area['height']/2);L.front(t.handle);D.u32.mouse_event(0x0800,0,0,L.ctypes.c_ulong(120 if exists and r['y']<area['y'] else -120),0);time.sleep(.08)
    raise RuntimeError('cannot physically reveal Timeline row '+element)

async def timeline(t):
    c=t.c
    for ty in TYPES:
        await reopened(t);fx=(await c('fx.create',{'type':ty,'duration':24}))['effectIds'][0];await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.5)
        a=rowpoint(t,t.ids['Bob']);b=rowpoint(t,fx);t.drag(a,b);await asyncio.sleep(.6)
        els=(await c('element.list',{}))['elements'];t.check(ty+' row parents Bob',next(x for x in els if x['id']==t.ids['Bob'])['parentId']==fx)
        ident='timeline.row.'+fx+'.effect';t.rec(ty+'icon',t.tree(ident));t.check(ty+' icon active',t.js(t.q(ident)+'.getAttribute("data-tt-label")')=='active')
        for reason,change,restore in [('hidden',('element.visibility.set',{'elementIds':[fx],'scope':'scene','visible':False}),('element.visibility.set',{'elementIds':[fx],'scope':'scene','visible':True})),('outside',('element.timing.set',{'elementIds':[fx],'start':12,'duration':12}),('element.timing.set',{'elementIds':[fx],'start':1,'duration':24})),('switch',('fx.allEffects.set',{'enabled':False}),('fx.allEffects.set',{'enabled':True}))]:
            await c(*change);await asyncio.sleep(.3);t.rec(ty+reason,t.js(t.q(ident)+'.getAttribute("data-tt-label")'));t.check(ty+' inactive '+reason,t.js(t.q(ident)+'.getAttribute("data-tt-label")').startswith('inactive:'));await c(*restore);await asyncio.sleep(.3)
            t.check(ty+' active after '+reason,t.js(t.q(ident)+'.getAttribute("data-tt-label")')=='active')
    # Mask attachment, removal, rejected sound and saved parameter-row display.
    await reopened(t);fx=(await c('fx.create',{'type':'clipping','duration':24}))['effectIds'][0];slot=(await c('fx.get',{'effectId':fx}))['slots'][0]['elementId']
    await c('timeline.effectParameterRows.set',{'elementId':fx,'visible':True});await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.5)
    t.drag(rowpoint(t,t.ids['Ann']),rowpoint(t,slot));await asyncio.sleep(.5);t.check('drawing enters mask',t.ids['Ann'] in (await c('fx.get',{'effectId':fx}))['slots'][0]['attachedIds'])
    t.drag(rowpoint(t,t.ids['Ann']),rowpoint(t,t.ids['Peg']));await asyncio.sleep(.5);t.check('drawing leaves mask',t.ids['Ann'] not in (await c('fx.get',{'effectId':fx}))['slots'][0]['attachedIds'])
    await c('element.visibility.set',{'elementIds':[slot],'scope':'scene','visible':False});await asyncio.sleep(.3);t.rec('maskHiddenIcon',t.js(t.q('timeline.row.'+fx+'.effect')+'.getAttribute("data-tt-label")'));await c('element.visibility.set',{'elementIds':[slot],'scope':'scene','visible':True})
    sound=(await c('element.create',{'type':'sound','name':'Empty Sound'}))['elementIds'][0];await asyncio.sleep(.4);a=rowpoint(t,sound);b=rowpoint(t,slot);t.move(*a);L.button(True,h=t.handle)
    for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h=t.handle)
    await asyncio.sleep(.5);t.rec('soundBeforeDrop',{'drop':t.js(t.q('timeline.layers')+'.getAttribute("data-tt-drop")'),'cursor':t.js('getComputedStyle('+t.q('timeline.layers')+').cursor'),'body':t.js('document.body.innerText.slice(-800)')});L.button(False,h=t.handle);await asyncio.sleep(.5);t.rec('soundAfterDrop',t.js('document.body.innerText.slice(-800)'));t.check('sound not attached',sound not in (await c('fx.get',{'effectId':fx}))['slots'][0]['attachedIds'])
    await c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.7);t.click('effectTools.parameterRows');await asyncio.sleep(.3);t.rec('rowsHidden',await c('timeline.rows.list',{}));await c('project.saveAs',{'path':str(RUNTIME/'rows.animpkg'),'onExists':'overwrite'});await c('project.open',{'path':str(RUNTIME/'rows.animpkg'),'onUnsaved':'fail'});await asyncio.sleep(1);t.rec('rowsReopened',await c('timeline.rows.list',{}));await c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.5);t.click('effectTools.parameterRows');await asyncio.sleep(.3);t.rec('rowsShown',await c('timeline.rows.list',{}));await t.shot('timeline',None)

def click_text(t,label):
    ids=t.js('[...document.querySelectorAll("button[data-tt-id]")].filter(e=>e.textContent.trim()==='+json.dumps(label)+'&&!e.disabled).map(e=>e.dataset.ttId)')
    if len(ids)!=1:raise RuntimeError('button text not unique '+label+': '+str(ids))
    t.click(ids[0])

async def presets(t):
    c=t.c;prefix='properties.effect.presets';built=[]
    for ty in TYPES:
        await reopened(t);fx=await effect(t,ty);items=(await c('fx.preset.list',{}))['presets'];items=[p for p in items if p['effectType']==ty and p['source']=='builtin'];t.rec(ty+'builtin',items)
        for p in items:
            ident=prefix+'.'+p['id'];reach(t,ident);await asyncio.sleep(.3)
            thumb=t.js('(()=>{let e='+t.q(ident)+',im=e.querySelector("img");return {label:e.textContent,img:!!im,complete:im?.complete,width:im?.naturalWidth}})()');built.append({'id':p['id'],**thumb});t.check(p['name']+' thumbnail',thumb['img'] and thumb['complete'] and thumb['width']>0)
            before=await c('fx.get',{'effectId':fx});pos=await position(t);t.click(ident);await asyncio.sleep(.4);after=await c('fx.get',{'effectId':fx});t.check(p['name']+' apply one step or no-op',await position(t)==pos+(before!=after))
            frames=set(k['frame'] for d in after['dynamic'].values() for k in d.get('keyframes',[]))
            if frames:t.check(p['name']+' all parameters keyed',all(set(k['frame'] for k in d.get('keyframes',[]))==frames for d in after['dynamic'].values()))
        if items:
            ident=prefix+'.'+items[-1]['id'];reach(t,ident);t.click(ident,right=True);await asyncio.sleep(.3);t.rec(ty+'builtinMenu',t.tree(prefix+'.contextMenu'));L.key(0x1b,h=t.handle)
        await t.shot('presets-'+ty,'properties')
    t.rec('builtinThumbnails',built)
    await reopened(t);fx=await effect(t,'blur',{'radius':20})
    async def save(name,answer=None):
        reach(t,prefix+'.save');t.click(prefix+'.save');await asyncio.sleep(.25);t.typefield('fx.savePreset.value',name);t.click('fx.savePreset.submit');await asyncio.sleep(.4)
        if answer:
            t.rec('conflict'+answer,t.js('document.body.innerText.slice(-1200)'));click_text(t,answer);await asyncio.sleep(.4)
            if answer=='Cancel':t.click('fx.savePreset.cancel')
    await save('Live Preset');t.rec('savedNew',await c('fx.preset.list',{}))
    await c('fx.params.set',{'effectId':fx,'frame':4,'values':{'radius':30}});await save('Live Preset','Replace');t.rec('replaced',await c('fx.preset.list',{}));await save('Live Preset','Keep Both');t.rec('keptBoth',await c('fx.preset.list',{}));await save('Live Preset','Cancel');t.rec('cancelled',await c('fx.preset.list',{}))
    item=next(p for p in (await c('fx.preset.list',{}))['presets'] if p['source']=='user' and p['name']=='Live Preset');ident=prefix+'.'+item['id']
    async def context(action):
        reach(t,ident);t.click(ident,right=True);await asyncio.sleep(.3);t.click(prefix+'.contextMenu.'+action);await asyncio.sleep(.3)
    await context('rename');t.rec('renamePrefill',t.js(t.q('fx.renamePreset.value')+'.value'));t.typefield('fx.renamePreset.value','Live Renamed');t.click('fx.renamePreset.submit');await asyncio.sleep(.4)
    export=RUNTIME/'preset-export.json';export.unlink(missing_ok=True);await context('export');await t.file(export);t.check('single export exists',export.exists());t.rec('exported',json.loads(export.read_text()))
    allfile=RUNTIME/'presets-all.json';allfile.unlink(missing_ok=True);reach(t,prefix+'.menu');t.click(prefix+'.menu');await asyncio.sleep(.3);t.click(prefix+'.contextMenu.exportAll');await t.file(allfile);t.check('export all exists',allfile.exists());t.rec('exportAll',json.loads(allfile.read_text()))
    await context('delete');click_text(t,'Delete');await asyncio.sleep(.4);t.check('user preset deleted',not any(p['id']==item['id'] for p in (await c('fx.preset.list',{}))['presets']))
    reach(t,prefix+'.menu');t.click(prefix+'.menu');await asyncio.sleep(.3);t.click(prefix+'.contextMenu.import');await t.file(export);t.rec('imported',await c('fx.preset.list',{}));t.check('exported preset imported',any(p['source']=='user' and p['name']=='Live Renamed' for p in (await c('fx.preset.list',{}))['presets']))

async def options(t):
    c=t.c;await effect(t,'blur',{'radius':30});await c('tool.active.set',{'toolId':'grabber'});await c('edit.selection.set',{'context':'staging','ids':[]})
    for route in ['palette','menu','agent']:
        for enabled in [False,True]:
            if route=='palette':t.click('effectTools.allEffects')
            elif route=='menu':D.choose_menu(['View','Staging Display','Effects in Views'])
            else:await c('fx.allEffects.set',{'enabled':enabled})
            await asyncio.sleep(.4);state=await c('fx.allEffects.get',{});pressed=t.js(t.q('effectTools.allEffects')+'.getAttribute("aria-pressed")');D.choose_menu(['View','Staging Display']);await asyncio.sleep(.2);menu=D.native_item(['View','Staging Display','Effects in Views']);checked=bool(D.u32.GetMenuState(menu[0],menu[1],0x400)&8);L.key(0x1b,h=t.handle);L.key(0x1b,h=t.handle)
            t.rec(route+str(enabled)+'state',{'kernel':state,'palette':pressed,'nativeChecked':checked})
            t.check(route+' '+str(enabled)+' synchronized',state['enabled']==enabled and pressed==str(enabled).lower() and checked==enabled)
            if not enabled:off=await pic(t)
    await c('edit.undo',{});await asyncio.sleep(.7);t.check('effects off equals scene without effects',off==await pic(t))
    D.choose_menu(['File','Preferences']);await asyncio.sleep(.5);t.click('preferences.category.display');await asyncio.sleep(.6)
    controls=t.js('[...document.querySelectorAll("input[data-tt-id],select[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("pref.display.")||e.dataset.ttId.startsWith("preferences.renderer.")).map(e=>({id:e.dataset.ttId,type:e.type,value:e.value,checked:e.checked,disabled:e.disabled,options:e.options?[...e.options].map(o=>({value:o.value,text:o.text})):null}))')
    t.rec('displayControls',controls);t.rec('displayText',t.js('document.body.innerText'));t.rec('capabilities',await c('fx.renderer.capabilities.get',{}));changes=[]
    import re
    for row in controls:
        if row['disabled'] or not re.search('antialias|smooth|filterTexture|centreline|fastPencil|cacheMemory|bitmap|renderer',row['id'],re.I):continue
        ident=row['id'];reach(t,ident)
        if row['type']=='checkbox':t.click(ident);wanted=not row['checked']
        elif row['type']=='select-one':
            choices=[o['value'] for o in row['options'] if o['value']!=row['value']];wanted=choices[0];t.select(ident,wanted)
        elif row['type']=='text':wanted=(2048 if float(row['value'])==1024 else 1024) if ident.endswith('bitmapPreviewMaxSize') else float(row['value'])+1;t.typefield(ident,str(wanted));L.key(0x0d,h=t.handle)
        else:continue
        staged=t.js('(()=>{let e='+t.q(ident)+';return e.type==="checkbox"?e.checked:e.value})()');t.rec(ident+'staged',staged)
        if (staged!=wanted if row['type']=='checkbox' else float(staged)!=float(wanted)):
            t.rec(ident+'inputDiagnosis',{'rect':t.rect(ident),'focused':t.js('document.activeElement.dataset.ttId'),'enabled':not t.js(t.q(ident)+'.disabled')})
            raise RuntimeError('real preference input did not stage '+ident+'; expected '+str(wanted)+' actual '+str(staged))
        changes.append({'id':ident,'wanted':wanted})
    t.rec('stagedChanges',changes);await t.shot('displayOptions','preferences');t.click('preferences.submit');await asyncio.sleep(.6)
    if t.js('!!'+t.q('preferences.submit')):
        t.rec('submitRefusal',t.js('document.body.innerText'));raise RuntimeError('Preferences stayed open after OK: '+t.js('document.body.innerText.slice(-700)'))
    t.rec('rendererAfter',await c('fx.renderer.options.get',{}));keys=[r['id'][5:] for r in changes if r['id'].startswith('pref.')];t.rec('preferencesAfter',await c('prefs.get',{'keys':keys}))
    for change in changes:
        ident=change['id'];actual=t.out['preferencesAfter']['values'].get(ident[5:]) if ident.startswith('pref.') else t.out['rendererAfter']['values'].get(ident.split('.')[-1]);t.check(ident+' retained',actual==change['wanted'],{'wanted':change['wanted'],'actual':actual})

def float_page(panel):
    import urllib.request,threading
    at=next(p for p in json.load(urllib.request.urlopen('http://127.0.0.1:9237/json')) if p.get('type')=='page' and 'panel='+panel in p.get('url',''))
    page=D.Cdp.__new__(D.Cdp);page.lock,page.answers,page.waiting,page.n,page.calls,page.bodies=threading.Lock(),{},{},0,[],set();page.ws=D.WebSocket(at['webSocketDebuggerUrl']);page.reader=threading.Thread(target=page._read,daemon=True);page.reader.start();return page

async def layout(t):
    c=t.c;ids={};L.OUT=RUNTIME/'layout-captures';L.OUT.mkdir(exist_ok=True)
    for ty in TYPES:ids[ty]=(await c('fx.create',{'type':ty,'duration':24}))['effectIds'][0]
    t.rec('scale',{'devicePixelRatio':t.js('devicePixelRatio'),'windowDpi':D.u32.GetDpiForWindow(t.handle),'method':'per-process display scale; operating-system preferences unchanged'})
    for width in ['default','least']:
        if width=='least':
            ratio=t.js('devicePixelRatio');await c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':120,'y':110,'width':round(160*ratio),'height':640}});await asyncio.sleep(1);t.page=float_page('properties');t.handle=D.u32.FindWindowW(None,'Properties')
            if not t.handle:raise RuntimeError('floating Properties window not found')
        images=[]
        for ty,fx in ids.items():
            await c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.4);t.click('properties.page.element');await asyncio.sleep(.3)
            box=t.rect('properties');t.move(box['x']+min(60,box['width']/2),min(box['bottom']-20,t.js('innerHeight')-20))
            for _ in range(25):L.front(t.handle);D.u32.mouse_event(0x0800,0,0,120,0);time.sleep(.01)
            fields=t.js('(()=>{let root='+t.q('properties.effect')+';return [...root.querySelectorAll("input,select,button,.effect-label")].map(e=>({id:e.dataset.ttId||e.textContent,label:e.getAttribute("aria-label")||e.textContent,rect:e.getBoundingClientRect().toJSON()}))})()')
            t.rec(width+ty+'bounds',{'viewport':[t.js('innerWidth'),t.js('innerHeight')],'controls':fields})
            bad=[r for r in fields if r['rect']['width']>0 and (r['rect']['x']<0 or r['rect']['right']>t.js('innerWidth')+1)]
            t.check(width+' '+ty+' effect fields fit horizontally',not bad,bad)
            path=await t.shot(width+'-'+ty+'-top','properties');images.append(Image.open(path).convert('RGB'))
            reach(t,'properties.effect.presets.save');path=await t.shot(width+'-'+ty+'-bottom','properties');images.append(Image.open(path).convert('RGB'))
        out=Image.new('RGB',(sum(images[k*2].width for k in range(5)),max(images[k*2].height+images[k*2+1].height for k in range(5))),(255,255,255));x=0
        for k in range(5):out.paste(images[k*2],(x,0));out.paste(images[k*2+1],(x,images[k*2].height));x+=images[k*2].width
        path=OUT/f'step{t.n:02}-{width}-pages.png';buf=io.BytesIO();out.save(buf,format='PNG',optimize=True)
        if len(buf.getvalue())<300000:path.write_bytes(buf.getvalue());t.out.setdefault('pageContactSheets',[]).append(path.name)
        else:
            split=sum(images[k*2].width for k in range(3))
            for number,(left,right) in enumerate([(0,split),(split,out.width)],1):
                p=OUT/f'step{t.n:02}-{width}-pages-{number}.png';out.crop((left,0,right,out.height)).save(p,optimize=True)
                if p.stat().st_size>=300000:raise RuntimeError('layout contact sheet exceeds limit')
                t.out.setdefault('pageContactSheets',[]).append(p.name)
    t.out['captures']=t.out['pageContactSheets']

async def neighbours(t):
    c=t.c;fx=await effect(t,'blur');await c('window.panel.set',{'panelId':'colour','visible':True,'focus':True});await asyncio.sleep(.5);cid=t.out['colours']['Ann'];t.click('colour.swatch.'+cid);t.check('palette pick while effect current',(await c('colour.current.get',{}))['colourId']==cid and (await c('app.state.get',{}))['element']['id']==fx)
    await reopened(t);sk=(await c('anim.skeleton.create',{'name':'Review Rig','skinIds':[t.ids['Bob']]}))['skeletonId'];bone=(await c('anim.bone.create',{'skeletonId':sk,'root':{'x':-2,'y':0},'tip':{'x':0,'y':0}}))['boneId'];await c('fx.create',{'type':'dropShadow','childIds':[sk],'params':{'opacity':80},'duration':24});await c('app.context.set',{'elementId':bone,'frame':4});await c('edit.selection.set',{'context':'staging','ids':[bone]});await c('anim.tool.set',{'tool':'boneManipulate'});await asyncio.sleep(1)
    shown=summary(t);t.rec('boneBefore',shown.get('bones'));b=next(b for b in shown['bones'] if b['boneId']==bone);point=[b['root'][k]+.6*(b['tip'][k]-b['root'][k]) for k in [0,1]];r=t.rect('cameraView.canvas');a=[r['x']+point[0],r['y']+point[1]];before=await c('anim.skeleton.get',{'skeletonId':sk,'frame':4});pos=await position(t);t.drag(a,[a[0],a[1]-25]);await asyncio.sleep(.7);after=await c('anim.skeleton.get',{'skeletonId':sk,'frame':4});t.rec('boneAfter',after);t.check('bone under shadow drag commits once',await position(t)==pos+1 and after!=before);await t.shot('boneShadow',None)
    await reopened(t);fx=await effect(t,'colourTransform',{'multAlpha':0});await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});m=(await c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];pt=D.c42.apply(m,-220,-70);await c('edit.selection.set',{'context':'staging','ids':[]});await c('anim.tool.set',{'tool':'select'});await asyncio.sleep(.5);r=t.rect('cameraView.canvas');t.move(r['x']+pt[0],r['y']+pt[1]);L.button(True,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.5);st=await c('app.state.get',{});t.rec('clearPick',st['selection']);t.check('clear transformed Bob not picked',t.ids['Bob'] not in st['selection']['ids'])
    await reopened(t);fx=await effect(t,'blur',{'radius':4});await c('tool.active.set',{'toolId':'grabber'});await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.4);start=await position(t);before=await pic(t)
    for n in range(5,25):field(t,'properties.effect.radius',n)
    t.click('cameraView.canvas');await asyncio.sleep(.5);end=await pic(t);t.check('twenty real edits',await position(t)==start+20)
    t.click('properties.page.element');t.rec('historyShortcutFocus',t.js('({tag:document.activeElement.tagName,id:document.activeElement.dataset.ttId})'))
    for _ in range(20):L.key(0x5a,0x11,h=t.handle)
    await asyncio.sleep(.7);t.check('twenty undos restore history and picture',await position(t)==start and before==await pic(t))
    for _ in range(20):L.key(0x59,0x11,h=t.handle)
    await asyncio.sleep(.7);t.check('twenty redos restore history and picture',await position(t)==start+20 and end==await pic(t))
    await c('project.saveAs',{'path':str(RUNTIME/'neighbours.animpkg'),'onExists':'overwrite'});await c('project.open',{'path':str(RUNTIME/'neighbours.animpkg'),'onUnsaved':'fail'});await asyncio.sleep(1);t.check('save reopen same picture',end==await pic(t))
    t.click('agent.toggle');await asyncio.sleep(.3);t.rec('agentPopover',t.js('(()=>{let e='+t.q('agent.popover')+';return {rect:e.getBoundingClientRect().toJSON(),maxWidth:getComputedStyle(e).maxWidth,viewport:innerWidth}})()'));t.check('agent popover has greatest width',t.out['agentPopover']['maxWidth']!='none');L.key(0x1b,h=t.handle);t.check('agent popover Escape closes',not t.js('!!'+t.q('agent.popover')))

async def pictures(t):
    c=t.c;rows=[];proofs=[]
    t.rec('backend',summary(t)['backend']);t.check('requested backend active',t.out['backend']==('webgpu' if t.n==77 else 'webgl2'))
    specs={'colourTransform':{'multRed':.6,'addBlue':35},'clipping':{},'dropShadow':{'opacity':65,'colour':'#203040FF'},'blur':{'radius':36},'shake':{'amplitude':.8,'waveTime':8},'flatten':{'multAlpha':.5,'flatten':True},'nested':{}}
    for ty,params in specs.items():
        await reopened(t)
        if ty=='nested':
            inner=[t.ids['Peg'],t.ids['Ann']]
            # Written order: flatten over shadow over clip over blur over Bob.
            for typ,ps in [('blur',{'radius':12}),('clipping',{}),('dropShadow',{'opacity':65,'colour':'#203040FF'}),('colourTransform',{'multAlpha':.65,'flatten':True})]:
                fx=(await c('fx.create',{'type':typ,'childIds':inner,'params':ps,'duration':24}))['effectIds'][0]
                if typ=='clipping':
                    await c('fx.paramElement.add',{'effectId':fx,'slot':'mask','elementIds':[t.ids['Mask']]});await c('element.visibility.set',{'elementIds':[t.ids['Mask']],'scope':'scene','visible':True})
                inner=[fx]
            cams=[x['id'] for x in (await c('element.list',{}))['elements'] if x['type']=='camera']
            await c('fx.create',{'type':'shake','childIds':cams,'params':{'amplitude':.3},'duration':24})
        else:await effect(t,'colourTransform' if ty=='flatten' else ty,params)
        await c('tool.active.set',{'toolId':'grabber'});await c('edit.selection.set',{'context':'staging','ids':[]});await c('fx.renderer.options.set',{'values':{'interactiveAntialiasing':True}})
        for width in [640,960,2560]:
            x0,y0=await place(t,width);x0,y0=round(x0),round(y0)
            data=await pic(t);view=np.asarray(Image.open(io.BytesIO(data)).convert('RGB'),dtype=np.int16)
            path=RUNTIME/f'final-{ty}-{width}.png'
            await c('render.frame.run',{'frame':4,'width':width,'output':'file','path':str(path),'onConflict':'overwrite'})
            final=np.asarray(Image.open(path).convert('RGB'),dtype=np.int16)
            h,w=view.shape[:2];left,top=max(0,-x0)+3,max(0,-y0)+3;right,bottom=min(final.shape[1],w-x0)-3,min(final.shape[0],h-y0)-3
            a=final[top:bottom,left:right];b=view[y0+top:y0+bottom,x0+left:x0+right]
            off=np.abs(a-b).max(axis=2);mask=inner_mask(a)
            bound=3 if ty in ['colourTransform','clipping','shake'] else 4
            judged='inside shapes'
            if ty=='blur':
                radius=36*width/1920;bound=9 if radius<14 else 7 if radius<30 else 4;mask=np.ones(off.shape,dtype=bool);judged='all pixels, antialiasing on'
            worst=int(off[mask].max());row={'type':ty,'width':width,'at':[x0,y0],'pixels':int(mask.sum()),'worstInside':worst,'bound':bound,'allWorst':int(off.max()),'judged':judged,'summary':summary(t).get('effects')}
            rows.append(row);t.check(ty+' '+str(width)+' inside shapes',worst<=bound,row)
            if width==960:
                im=Image.new('RGB',(a.shape[1]*2,a.shape[0]));im.paste(Image.fromarray(a.astype('uint8')),(0,0));im.paste(Image.fromarray(b.astype('uint8')),(a.shape[1],0));out=(RUNTIME if t.n==77 else OUT)/f'step{t.n:02}-{ty}.png';im.save(out,optimize=True);t.out.setdefault('captures',[]).append(out.name);proofs.append((ty,im))
    t.rec('comparisons',rows)
    if t.n==77:
        from PIL import ImageDraw
        sheet=Image.new('RGB',(max(im.width for _,im in proofs),sum(im.height+20 for _,im in proofs)),'white');draw=ImageDraw.Draw(sheet);y=0
        for label,im in proofs:draw.text((4,y+3),label,fill='black');sheet.paste(im,(0,y+20));y+=im.height+20
        path=OUT/'step77-comparisons.png';sheet.save(path,optimize=True);t.out['captures']=[path.name]

async def release_frames(t,name):
    # Passive readback at each display callback; WebGL2 retains its drawing buffer.
    t.js('window.__reviewFrames={go:true,rows:[]};(()=>{const c='+t.q('cameraView.canvas')+';function next(now){if(!window.__reviewFrames.go)return;window.__reviewFrames.rows.push({now,png:c.querySelector("canvas").toDataURL("image/png"),summary:JSON.parse(c.getAttribute("data-tt-value"))});requestAnimationFrame(next)}requestAnimationFrame(next)})()')
    await asyncio.sleep(.10);release=time.perf_counter();L.button(False,h=t.handle);await asyncio.sleep(.40)
    rows=t.js('window.__reviewFrames.go=false;window.__reviewFrames.rows.map(x=>({now:x.now,png:x.png,rev:x.summary.drawings?.map(d=>d.rev)||[],effects:x.summary.effects}))')
    t.js('delete window.__reviewFrames')
    ims=[Image.open(io.BytesIO(base64.b64decode(r['png'].split(',')[1]))).convert('RGB') for r in rows]
    if not ims:raise RuntimeError('no display-frame readbacks')
    arrays=[np.asarray(im,dtype=np.int16) for im in ims]
    first,last=arrays[0],arrays[-1];mask=inner_mask(first)&inner_mask(last)
    # The pointer's thin way under a clip is overlay furniture and disappears at release.
    accent=np.array([32,128,255]);mask&=np.abs(first-accent).max(axis=2)>8
    diffs=[]
    for a in arrays:
        off=np.minimum(np.abs(a-first).max(axis=2),np.abs(a-last).max(axis=2))
        diffs.append({'worstStableInterior':int(off[mask].max()),'over2':int((off[mask]>2).sum())})
    t.rec(name+'frames',{'count':len(rows),'times':[r['now'] for r in rows],'revisions':[r['rev'] for r in rows],'differences':diffs,'capture':'canvas readback at every display callback from before release through 400 ms after'})
    t.check(name+' no intermediate wrong interior',all(d['over2']==0 for d in diffs))
    # Every captured frame is in this contact sheet, in time order.
    from PIL import ImageDraw
    thumbw=300;thumbh=round(ims[0].height*thumbw/ims[0].width);cols=4;out=Image.new('RGB',(cols*thumbw,((len(ims)+cols-1)//cols)*(thumbh+18)),(255,255,255));draw=ImageDraw.Draw(out)
    for k,im in enumerate(ims):
        im.thumbnail((thumbw,thumbh));x=(k%cols)*thumbw;y=(k//cols)*(thumbh+18);out.paste(im,(x,y));draw.text((x+3,y+thumbh+2),str(k)+' '+str(round(rows[k]['now']-rows[0]['now'],1))+' ms',fill=(0,0,0))
    path=RUNTIME/(name+'-frames.png');out.save(path,optimize=True)
    return out

async def working(t):
    c=t.c
    scopes={'colour':('colourTransform',{'multAlpha':.5,'multRed':.7,'addBlue':40}),'clip':('clipping',{}),'blur':('blur',{'radius':18}),'flatten':('colourTransform',{'multAlpha':.5,'flatten':True})}
    for scope,(typ,ps) in scopes.items():
        sheets=[]
        for tool in ['brush','rectangle','paint']:
            await reopened(t);await effect(t,typ,ps);await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});await c('tool.active.set',{'toolId':tool});await asyncio.sleep(.5)
            if tool=='paint':
                await c('draw.rectangle.add',{'from':{'x':-245,'y':-110},'to':{'x':-205,'y':-70},'layer':'new','thickness':4})
            mapping=(await c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];r=t.rect('cameraView.canvas')
            a=D.c42.apply(mapping,-235,-100);b=D.c42.apply(mapping,-100,55)
            if tool=='paint':a=b=D.c42.apply(mapping,-225,-90)
            a=[a[0]+r['x'],a[1]+r['y']];b=[b[0]+r['x'],b[1]+r['y']]
            p=await position(t);t.move(*a);L.button(True,h=t.handle)
            for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,h=t.handle)
            await asyncio.sleep(.5);sheets.append(await release_frames(t,scope+'-'+tool));await asyncio.sleep(.4);t.check(scope+' '+tool+' committed',await position(t)==p+1)
        width=max(im.width for im in sheets);height=sum(im.height for im in sheets);out=Image.new('RGB',(width,height),(255,255,255));y=0
        for im in sheets:out.paste(im,(0,y));y+=im.height
        path=OUT/f'step09-{scope}.png';out.save(path,optimize=True)
        if path.stat().st_size>=300000:raise RuntimeError('release contact sheet exceeds 300 kB')
        t.out.setdefault('captures',[]).append(path.name)
    sheets=[]
    for name,typ,on in [('shadow-transform','dropShadow','Bob'),('mask-transform','clipping','Mask')]:
        await reopened(t);await effect(t,typ);await c('app.context.set',{'elementId':t.ids[on],'frame':4});await c('edit.selection.set',{'context':'staging','ids':[t.ids[on]]});await c('anim.tool.set',{'tool':'select'});await asyncio.sleep(.5)
        m=(await c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView'];pt=D.c42.apply(m,-200,-50);r=t.rect('cameraView.canvas');a=[r['x']+pt[0],r['y']+pt[1]]
        p=await position(t);t.move(*a);L.button(True,h=t.handle)
        for k in range(1,13):t.move(a[0]+30*k/12,a[1]-18*k/12,h=t.handle)
        await asyncio.sleep(.5);sheets.append(await release_frames(t,name));t.check(name+' committed once',await position(t)==p+1)
    out=Image.new('RGB',(max(im.width for im in sheets),sum(im.height for im in sheets)),(255,255,255));y=0
    for im in sheets:out.paste(im,(0,y));y+=im.height
    path=OUT/'step09-transforms.png';out.save(path,optimize=True);t.out.setdefault('captures',[]).append(path.name)

async def run_case(t,n):
    c=t.c
    if n==1:
        for ty in TYPES:
            await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});t.click('properties.page.toolOptions')
            before=(await c('element.list',{}))['elements'];p=await position(t);t.click('effectTools.'+ty);await asyncio.sleep(.7)
            after=(await c('element.list',{}))['elements'];old={x['id'] for x in before};new=[x for x in after if x['id'] not in old and x['type']==ty];st=await c('app.state.get',{})
            t.check(ty+' exactly one effect',len(new)==1)
            t.check(ty+' becomes current',bool(new) and st['element']['id']==new[0]['id'])
            t.check(ty+' page shown',t.js('!!'+t.q('properties.effect')))
            t.check(ty+' parents nothing',next(x for x in before if x['id']==t.ids['Bob']).get('parentId')==next(x for x in after if x['id']==t.ids['Bob']).get('parentId'))
            t.check(ty+' one creation step',await position(t)==p+1)
            L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.4);t.check(ty+' undo one',await position(t)==p)
        t.rec('palette',t.tree('effectTools'))
        await t.shot('palette',None)
        # Menu routes are actual native menu clicks.
        await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});D.choose_menu(['Element','Add','Blur']);await asyncio.sleep(.6)
        t.rec('menuCreated',await c('app.state.get',{}));L.key(0x5a,0x11,h=t.handle)
        await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.7)
        before={x['id'] for x in (await c('element.list',{}))['elements']};t.click('timeline.add');await asyncio.sleep(.5);after=(await c('element.list',{}))['elements'];t.rec('timelineAddResult',[x for x in after if x['id'] not in before]);t.rec('timelineToolbar',t.tree('timeline.toolbar'));L.key(0x5a,0x11,h=t.handle)
        t.click('timeline.row.'+t.ids['Bob'],right=True);t.rec('timelineRowMenu',t.tree('timeline.rowMenu'));t.click('timeline.rowMenu.timeline.row.add.blur');await asyncio.sleep(.5);t.rec('rowMenuCreated',await c('app.state.get',{}));L.key(0x5a,0x11,h=t.handle)
        await c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.7)
        t.click('xsheet.grid',right=True);t.rec('sheetContext',t.tree('xsheet'));await t.shot('sheetContext',None);L.key(0x1b,h=t.handle)
        await c('app.mode.set',{'mode':'drawing'})
        await c('view.active.set',{'viewId':'drawingView'});await c('window.panel.set',{'panelId':'drawingView','visible':True,'focus':True});await asyncio.sleep(.7)
        t.rec('drawingTooltip',t.js(t.q('effectTools.blur')+'.title'));t.click('effectTools.blur');await asyncio.sleep(.6);t.rec('drawingWarning',t.js('document.body.innerText'));t.rec('drawingModal',(await c('app.state.get',{})).get('modal'));L.key(0x5a,0x11,h=t.handle)
    elif n==2:await timeline(t)
    elif n==10:await presets(t)
    elif n==13:await options(t)
    elif n in [14,114]:await layout(t)
    elif n==15:await neighbours(t)
    elif n==3:
        for ty in TYPES:
            await reopened(t);fx=await effect(t,ty)
            facts=await c('fx.types.get',{'effectType':ty});t.rec(ty+'Schema',facts)
            t.rec(ty+'Fields',t.tree('properties.effect'))
            for name,schema in facts['paramsSchema']['properties'].items():
                ident='properties.effect.'+name
                present=t.js('!!'+t.q(ident));t.check(ty+' '+name+' present',present)
                if not present:continue
                if schema.get('type') not in ('number','integer'):continue
                reach(t,ident)
                info=t.js('(()=>{let e='+t.q(ident)+',s='+t.q(ident+'.slider')+';return {label:e.getAttribute("aria-label"),slider:s?{min:s.min,max:s.max,disabled:s.disabled,title:s.title}:null}})()')
                t.rec(ty+'.'+name,info)
                if info['slider'] and info['slider']['disabled']:
                    t.check(ty+' disabled '+name+' reason',bool(info['slider']['title']));continue
                low=schema.get('minimum');high=schema.get('maximum')
                before=(await c('fx.params.get',{'effectId':fx,'frame':4}))
                for value in [low-1,high+1] if low is not None and high is not None else []:
                    p=await position(t);field(t,ident,value)
                    t.check(ty+' '+name+' refuses '+str(value),await position(t)==p)
                    t.rec(ty+'.'+name+'.'+str(value),{'typed':t.js(t.q(ident)+'.value'),'row':t.js(t.q(ident)+'.closest(".effect-row").innerText')})
                    L.key(0x1b,h=t.handle)
                slid=ident+'.slider'
                if info['slider']:
                    p=await position(t);start=len(writes(t));beforepic=await pic(t);held(t,slid,.37);heldpic=await pic(t);t.check(ty+' '+name+' held no step',await position(t)==p);t.check(ty+' '+name+' held sends nothing',len(writes(t))==start)
                    L.key(0x1b,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.4)
                    t.check(ty+' '+name+' escape no step',await position(t)==p)
                    t.check(ty+' '+name+' escape restores',(await c('fx.params.get',{'effectId':fx,'frame':4}))==before)
                    t.check(ty+' '+name+' escape picture',await pic(t)==beforepic)
                    t.check(ty+' '+name+' escape sends nothing',len(writes(t))==start)
                    p=await position(t);held(t,slid,.43);L.button(False,h=t.handle);await asyncio.sleep(.5)
                    t.check(ty+' '+name+' release one step',await position(t)==p+1)
                    reach(t,slid);t.click(slid);p=await position(t)
                    # A held physical Right key must not commit until key-up.
                    L.front(t.handle);inp=D.INPUT(type=1);inp.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(0x27,0),9,0,None);D.u32.SendInput(1,L.ctypes.byref(inp),L.ctypes.sizeof(inp));time.sleep(.3)
                    t.check(ty+' '+name+' key-down no step',await position(t)==p)
                    L.front(t.handle);inp.ki.dwFlags=11;D.u32.SendInput(1,L.ctypes.byref(inp),L.ctypes.sizeof(inp));await asyncio.sleep(.4)
                    t.check(ty+' '+name+' key-up one step',await position(t)==p+1)
            if ty=='dropShadow':
                reach(t,'properties.effect.colour');t.click('properties.effect.colour');t.rec('shadowChooser',t.tree('colourChooser'));t.check('shadow chooser lacks alpha',not t.js('!!'+t.q('colourChooser.alpha')));t.click('colourChooser.cancel')
            await t.shot(ty,'properties')
    elif n==4:
        for ty,param in SLIDERS.items():
            await reopened(t);await effect(t,ty)
            held(t,'properties.effect.'+param+'.slider',.45);a=await pic(t);L.button(False,h=t.handle);await asyncio.sleep(.8);b=await pic(t)
            await image_check(t,ty,a,b)
        await reopened(t);fx=await effect(t,'dropShadow');await c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.6)
        await shadow_drag(t,'corner')
    elif n==5:
        for cause in ['sameEffect','undo','frame','delete']:
            await reopened(t);fx=await effect(t,'blur',{'radius':4});ident='properties.effect.radius.slider'
            baseline=await c('fx.params.get',{'effectId':fx,'frame':4});ss=await L.e.run_cmd(t.t.s,'inspect.screenshot',{})
            rf=await c('render.frame.run',{'frame':4,'width':640,'output':'file','onConflict':'overwrite','path':str(RUNTIME/(cause+'-before.png'))})
            p=await position(t);held(t,ident,.65)
            t.check(cause+' committed params while held',await c('fx.params.get',{'effectId':fx,'frame':4})==baseline)
            ss2=await L.e.run_cmd(t.t.s,'inspect.screenshot',{})
            t.check(cause+' agent screenshot committed',D.c42.png_of(ss)==D.c42.png_of(ss2))
            rf2=await c('render.frame.run',{'frame':4,'width':640,'output':'file','onConflict':'overwrite','path':str(RUNTIME/(cause+'-held.png'))})
            t.check(cause+' final render committed',(RUNTIME/(cause+'-before.png')).read_bytes()==(RUNTIME/(cause+'-held.png')).read_bytes())
            t.check(cause+' held no commit',await position(t)==p)
            if cause=='sameEffect':await c('fx.params.set',{'effectId':fx,'frame':4,'values':{'radius':8}})
            elif cause=='undo':await c('edit.undo',{})
            elif cause=='frame':await c('timeline.currentFrame.set',{'frame':5})
            else:await c('element.delete',{'elementIds':[fx]})
            p=await position(t);await asyncio.sleep(.6);L.button(False,h=t.handle);await asyncio.sleep(.6)
            t.check(cause+' stale release no step',await position(t)==p)
            t.rec(cause+'Body',t.js('document.body.innerText'))
            if cause=='sameEffect':await t.shot('conflict','properties')
    elif n in [7,77]:await pictures(t)
    elif n==6:
        for ty in ['colourTransform','blur','shake']:
            await reopened(t);fx=await effect(t,ty);key='properties.effect.key'
            t.check(ty+' no keys line','No keyframes' in t.js(t.q('properties.effect.keyMode')+'.innerText'))
            t.click(key);await asyncio.sleep(.4);g=await c('fx.get',{'effectId':fx});t.rec(ty+'first',g)
            t.check(ty+' at key line','at a keyframe' in t.js(t.q('properties.effect.keyMode')+'.innerText').lower())
            await c('timeline.currentFrame.set',{'frame':10});await asyncio.sleep(.4)
            t.check(ty+' adds key line','adds a keyframe' in t.js(t.q('properties.effect.keyMode')+'.innerText').lower())
            t.click(key);await asyncio.sleep(.3)
            await c('timeline.currentFrame.set',{'frame':7});await asyncio.sleep(.3);t.click('properties.effect.key.previous');await asyncio.sleep(.3);t.check(ty+' previous between',(await c('app.state.get',{}))['frame']==4)
            t.click('properties.effect.key.next');await asyncio.sleep(.3);t.check(ty+' next at key',(await c('app.state.get',{}))['frame']==10)
            t.click('properties.effect.key.previous');await asyncio.sleep(.3);t.check(ty+' previous at key',(await c('app.state.get',{}))['frame']==4)
            await c('timeline.currentFrame.set',{'frame':7});await asyncio.sleep(.3);t.click('properties.effect.key.next');await asyncio.sleep(.3);t.check(ty+' next between',(await c('app.state.get',{}))['frame']==10)
            t.click(key);await asyncio.sleep(.3);g=await c('fx.get',{'effectId':fx});t.check(ty+' removes all at frame',all(not any(k['frame']==10 for k in v.get('keyframes',[])) for v in g['dynamic'].values()))
            await c('timeline.currentFrame.set',{'frame':7});await asyncio.sleep(.3);held(t,'properties.effect.'+SLIDERS[ty]+'.slider',.41);L.button(False,h=t.handle);await asyncio.sleep(.5);g=await c('fx.get',{'effectId':fx});t.rec(ty+'auto',g)
            t.check(ty+' every parameter keyed',all(any(k['frame']==7 for k in v.get('keyframes',[])) for v in g['dynamic'].values()))
            # Short span gives an outside frame without changing the 24-frame scene.
            await c('element.timing.set',{'elementIds':[fx],'duration':12})
            await c('timeline.currentFrame.set',{'frame':20});await asyncio.sleep(.4);t.rec(ty+'outside',t.tree('properties.effect.keys'));t.check(ty+' outside disabled',t.js(t.q(key)+'.disabled'));t.check(ty+' outside reason',bool(t.js(t.q(key)+'.title')))
            await c('timeline.currentFrame.set',{'frame':7});await asyncio.sleep(.4)
            param=SLIDERS[ty];reach(t,'properties.effect.'+param+'.function');t.click('properties.effect.'+param+'.function');await asyncio.sleep(.7);t.rec(ty+'function',t.js('document.body.innerText'));t.rec(ty+'functionCommands',[x for x in t.page.calls if x.get('command')=='anim.functionEditor.open'])
    elif n==8:
        for part in ['side','corner','inside']:
            await reopened(t);fx=await effect(t,'dropShadow',{'opacity':100,'colour':'#203050FF'});await shadow_drag(t,part)
        await reopened(t);fx=await effect(t,'dropShadow',{'opacity':100,'colour':'#203050FF'});await c('anim.tool.set',{'tool':'transform'})
        await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});m=(await c('draw.viewMapping.get',{'view':'cameraView'}))['drawingToView']
        points={'Bob':D.c42.apply(m,-220,-70),'empty':D.c42.apply(m,20,-70)}
        for name,pt in points.items():
            if name=='empty':await c('element.visibility.set',{'elementIds':[t.ids['Background']],'scope':'scene','visible':False})
            await c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.5);r=t.rect('cameraView.canvas');t.move(r['x']+pt[0],r['y']+pt[1]);L.button(True,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.5)
            st=await c('app.state.get',{});t.rec(name+'Pick',st);selection=st['selection']['ids'];t.check(name+' click picks content',t.ids['Bob'] in selection if name=='Bob' else len(selection)==0)
    elif n==9:await working(t)
    elif n==40:
        for ty in ['colourTransform','dropShadow','blur','shake']:
            await reopened(t,False);t.rec(ty+'reopenScene',summary(t));fx=await effect(t,ty)
            t.rec(ty+'get',await c('fx.get',{'effectId':fx}));t.rec(ty+'list',await c('element.list',{}))
            t.rec(ty+'sceneBefore',summary(t));await asyncio.sleep(2);t.rec(ty+'sceneRest',summary(t))
            before=await pic(t);held(t,'properties.effect.'+SLIDERS[ty]+'.slider',.63);a=await pic(t);t.rec(ty+'sceneHeld',summary(t));L.button(False,h=t.handle);await asyncio.sleep(2);b=await pic(t)
            t.rec(ty+'sceneReleased',summary(t));t.rec(ty+'params',await c('fx.params.get',{'effectId':fx,'frame':4}));t.rec(ty+'history',await position(t));t.rec(ty+'writes',writes(t))
            t.check(ty+' picture actually previews',before!=a);await image_check(t,ty,before,a)
    elif n==41:
        await effect(t,'colourTransform',{'multRed':.3});await asyncio.sleep(.6)
        await reopened(t,False);fx=await effect(t,'dropShadow',{'opacity':70});await asyncio.sleep(2)
        stale=await pic(t);t.rec('beforeRemount',summary(t));t.rec('actualEffect',await c('fx.get',{'effectId':fx}))
        t.rec('committedRevision',(await L.e.run_cmd(t.t.s,'fx.params.get',{'effectId':fx,'frame':4})).get('documentRev'))
        await remount_view(t);await asyncio.sleep(2)
        fresh=await pic(t);t.rec('afterRemount',summary(t));await image_check(t,'reopen-remount',stale,fresh)
        t.check('remount changes stale picture without document edit',stale!=fresh)
    elif n==55:
        await reopened(t);fx=await effect(t,'blur',{'radius':4});before=await pic(t);v=await c('fx.params.get',{'effectId':fx,'frame':4})
        held(t,'properties.effect.radius.slider',.65);during=await pic(t);t.rec('heldParams',await c('fx.params.get',{'effectId':fx,'frame':4}));t.rec('committedBefore',v)
        L.key(0x1b,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.5);after=await pic(t)
        t.check('camera screenshot includes held preview',before!=during);t.check('escape camera equals committed before',before==after)
        await image_check(t,'committed-vs-agent-held',before,during)
    elif n==33:
        for ty,param in SLIDERS.items():
            await reopened(t);fx=await effect(t,ty);before=await pic(t);held(t,'properties.effect.'+param+'.slider',.3);during=await pic(t);t.check(ty+' visible preview changes',before!=during);L.key(0x1b,h=t.handle);L.button(False,h=t.handle);await asyncio.sleep(.5);t.check(ty+' visible escape restores',before==await pic(t))
        await reopened(t);fx=await effect(t,'blur',{'radius':24});t.click('properties.effect.radial');await asyncio.sleep(.4)
        for value in [-1,361]:
            p=await position(t);field(t,'properties.effect.angle',value);t.rec('angle'+str(value),t.js(t.q('properties.effect.angle')+'.closest(".effect-row").innerText'));t.check('angle '+str(value)+' refused',await position(t)==p);L.key(0x1b,h=t.handle)
        held(t,'properties.effect.angle.slider',.3);L.button(False,h=t.handle);await asyncio.sleep(.4)
        await reopened(t);fx=await effect(t,'dropShadow');t.rec('shadowFields',t.tree('properties.effect.transform'))
        for part,value in [('x',.7),('y',-.6),('scaleX',1.3),('scaleY',.8),('skew',20)]:
            ident='properties.effect.transform.'+part;p=await position(t);field(t,ident,value);t.check(part+' typed commits once',await position(t)==p+1);t.rec(part+'value',await c('fx.params.get',{'effectId':fx,'frame':4}));t.rec(part+'sliderPresent',t.js('!!'+t.q(ident+'.slider')))
        for value in [-90,90]:
            p=await position(t);field(t,'properties.effect.transform.skew',value);t.check('shadow skew '+str(value)+' refused',await position(t)==p);L.key(0x1b,h=t.handle)
        t.click('properties.effect.transform.reset');await asyncio.sleep(.4);t.rec('reset',await c('fx.params.get',{'effectId':fx,'frame':4}))
        t.click('properties.effect.colour');t.rec('chooserBefore',t.tree('colourChooser'));t.typefield('colourChooser.field.r','40');L.key(0x0d,h=t.handle);t.typefield('colourChooser.field.g','80');L.key(0x0d,h=t.handle);t.typefield('colourChooser.field.b','120');L.key(0x0d,h=t.handle);t.click('colourChooser.ok');await asyncio.sleep(.6);t.rec('chosen',await c('fx.params.get',{'effectId':fx,'frame':4}));await t.shot('shadowFields','properties')
    elif n==12:
        await reopened(t);fx=await effect(t,'blur',{'radius':36});x0,y0=map(round,await place(t,640));await asyncio.sleep(1)
        data=await pic(t);view=np.asarray(Image.open(io.BytesIO(data)).convert('RGB'),dtype=np.int16);shown=summary(t);t.rec('fallback',shown)
        t.check('fallback label with reason',shown['effects']['shows']=='picture' and 'more memory' in shown['effects']['label'])
        path=RUNTIME/'fallback-final.png';await c('render.frame.run',{'frame':4,'width':640,'output':'file','path':str(path),'onConflict':'overwrite'});final=np.asarray(Image.open(path).convert('RGB'),dtype=np.int16);h,w=final.shape[:2];a=final[3:h-3,3:w-3];b=view[y0+3:y0+h-3,x0+3:x0+w-3];off=np.abs(a-b).max(axis=2);t.check('fallback renderer within 2',int(off.max())<=2,{'worst':int(off.max()),'pixels':int(off.size)})
        await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});await c('edit.selection.set',{'context':'staging','ids':[t.ids['Bob']]});await c('anim.tool.set',{'tool':'transform'});await asyncio.sleep(.7);t.rec('overlays',summary(t));await t.shot('fallbackOverlays',None)
        await c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.4);before=await pic(t);p=await position(t);held(t,'properties.effect.radius.slider',.7);await asyncio.sleep(.4);t.rec('dragLabel',summary(t)['effects']);t.check('fallback says not updated during drag','not updated while you drag' in (summary(t)['effects']['label'] or ''));t.rec('heldHasNoCommit',await position(t)==p);await t.shot('fallbackSliderHeld',None);during=await pic(t);await image_check(t,'fallback-drag',before,during);L.button(False,h=t.handle);await asyncio.sleep(.7)
        await c('fx.allEffects.set',{'enabled':False});await asyncio.sleep(.6);t.rec('causeEnded',summary(t)['effects']);t.check('fallback normal picture returns',summary(t)['effects']['label'] is None)
    elif n==11:
        import socket
        fx=await effect(t,'blur',{'radius':{'keyframes':[{'frame':1,'value':4},{'frame':24,'value':36}]}})
        await c('fx.create',{'type':'dropShadow','childIds':[fx],'params':{'opacity':70},'duration':24})
        shake=(await c('fx.create',{'type':'shake','childIds':[t.ids['Peg']],'params':{'amplitude':.5,'waveTime':8},'duration':8}))['effectIds'][0]
        await c('anim.loop.set',{'nodeId':shake,'loops':3});await c('app.context.set',{'elementId':fx,'frame':1});t.click('properties.page.element');await c('playback.loop.set',{'enabled':True})
        before=await pic(t);start=len(t.page.calls);await c('playback.start',{'fromFrame':1});await asyncio.sleep(.25)
        rows=[]
        for _ in range(8):
            rows.append({'state':await c('playback.state.get',{}),'page':t.js(t.q('properties.effect.radius')+'.value')});await asyncio.sleep(.25)
        during=await pic(t);calls=t.page.calls[start:];t.check('picture changes during playback',before!=during);t.check('effect page no per-frame reads',not any(x.get('command') in ['fx.get','fx.params.get'] for x in calls))
        await c('playback.stop',{});await asyncio.sleep(.7);after=await c('playback.state.get',{});t.rec('playback',{'machine':socket.gethostname(),'samples':rows,'after':after,'frameMetrics':summary(t)['metrics']['frameMs'],'pageReadsWhilePlaying':[x for x in calls if x.get('command') in ['fx.get','fx.params.get']]});t.check('page still during play',len({x['page'] for x in rows})==1);t.rec('pageAfterStop',t.js(t.q('properties.effect.radius')+'.value'))
    elif n==16:
        await c('window.panel.set',{'panelId':'xsheet','visible':True,'focus':True});await asyncio.sleep(.6)
        t.click('xsheet.header.'+t.ids['Bob'],right=True);t.rec('headerMenu',t.tree('xsheet.headerMenu'));L.key(0x1b,h=t.handle)
        for el in (await c('element.list',{}))['elements']:
            if el['type']=='drawing':await c('xsheet.columnWidth.set',{'elementId':el['id'],'width':40})
        await asyncio.sleep(.4);r=t.rect('xsheet.grid');t.move(min(r['right'],t.js('innerWidth'))-12,r['y']+12);L.button(True,right=True,h=t.handle);L.button(False,right=True,h=t.handle);await asyncio.sleep(.3);t.rec('emptyGridMenu',t.tree('xsheet.gridMenu'));await t.shot('sheetMenus',None);L.key(0x1b,h=t.handle)
    elif n==17:
        for route in ['native','row']:
            await reopened(t);await c('app.context.set',{'elementId':t.ids['Bob'],'frame':4});t.click('properties.page.toolOptions')
            if route=='native':D.choose_menu(['Element','Add','Blur'])
            else:
                await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.4);t.click('timeline.row.'+t.ids['Bob'],right=True);t.click('timeline.rowMenu.timeline.row.add.blur')
            await asyncio.sleep(.6);t.rec(route+'current',await c('app.state.get',{}));t.rec(route+'page',t.tree('properties'));t.check(route+' creation shows effect page',t.js('!!'+t.q('properties.effect')));await t.shot(route+'Page','properties')
    elif n==22:
        fx=(await c('fx.create',{'type':'clipping','duration':24}))['effectIds'][0];await c('app.context.set',{'elementId':fx,'frame':4});await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await c('timeline.effectParameterRows.set',{'elementId':fx,'visible':True});await asyncio.sleep(.7)
        t.click('effectTools.parameterRows');await asyncio.sleep(.5);before=await c('fx.paramRows.get',{});t.rec('hidden',before)
        await c('project.saveAs',{'path':str(RUNTIME/'rows.animpkg'),'onExists':'overwrite'});await c('project.open',{'path':str(RUNTIME/'rows.animpkg'),'onUnsaved':'fail'});await asyncio.sleep(1)
        after=await c('fx.paramRows.get',{});t.rec('reopened',after);t.check('parameter visibility persists',before==after)
        await c('app.context.set',{'elementId':fx,'frame':4});await asyncio.sleep(.5);t.click('effectTools.parameterRows');await asyncio.sleep(.5);t.rec('shown',await c('fx.paramRows.get',{}));t.check('parameter rows toggle on',next(r for r in (await c('fx.paramRows.get',{}))['effects'] if r['effectId']==fx)['visible']);await t.shot('timeline',None)
    elif n==18:
        fx=await effect(t,'blur');p=next(p for p in (await c('fx.preset.list',{}))['presets'] if p['source']=='builtin' and p['effectType']=='blur');ident='properties.effect.presets.'+p['id'];reach(t,ident);t.click(ident,right=True);await asyncio.sleep(1);menu=t.tree('properties.effect.presets.contextMenu');t.rec('builtinMenu',menu);await t.shot('builtinMenu','properties');rename='properties.effect.presets.contextMenu.rename';disabled=t.js(t.q(rename)+'.getAttribute("aria-disabled")')=='true';t.check('built-in Rename disabled',disabled)
        if not disabled:
            t.click(rename);await asyncio.sleep(.4);t.rec('renameDialog',t.tree('fx.renamePreset'));t.typefield('fx.renamePreset.value','Changed Builtin');t.click('fx.renamePreset.submit');await asyncio.sleep(.5);t.rec('refusal',t.js('document.body.innerText'));t.rec('presetAfter',await c('fx.preset.get',{'presetId':p['id']}));
            if t.js('!!'+t.q('fx.renamePreset.cancel')):t.click('fx.renamePreset.cancel')
    elif n==19:
        await effect(t,'blur',{'radius':30})
        for enabled in [False,True]:
            await c('fx.allEffects.set',{'enabled':enabled});await asyncio.sleep(.7);D.choose_menu(['View','Staging Display']);await asyncio.sleep(.4);m=D.native_item(['View','Staging Display','Effects in Views']);state=D.u32.GetMenuState(m[0],m[1],0x400);t.rec('menuState'+str(enabled),{'raw':state,'checked':bool(state&8),'kernel':await c('fx.allEffects.get',{}),'palette':t.js(t.q('effectTools.allEffects')+'.getAttribute("aria-pressed")')});await t.shot('switchMenu'+str(enabled),None,native=True);t.check('visible menu check matches '+str(enabled),bool(state&8)==enabled);L.key(0x1b,h=t.handle);L.key(0x1b,h=t.handle)
    elif n==120:
        from fallback_hook import HookClient,controller,redrawn
        await effect(t,'blur',{'radius':20});hook=HookClient(D);ident=controller(hook);size=t.js('(()=>{const c='+t.q('cameraView.canvas')+'.querySelector("canvas");return c.width+"x"+c.height})()');t.rec('hook',{'method':'live EffectFallback.redrawn boundary','milliseconds':120,'size':size,'artificialTiming':True})
        t.rec('hardwareControl',redrawn(hook,ident,size,False,3));await asyncio.sleep(.4);t.check('slow hardware redraws do not start fallback',summary(t)['effects']['label'] is None)
        t.rec('twoSoftwareRedraws',redrawn(hook,ident,size,True,2));await asyncio.sleep(.4);t.check('two slow software redraws do not start fallback',summary(t)['effects']['label'] is None)
        t.rec('thirdSoftwareRedraw',redrawn(hook,ident,size,True));await asyncio.sleep(1);t.rec('speedStarted',summary(t)['effects']);t.check('third slow software redraw starts fallback','too slowly' in (summary(t)['effects']['label'] or ''));await t.shot('softwareFallback',None)
        redrawn(hook,ident,size,True,1,0);await asyncio.sleep(.4);t.check('fast later redraw does not end fallback','too slowly' in (summary(t)['effects']['label'] or ''))
        await c('fx.allEffects.set',{'enabled':False});await asyncio.sleep(.6);t.check('no scope ends speed fallback',summary(t)['effects']['label'] is None);await c('fx.allEffects.set',{'enabled':True});await asyncio.sleep(.5);t.check('new fast scope starts normal',summary(t)['effects']['label'] is None)
        redrawn(hook,ident,size,True,3);await asyncio.sleep(.8);t.check('speed fallback starts again','too slowly' in (summary(t)['effects']['label'] or ''));before=t.rect('cameraView.canvas');r=D.wintypes.RECT();D.u32.GetWindowRect(t.handle,L.ctypes.byref(r));L.move_screen(r.right-3,r.bottom-3,t.handle);L.button(True,h=t.handle)
        for k in range(1,13):L.move_screen(r.right-3-45*k/12,r.bottom-3,t.handle)
        L.button(False,h=t.handle);await asyncio.sleep(.8);after=t.rect('cameraView.canvas');t.rec('sizeReset',{'before':[before['width'],before['height']],'after':[after['width'],after['height']],'effects':summary(t)['effects']});t.check('physical size change occurred',before['width']!=after['width']);t.check('size change ends speed fallback',summary(t)['effects']['label'] is None and summary(t)['effects']['shows']=='tree')
    elif n==155:
        await reopened(t);fx=await effect(t,'blur',{'radius':4});await c('tool.active.set',{'toolId':'grabber'});await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.4);unfocused=await pic(t);t.click('cameraView.canvas');before=await pic(t);t.rec('focusChangesCapture',unfocused!=before);start=await position(t);t.rec('beforeParams',await c('fx.params.get',{'effectId':fx,'frame':4}));t.rec('beforeState',await c('app.state.get',{}))
        for value in range(5,25):field(t,'properties.effect.radius',value)
        t.click('cameraView.canvas');await asyncio.sleep(.5);end=await pic(t);t.rec('editedPosition',await position(t));
        t.rec('focusAfterCanvasClick',t.js('({tag:document.activeElement.tagName,id:document.activeElement.dataset.ttId})'));t.click('properties.page.element');t.rec('documentHistoryFocus',t.js('({tag:document.activeElement.tagName,id:document.activeElement.dataset.ttId})'));positions=[]
        for _ in range(20):
            old=await position(t);L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.06);now=await position(t);positions.append(now)
            if now!=old-1:raise RuntimeError('document Undo had no effect; focus '+str(t.js('({tag:document.activeElement.tagName,id:document.activeElement.dataset.ttId})')))
        t.rec('undoPositions',positions)
        await asyncio.sleep(1);undone=await pic(t);t.rec('undoPosition',await position(t));t.rec('undoParams',await c('fx.params.get',{'effectId':fx,'frame':4}));t.rec('undoState',await c('app.state.get',{}));await image_check(t,'undo-reference',before,undone);t.check('undo twenty positions',await position(t)==start)
        positions=[]
        for _ in range(20):
            old=await position(t);L.key(0x59,0x11,h=t.handle);await asyncio.sleep(.06);now=await position(t);positions.append(now)
            if now!=old+1:raise RuntimeError('document Redo had no effect')
        t.rec('redoPositions',positions)
        await asyncio.sleep(.8);t.check('redo twenty positions and picture',await position(t)==start+20 and end==await pic(t))
    else:raise RuntimeError('case not implemented')
