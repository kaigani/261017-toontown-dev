import sys, importlib.util, asyncio, ctypes, json, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'source/review-c71b-r2'))
sp=importlib.util.spec_from_file_location('review_live',ROOT/'source/review-c71b-r2/live.py')
L=importlib.util.module_from_spec(sp);sys.modules['review_live']=L;sp.loader.exec_module(L)
L.OUT=ROOT/'reviews/evidence/M7-C7.1b-r3';L.OUT.mkdir(parents=True,exist_ok=True)
L.RUNTIME=ROOT/'source/review-c71b-r3/runtime';L.RUNTIME.mkdir(parents=True,exist_ok=True)
L.FILES=L.RUNTIME/'assets';L.FILES.mkdir(exist_ok=True)
from helpers import *
import helpers
helpers.OUT=L.OUT;helpers.FILES=L.FILES
from steps import content
D=L.D

async def file(t,path=None):
    await asyncio.sleep(1);h=t.native()
    if h==t.mainhandle or h==t.handle:raise RuntimeError('file dialog not foreground')
    if path is None:L.key(0x1b,h=h)
    else:
        L.key(0x4e,0x12,h=h)
        for _ in range(4):
            L.key(0x41,0x11,h=h);L.text(str(path),h=h);time.sleep(.3)
            field=D.file_name_field();buf=ctypes.create_unicode_buffer(1024)
            if field is None:raise RuntimeError('file name field not found')
            D.u32.SendMessageW(D.wintypes.HWND(field),0x000D,D.wintypes.WPARAM(1024),buf)
            if buf.value==str(path):break
        else:raise RuntimeError('file name readback differs')
        L.key(0x0d,h=h)
    await asyncio.sleep(.7)
L.Test.file=file

def titleclose(t):
    r=D.wintypes.RECT();D.u32.GetWindowRect(t.handle,ctypes.byref(r))
    L.move_screen(r.right-22,r.top+16,t.handle);L.button(True,h=t.handle);L.button(False,h=t.handle)

def native_drag(t,a,b):
    L.move_screen(*a,t.handle);L.button(True,h=t.handle)
    for k in range(1,13):L.move_screen(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12,t.handle)
    L.button(False,h=t.handle);time.sleep(.6)

def bounds(t):
    r=D.wintypes.RECT();D.u32.GetWindowRect(t.handle,ctypes.byref(r));return [r.left,r.top,r.right,r.bottom]

def resize(t,w,h):
    r=bounds(t);native_drag(t,[r[2]-3,r[3]-3],[r[0]+w-3,r[1]+h-3])

def reach(t,ident):
    for _ in range(45):
        r=t.rect(ident);x,y=t.centre(ident)
        if r['width'] and r['y']>=0 and r['bottom']<=t.js('innerHeight') and t.js('(()=>{let e='+t.q(ident)+';return e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()'):return
        # Physical wheel in the scrollable menu or panel.
        box=t.rect('colour.contextMenu' if ident.startswith('colour.contextMenu.') else 'colour')
        t.move(box['x']+box['width']/2,min(box['bottom']-20,t.js('innerHeight')-30));L.front(t.handle);D.u32.mouse_event(0x0800,0,0,ctypes.c_ulong(-120 if r['y']>100 else 120),0);time.sleep(.08)
    raise RuntimeError('physical scroll cannot reveal '+ident)

