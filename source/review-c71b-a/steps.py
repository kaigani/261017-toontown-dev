import asyncio, json, time, ctypes
from review_live import key, text, front, button, D, OUT, FILES

async def run_step(t,n):
    c=t.c;i=t.ids
    async def state(label,compare=False):return await t.state(label,compare)
    async def current(name):await c('colour.current.set',{'colourId':i[name]});await asyncio.sleep(.5)
    async def history():return (await c('edit.history.get',{'limit':50}))['position']
    async def undo():key(0x5a,0x11);await asyncio.sleep(.7)
    async def redo():key(0x59,0x11);await asyncio.sleep(.7)
    async def drawing(label):t.rec(label,await c('draw.drawing.get',{'drawingId':i['drawing']}))
    await state('initial')
    if n==1:
        t.rec('parts',t.tree());t.rec('contextItems',t.menu());await t.shot('parts-and-menu');key(0x1b)
        t.check('four direct controls',all(any(r['id']=='colour.'+s for r in t.tree()) for s in ('editColour','addColour','deleteColour','showNames')))
    elif n==2:
        await t.shot('chips');t.rec('chips',t.js('[...document.querySelectorAll(".colour-panel .swatch")].map(e=>({name:e.dataset.ttLabel,chip:e.querySelector(".chip").getBoundingClientRect().toJSON(),background:getComputedStyle(e.querySelector(".chip")).background}))'))
    elif n==3:
        t.click('colour.showNames');t.rec('hidden',t.tree())
        for x in range(18):await c('colour.swatch.create',{'paletteId':i['pal'],'name':'Wrap '+str(x),'kind':'solid'})
        await asyncio.sleep(.8);t.move(*t.centre(t.sw('Green')));await asyncio.sleep(1.2);await t.shot('grid-tooltip',native=True);t.rec('grid',t.tree())
        await c('project.saveAs',{'path':str(FILES/'names.animpkg'),'onExists':'overwrite'})
        t.rec('persistProject',str(FILES/'names.animpkg'))
        t.check('hidden checked false',next(r for r in t.tree() if r['id']=='colour.showNames')['pressed']=='false')
        # A separate relaunch mode below reads this same saved project with this launch's user directory.
    elif n==4:
        h=await history();t.click(t.sw('Green'));s=await state('clicked')
        t.check('Green current',s['current']['colourId']==i['Green']);t.check('no undo step',s['history']['position']==h)
        t.check('only Green marked',[r['id'] for r in s['panel'] if r.get('selected')=='true']==[t.sw('Green')])
    elif n in (5,6):
        if n==6:
            h=await history();t.click(t.sw('Green'),double=True);await t.editor_close();t.check('unchanged editor adds no step',await history()==h)
        await t.canvas_click(-110,0);t.rec('realSelection',await c('draw.selection.get',{}));h=await history();await drawing('drawingBefore')
        t.click(t.sw('Blue'),double=n==6)
        if n==6:await t.editor_close()
        await drawing('drawingAfter');s=await state('recoloured');t.rec('undoStepsMade',s['history']['position']-h);t.check('one Set Colour step',s['history']['position']==h+1)
        await undo();await drawing('drawingUndo');await state('undo')
    elif n==7:
        h=await history();t.drag(t.centre(t.sw('Red')),t.centre(t.sw('Blue')));s=await state('Red after Blue',True)
        t.check('order after first move',[s['name'] for s in s['swatches']['swatches']]==['Green','Blue','Red','Glass','Fade']);t.check('one move undo',await history()==h+1)
        t.drag(t.centre(t.sw('Fade')),t.centre(t.sw('Green')));await state('Fade first',True)
        h=await history();before=await c('colour.swatch.list',{'paletteId':i['pal']});r=t.rect('colour.swatches');t.drag(t.centre(t.sw('Green')),[r['x']-60,r['y']+r['height']/2]);after=await c('colour.swatch.list',{'paletteId':i['pal']})
        t.check('outside cancels',before==after and await history()==h);await state('outside release',True)
        t.click('colour.showNames');t.drag(t.centre(t.sw('Glass')),t.centre(t.sw('Fade')));await state('grid move',True)
    elif n==8:
        t.click(t.sw('Red'));key(0x28);s=await state('Down one');t.check('Down Green',s['current']['colourId']==i['Green'])
        key(0x28);s=await state('Down two');t.check('Down Blue',s['current']['colourId']==i['Blue']);key(0x0d);await t.editor_close()
        # Closing an editor can return focus elsewhere. Restore list focus by an actual click on current Blue.
        t.click(t.sw('Blue'));h=await history();key(0x2e);s=await state('Delete');t.rec('deleteDiagnosis',{'foreground':int(front()),'focus':t.js('({id:document.activeElement.dataset.ttId,tag:document.activeElement.tagName})'),'menus':t.js('document.querySelectorAll("[role=menu],[role=dialog],[role=alertdialog]").length')})
        t.check('Delete removes Blue and moves to Glass',i['Blue'] not in [s['colourId'] for s in s['swatches']['swatches']] and s['current']['colourId']==i['Glass']);t.check('Delete makes step',await history()==h+1)
    elif n==9:
        h=await history();t.select('colour.palette',i['pal2']);s=await state('second');t.check('second first swatch current',s['current']['colourId']==i['second'])
        t.select('colour.palette',i['pal']);s=await state('first');t.check('first swatch Red current',s['current']['colourId']==i['Red']);t.check('no undo',await history()==h)
    elif n==10:
        h=await history();t.select('colour.style',i['night']);s=await state('Night');await t.shot('Night',None);t.check('one Style Change',await history()==h+1)
        t.rec('canvasNight',t.js(t.q('drawingView.canvas')+'.getAttribute("data-tt-value")'))
        await undo();await state('Day undo with selector focus')
        if await history()==h+1:
            t.rec('undoDiagnosis',{'focus':t.js('({id:document.activeElement.dataset.ttId,tag:document.activeElement.tagName})'),'foreground':int(front()),'dialogs':t.js('document.querySelectorAll("[role=menu],[role=dialog],[role=alertdialog]").length')})
            t.click(t.sw('Red'));await undo()
        await state('Day undo');await t.shot('Day',None)
        # Trigger a normal view change only after preserving the stale Night frame.
        t.select('colour.style',i['night']);await c('view.zoom.set',{'viewId':'drawingView','zoom':1.1});await asyncio.sleep(.8);await t.shot('Night-forced-redraw',None)
    elif n==11:
        t.menu('newPalette');t.rec('prefill',t.js(t.q('colour.newPalette.value')+'.value'));await t.shot('prefill',None)
        for label,value in [('empty',''),('taken','Rev Second')]:
            t.typefield('colour.newPalette.value',value);t.click('colour.newPalette.submit');t.rec(label,t.tree('colour.newPalette'));await t.shot(label,None)
            t.check(label+' prompt remains',t.js('!!'+t.q('colour.newPalette')))
        t.typefield('colour.newPalette.value','Rev Third');t.click('colour.newPalette.submit');await state('created')
    elif n==12:
        t.menu('renamePalette');t.rec('selectedText',t.js('(()=>{let e='+t.q('colour.renamePalette.value')+';return {value:e.value,start:e.selectionStart,end:e.selectionEnd}})()'))
        text('X');t.rec('afterLetter',t.js(t.q('colour.renamePalette.value')+'.value'));t.check('one letter replaces',t.js(t.q('colour.renamePalette.value')+'.value')=='X')
        t.typefield('colour.renamePalette.value','Rev Renamed');t.click('colour.renamePalette.submit');await state('renamed');t.menu('duplicatePalette');await state('duplicated')
    elif n==13:
        t.menu('deletePalette');t.rec('question',t.tree('message'));t.rec('default',t.js('document.activeElement.dataset.ttId'));await t.shot('question',None);key(0x1b);s=await state('Escape');t.check('Escape kept palette',i['pal'] in [p['id'] for p in s['palettes']['palettes']])
        h=await history();t.menu('deletePalette');t.click('message.delete');await state('removed');await t.shot('removed',None);t.check('one Remove Palette',await history()==h+1);await undo();await state('restored')
    elif n==14:
        for p in (await c('colour.palette.list',{}))['palettes']:
            if p['id']!=i['pal']:
                t.select('colour.palette',p['id']);t.menu('deletePalette');t.click('message.delete')
        items=t.menu();row=next(r for r in items if r['id']=='colour.contextMenu.deletePalette');t.rec('lastDelete',row);t.move(*t.centre(row['id']));await asyncio.sleep(1.2);await t.shot('last-disabled',native=True);t.check('disabled visible reason',(row['disabled'] or row['ariaDisabled']=='true') and bool(row['title']));key(0x1b)
    elif n==15:
        t.menu('duplicateStyle');await state('duplicated style');t.menu('renameStyle');t.typefield('colour.renameStyle.value','Day');t.click('colour.renameStyle.submit');t.rec('taken',t.tree('colour.renameStyle'));t.click('colour.renameStyle.cancel')
        t.menu('deleteStyle');await state('deleted no question');t.select('colour.style',i['night']);t.menu('deleteStyle');await state('one style');items=t.menu();row=next(r for r in items if r['id']=='colour.contextMenu.deleteStyle');t.rec('disabledDelete',row);t.move(*t.centre(row['id']));await asyncio.sleep(1.2);await t.shot('last-style',native=True);key(0x1b)
    elif n==16:
        for name in ('Green','Fade'):
            await current(name);t.click('colour.addColour');await state('add after '+name)
    elif n==17:
        h=await history();t.click('colour.deleteColour');s=await state('deleted');await drawing('drawingAfter');await t.shot('red retained',None);t.check('one Remove Colour',await history()==h+1);t.check('next Green',s['current']['colourId']==i['Green']);await undo();await state('restored')
    elif n==18:
        from PIL import Image
        image=Image.new('RGBA',(16,16),(200,60,40,255))
        for x in range(8):
            for y in range(16):image.putpixel((x,y),(20,180,220,255))
        image.save(FILES/'cloth.png');(FILES/'bad.png').write_text('not an image\n',encoding='utf-8',newline='\n')
        h=await history();t.click('colour.addTexture');await t.file();t.check('cancel unchanged',await history()==h)
        t.click('colour.addTexture');await t.file(FILES/'cloth.png');await state('texture');await t.shot('texture')
        t.click('colour.addTexture');await asyncio.sleep(1.6)
        t.rec('nativeFolder',t.js('localStorage.getItem("tt.colour.textureFolder")'))
        # Read the native dialog's accessibility names for its actual folder, without input.
        import subprocess
        folder=subprocess.run(['powershell.exe','-NoProfile','-Command','Add-Type -AssemblyName UIAutomationClient; $h=[IntPtr]'+str(int(t.native()))+'; $r=[System.Windows.Automation.AutomationElement]::FromHandle($h); $r.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object {$_.Current.Name}'],capture_output=True,text=True)
        t.rec('nativeDialogLocation',[s for s in folder.stdout.splitlines() if str(FILES) in s or 'Address:' in s]);await t.file(FILES/'bad.png');await state('bad image');await t.shot('refusal',None);t.rec('refusal',t.tree('message'));t.click('message.ok')
    elif n==19:
        h=await history();t.menu('exportPalette');t.rec('chooser',t.tree('colour.export'));await t.shot('chooser',None)
        t.click('colour.export.none');t.rec('clear',t.tree('colour.export'));t.check('none disables OK',t.js(t.q('colour.export.submit')+'.disabled'))
        t.click('colour.export.all');t.click('colour.export.submit');await t.file(FILES/'exported');t.check('extension appended',(FILES/'exported.animpal').exists());t.check('no undo',await history()==h)
    elif n==20:
        h=await history();t.menu('importPalette');await t.file(FILES/'exported.animpal');s=await state('imported');t.check('one Import Palette',await history()==h+1);await undo();await state('undone')
        (FILES/'bad.animpal').write_text('invalid palette\n',encoding='utf-8',newline='\n');h=await history();t.menu('importPalette');await t.file(FILES/'bad.animpal')
        t.rec('refusalBeforeReads',t.js('document.body.innerText'));t.rec('refusal',t.tree('message'));await t.shot('refused-before-reads',None)
        await state('refused');t.check('invalid no undo',await history()==h)
        if t.js('!!'+t.q('message.ok')):t.click('message.ok')
        else:t.rec('refusalDiagnosis',{'foreground':int(front()),'dialogs':t.js('[...document.querySelectorAll("[role=dialog],[role=alertdialog]")].map(e=>e.textContent)'),'status':t.tree('status.')})
    elif n==21:
        t.click(t.sw('Green'),right=True);a=t.tree('colour.contextMenu.');t.rec('rightMenu',a);key(0x1b);b=t.menu();t.rec('buttonMenu',b);t.check('same menu items',[r['id'] for r in a]==[r['id'] for r in b]);await t.shot('menu');key(0x1b)
        required=('newPalette','duplicatePalette','renamePalette','deletePalette','duplicateStyle','renameStyle','deleteStyle','tintOffset','tintBlend','editColour','addColour','deleteColour','addTexture','importPalette','exportPalette','showNames')
        t.rec('requiredItems',{s:any(r['id']=='colour.contextMenu.'+s for r in a) for s in required});t.check('all required items',all(t.out['requiredItems'].values()))
    elif n==22:
        changes=[('edit Green','colour.swatch.set',{'colourId':i['Green'],'values':{i['day']:{'rgba':'#40A060FF'}}}),('rename Blue','colour.swatch.set',{'colourId':i['Blue'],'name':'Azure'}),('move Glass first','colour.swatch.move',{'colourId':i['Glass'],'index':0}),('add','colour.swatch.create',{'paletteId':i['pal'],'name':'Live added','kind':'solid'}),('delete','colour.swatch.delete',{'colourId':i['Red']}),('palette add','colour.palette.create',{'name':'Live palette','makeCurrent':False}),('palette rename','colour.palette.rename',{'paletteId':i['pal'],'name':'Live Colours'}),('set Fade','colour.current.set',{'colourId':i['Fade']})]
        for label,cmd,p in changes:await c(cmd,p);await state(label,True)
    elif n==23:
        for label in ('add','move','style','rename'):
            if label=='add':t.click('colour.addColour')
            elif label=='move':t.drag(t.centre(t.sw('Glass')),t.centre(t.sw('Red')))
            elif label=='style':t.select('colour.style',i['night'])
            else:t.menu('renamePalette');t.typefield('colour.renamePalette.value','Undo Palette');t.click('colour.renamePalette.submit')
            await state(label+' made',True)
            if label=='style':
                cur=await c('colour.current.get',{});t.click('colour.swatch.'+cur['colourId'])
            await undo();await state(label+' undo',True);await redo();await state(label+' redo',True)
    elif n==24:
        t.rec('tintBefore',await c('colour.swatch.list',{'paletteId':i['pal']}));await c('colour.tintOffset.apply',{'paletteId':i['pal'],'styleId':i['day'],'mode':'rgb','red':100,'green':0,'blue':0});await state('tint',True)
        await c('colour.palette.import',{'path':str(FILES/'exported.animpal'),'onIdConflict':'copy'});await state('import')
        await c('colour.paint.apply',{'objectIds':[i['RedZone']],'colourId':i['second']});await c('colour.palette.select',{'paletteId':i['pal']});await c('tool.active.set',{'toolId':'dropper'});await t.canvas_click(-110,0);s=await state('dropper',True);t.check('dropper switched palette',s['current']['paletteId']==i['pal2'] and s['current']['colourId']==i['second'])
    elif n==25:
        await c('project.saveAs',{'path':str(FILES/'closed.animpkg'),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'fail'});await asyncio.sleep(1)
        t.rec('startScreenCovered',t.js('!!'+t.q('startScreen')))
        if t.out['startScreenCovered']:t.click('start.name');key(0x1b);await asyncio.sleep(.5)
        t.rec('noProject',t.tree());t.click('colour.addColour');t.rec('afterClick',t.tree());t.rec('body',t.js('document.body.innerText'));t.menu();t.rec('menu',t.tree('colour.contextMenu.'));await t.shot('disabled');key(0x1b)
        for id in ('colour.palette','colour.style','colour.addColour'):
            t.move(*t.centre(id));await asyncio.sleep(1.2);await t.shot('hover-'+id.split('.')[-1],native=True)
        t.rec('messages',t.tree('message'));t.check('disabled Add Colour click unchanged',t.out['noProject']==t.out['afterClick']);return
    elif n==26:
        for name in ('Green','Glass'):
            t.move(*t.centre(t.sw(name)));await asyncio.sleep(1.3);t.rec(name+'Usage',t.js(t.q('colour.usage')+'.textContent'));await t.shot(name+'-usage')
        t.rec('expected',{'Green':{'uses':1,'drawings':1},'Glass':{'uses':0,'drawings':0}})
    elif n==27:
        await c('window.panel.set',{'panelId':'colour','visible':True,'floating':True,'focus':True});await asyncio.sleep(2)
        t.rec('floatLayout',await c('workspace.get',{}))
        import urllib.request,threading
        pages=json.load(urllib.request.urlopen('http://127.0.0.1:9237/json'));page=next(p for p in pages if 'panel=colour' in p.get('url',''))
        fp=D.Cdp.__new__(D.Cdp);fp.lock=threading.Lock();fp.answers={};fp.waiting={};fp.n=0;fp.calls=[];fp.bodies=set();fp.ws=D.WebSocket(page['webSocketDebuggerUrl']);fp.reader=threading.Thread(target=fp._read,daemon=True);fp.reader.start()
        main=t.page;t.page=fp;t.handle=D.u32.GetForegroundWindow();t.rec('floating',t.tree());t.click(t.sw('Green'));t.rec('floatingCurrent',await c('colour.current.get',{}));await t.shot('floating')
        t.check('floating click Green',(await c('colour.current.get',{}))['colourId']==i['Green'])
        await c('window.panel.set',{'panelId':'colour','visible':True,'floating':False,'focus':True});await asyncio.sleep(1);t.page=main;t.handle=None;await state('docked',True);await t.shot('docked')
    await state('final')
