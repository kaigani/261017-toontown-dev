import asyncio
from run import L, shot, position, reach

async def editor(t):
    await t.c('sound.editor.open',{'elementId':t.ids['Dialogue'],'placementId':t.ids['p']})
    await t.c('window.panel.set',{'panelId':'soundEditor','visible':True,'floating':False,'focus':True})
    layout={'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['soundEditor'],'current':'soundEditor','size':600}],'bottom':[{'tabs':['timeline'],'current':'timeline','size':220}]},'floating':[],'toolPalettes':[{'id':'soundTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':['playStop']},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
    await t.c('workspace.layout.set',{'layout':layout})
    await asyncio.sleep(1)

async def run(t,n):
    c=t.c
    if n==4:
        t.click('properties.page.element')
        t.rec('properties',t.tree('properties.sound'))
        t.rec('palette',t.tree('soundTools'))
        for ident,key in [('soundTools.playback','playback'),('soundTools.scrubbing','scrubbing')]:
            before=await c('sound.settings.get',{})
            t.click(ident)
            after=await c('sound.settings.get',{})
            t.check(ident+' toggles',before[key]!=after[key],after)
        await shot(t,'properties-palette')
        t.rec('remaining','All menu mirrors and agent-to-menu changes not exercised.')
    elif n in (8,12,112):
        await editor(t)
        t.rec('controls',t.tree('soundEditor'))
        await shot(t,'editor-default')
        if n==8:
            for ident in ('next','last','first','previous','loop','streamed','scrubbing'):
                target='soundEditor.'+ident
                if t.js('!!'+t.q(target)):
                    reach(t,target);t.click(target)
                    t.rec('after-'+ident,await c('sound.editor.state.get',{}))
            reach(t,'soundEditor.startFrame');t.typefield('soundEditor.startFrame','4');L.key(0x0d,h=t.handle)
            await asyncio.sleep(.4)
            t.rec('edited',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
            reach(t,'soundEditor.cancel');t.click('soundEditor.cancel')
            t.check('Cancel asks',t.js('!!'+t.q('soundEditor.discard')))
            await shot(t,'discard-question')
            L.key(0x0d,h=t.handle)
            t.check('Enter keeps editing',(await c('sound.editor.state.get',{})).get('open'))
            reach(t,'soundEditor.ok');before=await position(t);t.click('soundEditor.ok')
            t.check('OK one history step',await position(t)==before+1)
        else:
            layout={'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['soundEditor','properties'],'current':'soundEditor','size':160}]},'floating':[],'toolPalettes':[{'id':'soundTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':['playStop']},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
            await c('workspace.layout.set',{'layout':layout});await asyncio.sleep(.6)
            t.rec('narrowControls',t.tree('soundEditor'))
            await shot(t,'editor-narrow')
            t.rec('remaining','Properties and palette at 160 px, and 150 percent matrix not fully exercised.')
    elif n==9:
        await editor(t)
        await c('sound.placement.move',{'placementId':t.ids['p'],'startFrame':4,'onOverlap':'clamp'})
        await c('app.context.set',{'elementId':t.ids['Music'],'frame':1})
        await asyncio.sleep(.6)
        t.rec('palette',t.tree('soundTools'))
        t.click('soundTools.edit')
        t.rec('dialog',t.js('[...document.querySelectorAll("[role=dialog]")].map(e=>({text:e.textContent,html:e.outerHTML.slice(0,16000)}))'))
        await shot(t,'switch-question')
        L.key(0x0d,h=t.handle)
        state=await c('sound.editor.state.get',{})
        t.check('default cancels switch',state.get('elementId')==t.ids['Dialogue'] and state.get('dirty'),state)
    elif n==1:
        from run import file_path,ROOT
        for target in ('soundTools.import','properties.sound.import','soundEditor.import'):
            if target.startswith('properties'):
                await c('app.context.set',{'elementId':t.ids['Dialogue'],'frame':1})
                t.click('properties.page.element')
            if target.startswith('soundEditor'):await editor(t)
            reach(t,target);before=await position(t);t.click(target)
            await file_path(t,ROOT/'tests/fixtures/audio/cc0-hesternal.mp3')
            await asyncio.sleep(1)
            t.rec(target,{'historyBefore':before,'historyAfter':await position(t),'selection':await c('cell.selection.get',{})})
            await shot(t,target.replace('.','-'))
        t.rec('remaining','Main menu, row menu, sheet import, filter readback, progress cancel, D1 and invalid-file messages not exercised.')
    elif n in (2,102):
        await c('timeline.view.set',{'zoomLevel':6,'firstFrame':1})
        await asyncio.sleep(.7)
        row=t.rect('timeline.row.'+t.ids['Dialogue']);tracks=t.rect('timeline.tracks')
        x=tracks['x']+40;y=row['y']+row['height']/2
        t.move(x,y);L.button(True);L.button(False);await asyncio.sleep(.4)
        t.rec('selection',await c('cell.selection.get',{}))
        if n==102:
            t.rec('beforeDelete',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
            L.key(0x2e,h=t.handle);await asyncio.sleep(.7)
            t.rec('afterDeleteSelection',await c('cell.selection.get',{}))
            t.rec('afterDeleteApp',await c('app.state.get',{}))
            await shot(t,'direct-delete')
            t.rec('afterDelete',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
            return
        t.drag((x,y),(x+48,y))
        t.rec('moved',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
        L.key(0x5a,0x11,h=t.handle);await asyncio.sleep(.5)
        t.rec('undo',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
        t.rec('selectionAfterUndo',await c('cell.selection.get',{}))
        await shot(t,'timeline')
        L.key(0x2e,h=t.handle);await asyncio.sleep(.5)
        t.rec('delete',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
    elif n in (3,7):
        await c('window.panel.set',{'panelId':'xsheet','visible':True,'floating':False,'focus':True})
        await asyncio.sleep(1)
        h=t.rect('xsheet.header.'+t.ids['Dialogue']);g=t.rect('xsheet.grid')
        from run import D
        y=g['y']+D.XS_LAYOUT['rowHeight']*1.5;x=h['x']+min(20,h['width']/2)
        t.move(x,y);L.button(True,True);L.button(False,True);await asyncio.sleep(.6)
        t.rec('menu',t.tree('xsheet.cellMenu'))
        await shot(t,'sheet-menu')
        if n==7:
            target='xsheet.cellMenu.xsheet.cell.play';reach(t,target)
            t.rec('playReference',t.js('({command:'+t.q(target)+'.dataset.ttCommand,params:'+t.q(target)+'.dataset.ttParams})'))
            t.rec('placements',await c('sound.placement.list',{'elementId':t.ids['Dialogue']}))
            t.click(target)
            await asyncio.sleep(.3)
            t.rec('playing',await c('sound.settings.get',{}))
            t.rec('startHeard',t.js('window.__TAURI_INTERNALS__.invoke("timing_sync",{op:"heard"})'))
            await asyncio.sleep(1.3)
            t.rec('afterFirstPlacement',t.js('window.__TAURI_INTERNALS__.invoke("timing_sync",{op:"heard"})'))
            await asyncio.sleep(.65)
            t.rec('duringSecondPlacement',t.js('window.__TAURI_INTERNALS__.invoke("timing_sync",{op:"heard"})'))
            L.key(0x1b,h=t.handle)
            t.rec('stopped',await c('sound.settings.get',{}))
    elif n==6:
        await c('sound.scrubbing.set',{'enabled':True})
        heard=[]
        for f in (2,12,52):
            await c('app.context.set',{'elementId':t.ids['Dialogue'],'frame':f})
            await asyncio.sleep(.2)
            heard.append(t.js('window.__TAURI_INTERNALS__.invoke("timing_sync",{op:"heard"})'))
        t.rec('agentScrubs',heard)
        await c('sound.playback.set',{'enabled':False})
        await c('app.context.set',{'frame':13})
        await asyncio.sleep(.2)
        t.rec('off',t.js('window.__TAURI_INTERNALS__.invoke("timing_sync",{op:"heard"})'))
        await shot(t,'scrub-state')
    elif n==5:
        await c('playback.range.set',{'start':1,'end':96})
        await c('playback.loop.set',{'enabled':True})
        await c('playback.start',{'fromFrame':1})
        samples=[]
        for _ in range(240):
            samples.append(t.js('window.__TAURI_INTERNALS__.invoke("timing_sync",{op:"heard"})'))
            await asyncio.sleep(.25)
        await c('playback.stop',{})
        t.rec('deviceSamples',samples)
        await shot(t,'after-loop')
    elif n==10:
        await c('sound.playback.set',{'enabled':False})
        await c('playback.start',{'fromFrame':1})
        await asyncio.sleep(.5)
        t.rec('status',t.tree('status'))
        await shot(t,'silent-notice')
        await c('playback.stop',{})
    elif n==11:
        before=await c('sound.placement.list',{'elementId':t.ids['Dialogue']})
        from run import RUNTIME
        await c('project.save',{})
        await c('project.open',{'path':str(RUNTIME/'baseline.animpkg'),'onUnsaved':'discard'})
        after=await c('sound.placement.list',{'elementId':t.ids['Dialogue']})
        t.check('placement save/reopen equality',before==after)
        await shot(t,'reopened')
    else:
        t.rec('remaining','Required real-input paths and diagnostics not yet implemented in this harness; no pass claimed.')
        await shot(t,'baseline')