async def run(t,n):
    c=t.c;i=t.ids
    if n==1:
        base=(await hist(t,'start'))['position'];await opened(t);t.select('colourEditor.kind','gradient');await close(t,True)
        first=await get(t);await opened(t);a=t.centre('colourEditor.stop.0');drag(t,a,[a[0]+40,a[1]]);t.select('colourEditor.shape','radialGradient');await close(t,True)
        t.check('two openings two steps',(await hist(t,'two'))['position']==base+2)
        L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5);t.check('one undo only second opening',content(await get(t))==content(first))
        # Fresh solid for the independent rapid re-target case.
        await c('colour.swatch.set',{'colourId':i['Red'],'kind':'solid','rgba':'#FF0000FF'})
        green=await get(t,'Green');fade=await get(t,'Fade');base=(await hist(t,'rapidBefore'))['position']
        await opened(t);typed(t,'colourEditor.field.g',67);main(t)
        # No helper click delay between these two physical clicks.
        for name in ('Green','Fade'):
            t.move(*t.centre(t.sw(name)));L.button(True,h=t.handle);L.button(False,h=t.handle)
        await asyncio.sleep(2);editor(t);await close(t,True)
        t.rec('rapidRed',await get(t));t.check('rapid retarget one step',(await hist(t,'rapidAfter'))['position']==base+1)
        t.check('other swatches unchanged',content(await get(t,'Green'))==content(green) and content(await get(t,'Fade'))==content(fade))
        before=await get(t);base=(await hist(t,'cancelBefore'))['position'];await opened(t);typed(t,'colourEditor.field.b',91);await close(t)
        t.check('cancel no step or value',content(await get(t))==content(before) and (await hist(t,'cancelAfter'))['position']==base)
    elif n==2:
        await opened(t,'Tex');typed(t,'textureProperties.name','Draft Name');await c('colour.swatch.set',{'colourId':i['Tex'],'name':'Agent Name'});await asyncio.sleep(1)
        t.rec('conflictBody',t.js('document.body.innerText'));t.check('same field drops',t.js(t.q('textureProperties.name')+'.value')=='Agent Name' and 'dropped' in t.out['conflictBody'])
        typed(t,'textureProperties.name','Kept Draft');await c('colour.swatch.set',{'colourId':i['Green'],'rgba':'#123456FF'});await asyncio.sleep(.8)
        t.check('unrelated swatch keeps draft',t.js(t.q('textureProperties.name')+'.value')=='Kept Draft')
        t.rec('textureControls',t.tree('textureProperties'));t.click('textureProperties.replace');await t.file(L.FILES/'replacement.png')
        await c('colour.swatch.set',{'colourId':i['Tex'],'image':str(L.FILES/'night.png')});await asyncio.sleep(1)
        t.rec('imageConflictBody',t.js('document.body.innerText'));t.check('image conflict drops whole draft',t.js(t.q('textureProperties.name')+'.value')=='Agent Name' and 'dropped' in t.out['imageConflictBody'])
        await t.shot('draft',None);t.click('textureProperties.cancel')
    elif n==3:
        from PIL import Image
        before=await get(t,'Tex')
        for action in ('title','retarget','ok'):
            path=L.FILES/'gone.png';Image.new('RGBA',(30,30),(23,45,67,255)).save(path)
            await opened(t,'Tex',double=True);t.click('textureProperties.replace');await t.file(path);path.unlink()
            if action=='title':titleclose(t)
            elif action=='retarget':main(t);t.click(t.sw('Red'))
            else:t.click('textureProperties.ok')
            await asyncio.sleep(1.2)
            if action=='ok':
                t.rec(action+'Body',t.js('document.body.innerText'));t.check('OK refusal stays open',bool(D.u32.FindWindowW(None,'Colour Editor')) and 'gone.png' in t.out[action+'Body']);t.click('textureProperties.cancel')
            else:
                main(t);t.rec(action+'Body',t.js('document.body.innerText'));t.check(action+' main reason names Tex','Tex' in t.out[action+'Body'] and 'gone.png' in t.out[action+'Body'])
                if action=='retarget':editor(t);await close(t)
            t.check(action+' Tex unchanged',content(await get(t,'Tex'))==content(before))
        await opened(t,double=True);typed(t,'colourEditor.name','');typed(t,'colourEditor.field.g',82);titleclose(t);await asyncio.sleep(1);main(t)
        t.rec('nameCloseBody',t.js('document.body.innerText'));t.rec('nameCloseRed',await get(t));t.check('refused name valid value kept',(await get(t))['swatch']['name']=='Red' and (await get(t))['resolved']['rgba']=='#FF5200FF')
    elif n==4:
        import steps
        from PIL import Image
        from image_observer import Images
        steps.OUT=L.OUT;steps.FILES=L.FILES
        from steps import pixels
        observer=Images(t.page);images=[];els=[]
        layout={'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['colour'],'current':'colour','size':260}]},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
        await c('workspace.layout.set',{'layout':layout});await c('view.active.set',{'viewId':'cameraView'})
        await c('element.delete',{'elementIds':[i['el']]})
        for k in range(40):
            im=Image.new('RGBA',(4096,4096));cols=[((k*31)%256,30,200,255),(20,(k*37)%256,60,255),(200,140,(k*43)%256,255),(50,210,120,255)]
            for q,col in enumerate(cols):im.paste(col,((q%2)*2048,(q//2)*2048,(q%2+1)*2048,(q//2+1)*2048))
            path=L.FILES/('large%02d.png'%k);im.save(path)
            sw=await c('colour.swatch.create',{'paletteId':i['pal'],'name':'Large %02d'%k,'kind':'texture','value':{'image':str(path),'tile':False}})
            images.append((await c('colour.swatch.get',{'colourId':sw['colourId']}))['resolved']['image'])
            el=(await c('element.create',{'type':'drawing','name':'Texture %02d'%k}))['elementIds'][0];els.append(el)
            await c('element.drawing.create',{'elementId':el,'name':'1','exposeFrom':1,'exposeTo':24});await c('app.context.set',{'elementId':el,'frame':1})
            x=-350+(k%10)*70;y=50+(k//10)*70;rr=await c('draw.rectangle.add',{'from':{'x':x,'y':y},'to':{'x':x+60,'y':y+60},'layer':'new'});await c('colour.paint.apply',{'objectIds':rr['zoneIds'],'colourId':sw['colourId']})
            if k==35:
                for side in (256,0):
                    await c('ui.preferences.open',{'category':'display'});await asyncio.sleep(.5);t.typefield('preferences.search','bitmapPreviewMaxSize');await asyncio.sleep(.25)
                    typed(t,'pref.display.bitmapPreviewMaxSize',side);t.click('preferences.submit');await asyncio.sleep(.2)
        await c('view.zoom.set',{'viewId':'cameraView','zoom':.8});await c('view.pan.set',{'viewId':'cameraView','centre':{'x':0,'y':1.8}})
        started=time.monotonic()
        for _ in range(45):
            await asyncio.sleep(1);t.js('innerWidth');last={}
            for row in observer.result():
                if row.get('ok') and row.get('image') in images:last[row['image']]=row['maxSide']
            if len(last)==40 and min(last.values())>=1024:break
        t.rec('fortyWaitSeconds',time.monotonic()-started);t.rec('fortySettledSides',last);t.check('all forty requested at least 1024',len(last)==40 and min(last.values())>=1024)
        t.rec('finalPreference',await c('prefs.get',{'keys':['display.bitmapPreviewMaxSize']}))
        pts={f'Large{k:02}-{q}':[-350+(k%10)*70+15+(q%2)*30,50+(k//10)*70+15+(q//2)*30] for k in range(40) for q in range(4)}
        ss,_=await pixels(t,'forty',view='cameraView',points=pts);checks=[]
        for k in range(40):
            cols=[((k*31)%256,30,200),(20,(k*37)%256,60),(200,140,(k*43)%256),(50,210,120)]
            for q in range(4):
                got=ss[f'Large{k:02}-{q}']['rgb'];want=cols[[2,3,0,1][q]];checks.append({'image':k,'quarter':q,'actual':got,'expected':want,'pass':got is not None and max(abs(a-b) for a,b in zip(got,want))<=6})
        t.check('forty images all four quarters',all(r['pass'] for r in checks),checks);requests=observer.result();t.rec('requestsForty',requests);t.rec('imageIds',images)
        t.rec('lastSides',[next((r.get('maxSide') for r in reversed(requests) if r.get('image')==im),None) for im in images])
        started=time.monotonic()
        await c('element.visibility.set',{'elementIds':els[2:],'scope':'scene','visible':False})
        await asyncio.sleep(max(0,9-(time.monotonic()-started)));t.page.js('innerWidth');t.rec('hideSeconds',time.monotonic()-started);t.rec('requestsTwo',observer.result())
        ss,_=await pixels(t,'two',view='cameraView',points={k:v for k,v in pts.items() if k.startswith(('Large00-','Large01-'))});t.rec('twoSamples',ss)
    elif n==5:
        import urllib.request
        await c('window.panel.set',{'panelId':'properties','visible':True,'focus':True})
        sk=(await c('anim.skeleton.create',{'name':'Review Skeleton'}))['skeletonId'];await c('xsheet.currentCell.set',{'elementId':sk,'frame':1})
        for width in (260,160):
            main(t);await c('window.panel.set',{'panelId':'properties','visible':True,'floating':True,'geometry':{'x':120,'y':120,'width':width,'height':480}});await asyncio.sleep(2)
            at=next(p for p in json.load(urllib.request.urlopen('http://127.0.0.1:9237/json')) if p.get('type')=='page' and 'panel=properties' in p.get('url',''))
            # The legacy connection takes a websocket URL only through a port/surface selector.
            t.rec('floatTarget'+str(width),{k:at.get(k) for k in ('title','url')})
            import threading
            t.page=D.Cdp.__new__(D.Cdp)
            t.page.lock,t.page.answers,t.page.waiting,t.page.n,t.page.calls,t.page.bodies=threading.Lock(),{},{},0,[],set()
            t.page.ws=D.WebSocket(at['webSocketDebuggerUrl']);t.page.reader=threading.Thread(target=t.page._read,daemon=True);t.page.reader.start()
            t.handle=D.u32.FindWindowW(None,'Properties')
            if not t.handle:raise RuntimeError('Properties OS window not found')
            if width==260:t.click('properties.page.element')
            tabto(t,'properties.skeleton.boneColour');t.click('properties.skeleton.boneColour')
            t.rec('chooser'+str(width),t.tree('colourChooser'));t.rec('viewport'+str(width),t.js('({w:innerWidth,h:innerHeight})'))
            await t.shot('float-'+str(width),None)
            for ident in t.js('[...document.querySelectorAll("[data-tt-id^=colourChooser]")].filter(e=>e.matches("input,select,button")&&!e.disabled&&(e.type!=="radio"||e.checked)).map(e=>e.dataset.ttId)'):
                tabto(t,ident);r=t.rect(ident);t.check(str(width)+' reachable '+ident,r['x']>=0 and r['right']<=t.js('innerWidth') and r['y']>=0 and r['bottom']<=t.js('innerHeight'),r)
            tabto(t,'colourChooser.ok');t.click('colourChooser.ok');t.click('properties.skeleton.boneColour');tabto(t,'colourChooser.cancel');t.click('colourChooser.cancel')
            t.check(str(width)+' OK Cancel clicked',not t.js('!!'+t.q('colourChooser.ok')))
        main(t)
    elif n==6 or n==606:
        # Each case has a new isolated user directory, hence no remembered editor place.
        if n==606:
            t.click(t.sw('Red'));r=bounds(t);native_drag(t,[r[0]+300,r[1]+14],[D.u32.GetSystemMetrics(0)-400,D.u32.GetSystemMetrics(1)-240])
        mainbounds=bounds(t)
        if n==606:
            L.key(0x0d,h=t.handle);await asyncio.sleep(3);t.edpage=D.Cdp(D.CDP_PORT,surface='colourEditor');editor(t)
        else:await opened(t)
        r=bounds(t);t.rec('mainBounds',mainbounds);t.rec('editorBounds',r);t.rec('screen',[D.u32.GetSystemMetrics(0),D.u32.GetSystemMetrics(1)])
        t.check('first editor wholly on screen',r[0]>=0 and r[1]>=0 and r[2]<=D.u32.GetSystemMetrics(0) and r[3]<=D.u32.GetSystemMetrics(1))
        await t.shot('first-place',None)
        if n==606:
            from PIL import ImageGrab
            at=D.wintypes.POINT();D.u32.ClientToScreen(t.handle,ctypes.byref(at));t.rec('clientScreenOrigin',[at.x,at.y]);t.rec('cancelClientRect',t.rect('colourEditor.cancel'))
            ImageGrab.grab(bbox=(max(0,r[0]-15),max(0,r[1]-15),min(D.u32.GetSystemMetrics(0),r[2]),min(D.u32.GetSystemMetrics(1),r[3]))).save(L.OUT/'step606-native.png')
            L.key(0x73,0x12,h=t.handle);await asyncio.sleep(.7);main(t)
        else:await close(t)
    elif n in (7,707):
        await c('draw.selection.set',{'by':'ids','ids':[],'mode':'replace'})
        await c('element.delete',{'elementIds':[i['el']]})
        for sw in (await c('colour.swatch.list',{'paletteId':i['pal']}))['swatches']:await c('colour.swatch.delete',{'colourId':sw['colourId']})
        saved=L.FILES/'empty.animpkg';await c('project.saveAs',{'path':str(saved),'onExists':'overwrite'})
        async def reset(state):
            main(t);L.key(0x1b,h=t.handle)
            if (await c('app.state.get',{})).get('project'):
                await c('project.saveAs',{'path':str(L.FILES/'scratch.animpkg'),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'fail'})
            if state=='empty':await c('project.open',{'path':str(saved),'onUnsaved':'fail'})
            await asyncio.sleep(.35)
            if t.js('!!'+t.q('start.name')):t.click('start.name');L.key(0x1b,h=t.handle)
        for state in (('empty',) if n==7 else ('no-palette',)):
            await reset(state)
            await asyncio.sleep(.6);t.rec(state+'Current',await c('colour.current.get',{}) if state=='empty' else None);t.rec(state+'Controls',t.tree('colour'))
            ids=t.js('[...document.querySelectorAll("[data-tt-id^=colour]")].filter(e=>e.matches("button,select,input")).map(e=>e.dataset.ttId)')
            for ident in ids:
                if ident=='colour.menuButton':continue
                await reset(state)
                t.move(*t.centre(ident));await asyncio.sleep(.2);t.click(ident);await asyncio.sleep(.3)
                if t.js('!!'+t.q('message.ok')):t.rec(state+ident+'Message',t.tree('message'));t.click('message.ok')
                if D.u32.GetForegroundWindow()!=t.handle:await t.file()
                if D.u32.FindWindowW(None,'Colour Editor'):editor(t);t.click('textureProperties.cancel' if t.js('!!'+t.q('textureProperties.cancel')) else 'colourEditor.cancel');main(t)
                L.key(0x1b,h=t.handle)
            await reset(state);t.menu();items=[r['id'] for r in t.tree('colour.contextMenu.') if r['rect']['width'] and r['rect']['height']]
            L.key(0x1b,h=t.handle)
            for ident in items:
                await reset(state);t.menu();reach(t,ident);t.move(*t.centre(ident));await asyncio.sleep(.2);t.rec(state+ident,t.js('(()=>{let e='+t.q(ident)+';return {disabled:e.disabled,title:e.title,aria:e.getAttribute("aria-disabled")}})()'));t.click(ident);await asyncio.sleep(.3)
                if D.u32.GetForegroundWindow()!=t.handle:await t.file()
                t.rec(state+ident+'After',t.js('document.body.innerText.slice(-650)'))
                L.key(0x1b,h=t.handle)
            await t.shot(state,'colour')
    elif n==8:
        for name in ('Red','Tex'):
            await opened(t,name);prefix='textureProperties' if name=='Tex' else 'colourEditor'
            if name=='Tex':resize(t,376,639)
            for size in ('first','least'):
                if size=='least':resize(t,180,180)
                tabto(t,prefix+'.name');typed(t,prefix+'.name','');tabto(t,prefix+'.ok');t.click(prefix+'.ok');await asyncio.sleep(.5)
                t.rec(name+size+'Body',t.js('document.body.innerText'));t.rec(name+size+'Controls',t.tree(prefix))
                for action in ('ok','cancel'):
                    r=t.rect(prefix+'.'+action);t.check(name+size+' '+action+' visible',r['x']>=0 and r['right']<=t.js('innerWidth') and r['y']>=0 and r['bottom']<=t.js('innerHeight'),r)
                await t.shot(name+'-'+size,None)
                for ident in t.js('[...document.querySelectorAll("input,select,button")].filter(e=>e.dataset.ttId&&!e.disabled&&(e.type!=="radio"||e.checked)).map(e=>e.dataset.ttId)'):
                    tabto(t,ident);r=t.rect(ident);t.check(name+size+' reachable '+ident,r['y']>=0 and r['bottom']<=t.js('innerHeight'),r)
            tabto(t,prefix+'.cancel');t.click(prefix+'.cancel');await asyncio.sleep(.6);main(t)
    elif n==9:
        import steps
        steps.OUT=L.OUT;steps.FILES=L.FILES
        from steps import layout,pixels,expected,held_case,native_menu
        await layout(t);t.select('colour.style',i['night'])
        for view in ('drawingView','cameraView'):
            ss,_=await pixels(t,'night',view);await expected(t,ss,i['night'])
        t.select('colour.style',i['day']);await held_case(t,'Tex',2,'texture')
        await c('ui.preferences.open',{'category':'drawingAids'});await asyncio.sleep(.6);t.click('pref.drawing.onionSkin.previousColour.chooser');typed(t,'colourChooser.field.r',17);t.click('colourChooser.ok');t.click('preferences.cancel')
        await c('draw.selection.set',{'by':'ids','ids':[],'mode':'replace'});t.click(t.sw('Red'))
        before=await get(t);base=(await hist(t,'tintBefore'))['position'];t.menu('tintBlend');typed(t,'colour.tintBlend.colour.field.b',255);t.click('colour.tintBlend.submit');await asyncio.sleep(.6)
        t.check('tint OK one step',(await hist(t,'tintAfter'))['position']==base+1);L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.6);t.check('tint undo restores',content(await get(t))==content(before))
        await opened(t);typed(t,'colourEditor.field.g',63);main(t);titleclose(t);await asyncio.sleep(.8)
        t.rec('closeQuestion',t.tree('message'));t.rec('closeRed',await get(t));t.check('close asks after commit',bool(t.tree('message')) and (await get(t))['resolved']['rgba']=='#FF3F00FF');t.click('message.cancel')
    else:raise RuntimeError('case not implemented')
L.run=run
asyncio.run(L.main(int(sys.argv[1])))
