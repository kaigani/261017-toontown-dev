import asyncio
from review_live import key
from helpers import tabto

async def run(t):
    from steps import native_menu
    c=t.c;i=t.ids
    async def case(label,chip,dialog=None,other=None):
        if other:t.typefield(other,'#123456FF')
        tabto(t,chip);t.click(chip);t.rec(label+'Chooser',t.tree('colourChooser'));await t.shot(label,None)
        r=t.rect('colourChooser');t.check(label+' chooser wholly visible',r['x']>=0 and r['y']>=0 and r['right']<=t.js('innerWidth') and r['bottom']<=t.js('innerHeight'),r)
        t.click('colourChooser.ok');t.click(chip);t.click('colourChooser.cancel');t.click(chip);key(0x1b,h=t.handle)
        if dialog:t.check(label+' Escape keeps dialog',t.js('!!'+t.q(dialog)))
        if other:t.check(label+' keeps other typed text',t.js(t.q(other)+'.value')=='#123456FF')
    for percent in (100,150):
        await c('workspace.layout.set',{'layout':{'centralPanel':'drawingView','corners':'sides','docks':{'right':[{'tabs':['colour'],'current':'colour','size':260}],'bottom':[{'tabs':['timeline'],'current':'timeline','size':200}]},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]},'fullScreen':{'centralPanel':'drawingView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}})
        t.page.call('Runtime.evaluate',{'expression':'window.__TAURI_INTERNALS__.invoke("layout_check_view", {zoom:'+str(percent/100)+'})','awaitPromise':True,'returnByValue':True});await asyncio.sleep(.5)
        await c('ui.preferences.open',{'category':'drawingAids'});await asyncio.sleep(.5)
        await case('preferences-top-'+str(percent),'pref.drawing.onionSkin.previousColour.chooser','preferences','pref.drawing.onionSkin.nextColour')
        await case('preferences-bottom-'+str(percent),'pref.drawing.onionSkin.nextColour.chooser','preferences','pref.drawing.onionSkin.previousColour');t.click('preferences.cancel')
        await c('app.context.set',{'elementId':i['el'],'frame':1});await c('element.select',{'elementIds':[i['el']]});native_menu(t,['Element','Element Colours']);await asyncio.sleep(.5);await case('element-'+str(percent),'timelineColours.marker.chooser','timelineColours','timelineColours.background');t.click('timelineColours.cancel')
        await c('window.panel.set',{'panelId':'timeline','visible':True,'focus':True});await asyncio.sleep(.6);tabto(t,'timeline.row.'+i['el']+'.visible');t.click('timeline.row.'+i['el'],right=True)
        ident='timeline.rowMenu.timeline.row.markerColour'
        for _ in range(100):
            if t.js('document.activeElement.dataset.ttId')==ident:break
            key(0x28,h=t.handle)
        t.click(ident);await asyncio.sleep(.4);await case('marker-'+str(percent),'timelineMarkerColour.chooser','timelineMarkerColour');t.click('timelineMarkerColour.cancel')
        await c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});sk=(await c('anim.skeleton.create',{'name':'Skeleton '+str(percent)}))['skeletonId'];await c('xsheet.currentCell.set',{'elementId':sk,'frame':1});await asyncio.sleep(.6);t.click('properties.page.element');await asyncio.sleep(.4);await case('properties-'+str(percent),'properties.skeleton.boneColour')
    t.page.call('Runtime.evaluate',{'expression':'window.__TAURI_INTERNALS__.invoke("layout_check_view", {zoom:1})','awaitPromise':True,'returnByValue':True})
