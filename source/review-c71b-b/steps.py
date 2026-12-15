import asyncio, ctypes, json, time
from review_live import D, Test, key, text, front, button, OUT, FILES

def main(t):
    if not hasattr(t,'mainpage'):t.mainpage=t.page
    t.page=t.mainpage;t.handle=None
def editor(t):
    if not hasattr(t,'edpage'):t.edpage=D.Cdp(D.CDP_PORT,surface='colourEditor')
    t.page=t.edpage;t.handle=D.u32.FindWindowW(None,'Colour Editor')
    if not t.handle:raise RuntimeError('editor window absent')
async def opened(t,name='Red',double=False):
    main(t);t.click(t.sw(name),double=double)
    if not double:t.click('colour.editColour')
    await asyncio.sleep(3);t.edpage=D.Cdp(D.CDP_PORT,surface='colourEditor');editor(t)
def fields(t):return t.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("colourEditor.field.")).map(e=>({id:e.dataset.ttId,value:e.value}))')
def value(t,axis):return float(t.js(t.q('colourEditor.field.'+axis)+'.value'))
def typed(t,id,s):
    t.typefield(id,str(s));key(9,h=t.handle);time.sleep(.3)
def drag(t,a,b,held=False):
    t.move(*a);button(True,h=t.handle)
    for k in range(1,13):t.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12)
    if not held:button(False,h=t.handle)
    time.sleep(.5)
def colourdrag(t,held=False):
    r=t.rect('colourEditor.area');drag(t,[r['x']+r['width']*.8,r['y']+r['height']*.1],[r['x']+r['width']*.65,r['y']+r['height']*.35],held)
async def get(t,name='Red'):return await t.c('colour.swatch.get',{'colourId':t.ids[name]})
async def hist(t,label):return t.rec(label,await t.c('edit.history.get',{'limit':30}))
async def capture(t,label):
    t.rec(label+'Fields',fields(t));await t.shot(label,'colourEditor')
async def artwork(t,label):
    page,h=t.page,t.handle;main(t);await t.shot(label,None);t.page,t.handle=page,h
async def viewshot(t,label,view='drawingView'):
    import base64,io
    from PIL import Image
    main(t);await asyncio.sleep(.7);r=t.rect(view+'.canvas');raw=base64.b64decode(t.page.call('Page.captureScreenshot',{'format':'png','clip':{**{k:r[k] for k in ('x','y','width','height')},'scale':1}})['result']['data']);p=OUT/f'step{t.n:02}-{label}.png';p.write_bytes(raw)
    if len(raw)>=300000:raise RuntimeError('capture exceeds limit')
    m=(await t.c('draw.viewMapping.get',{'view':view}))['drawingToView'];im=Image.open(io.BytesIO(raw)).convert('RGB');samples={}
    for name in ('Red','Green','Fade','Glow','Tex'):
        x,y=D.c42.apply(m,*t.ids[name+'Point']);x,y=round(x),round(y)
        samples[name]={'pixel':[x,y],'rgb':im.getpixel((x,y)) if 0<=x<im.width and 0<=y<im.height else None}
    t.rec(label,{'view':view,'mapping':m,'samples':samples,'summary':t.js(t.q(view+'.canvas')+'.getAttribute("data-tt-value")'),'capture':p.name});return samples
async def close(t,ok=False):
    t.click('colourEditor.ok' if ok else 'colourEditor.cancel');await asyncio.sleep(.8);main(t)

async def run_step(t,n):
    c=t.c;i=t.ids
    await hist(t,'before')
    if n==1:
        await opened(t);t.rec('controls',t.tree('colourEditor'));await capture(t,'controls')
        t.rec('shapeDiagnosis',{'selects':t.js('[...document.querySelectorAll("select")].map(e=>({id:e.dataset.ttId,disabled:e.disabled,options:[...e.options].map(o=>o.textContent)}))'),'barPresent':t.js('!!'+t.q('colourEditor.gradientBar'))})
        await close(t)
    elif n in (2,3):
        await opened(t);colourdrag(t,True);t.rec('committedWhileHeld',await get(t));await capture(t,'held');await artwork(t,'held-artwork');button(False,h=t.handle)
        if n==3:
            await close(t,True);t.rec('committed',await get(t));await hist(t,'committedHistory');await artwork(t,'committed-artwork');t.click(t.sw('Red'));key(0x5a,0x11);await asyncio.sleep(.7);t.rec('undone',await get(t));await artwork(t,'undone-artwork')
        else:await close(t)
    elif n==4:
        await opened(t);colourdrag(t);typed(t,'colourEditor.field.g',200);await capture(t,'pending');await close(t);t.rec('after',await get(t));await artwork(t,'cancelled')
    elif n==5:
        await opened(t)
        for a,v,expected in [('r',300,255),('h',400,359),('s',150,100),('a',-5,0)]:
            typed(t,'colourEditor.field.'+a,v);t.rec('clamp-'+a,fields(t));t.check(a+' clamp',value(t,a)==expected)
        for a,v in [('r',10),('g',20),('b',30)]:typed(t,'colourEditor.field.'+a,v)
        t.rec('conversion',fields(t));t.rec('expectedHSV',[210,100*20/30,100*30/255]);t.check('HSV conversion',all(abs(value(t,a)-e)<=1 for a,e in [('h',210),('s',100*20/30),('v',100*30/255)]));await close(t,True);t.rec('after',await get(t))
    elif n==6:
        await opened(t)
        for a in ('g','b'):typed(t,'colourEditor.field.'+a,80 if a=='g' else 120)
        for axis,group in [('h','hsv'),('r','rgb')]:
            t.click('colourEditor.axis.'+axis);before={a:value(t,a) for a in group};r=t.rect('colourEditor.slider');drag(t,[r['x']+r['width']*.2,r['y']+r['height']/2],[r['x']+r['width']*.7,r['y']+r['height']/2]);after={a:value(t,a) for a in group};t.rec(axis+'Axis',{'before':before,'after':after});t.check(axis+' others unchanged',all(abs(before[a]-after[a])<=1 for a in group if a!=axis))
        await close(t)
    elif n==7:
        await opened(t,'Green')
        for a in (0,255,128):
            typed(t,'colourEditor.field.a',a);await capture(t,'alpha'+str(a));await artwork(t,'art-alpha'+str(a))
        await close(t,True);t.rec('after',await get(t,'Green'))
    elif n==8:
        await opened(t);colourdrag(t);await capture(t,'two-chips');t.rec('knownDefect','Previous chip is noninteractive; click omitted as instructed.');await close(t)
    elif n==9:
        await opened(t);colourdrag(t);await capture(t,'red-pending');main(t);t.click(t.sw('Green'));await asyncio.sleep(1);editor(t);t.rec('retargeted',t.tree('colourEditor'));t.rec('redCommitted',await get(t));await hist(t,'retargetHistory');colourdrag(t);await capture(t,'green-pending')
        h=t.handle;r=D.wintypes.RECT();D.u32.GetWindowRect(h,ctypes.byref(r));from review_live import move_screen
        move_screen(r.right-23,r.top+16,h);button(True,h=h);button(False,h=h);await asyncio.sleep(1);main(t);t.rec('greenCommitted',await get(t,'Green'));await hist(t,'closedHistory')
    elif n==10:
        await opened(t);typed(t,'colourEditor.name','Crimson');t.click('colourEditor.deformable');colourdrag(t);await capture(t,'all-pending');await close(t,True);t.rec('after',await get(t));await hist(t,'allHistory')
        await opened(t);t.typefield('colourEditor.name','');t.click('colourEditor.ok');await asyncio.sleep(1)
        t.rec('emptyNameState',await get(t));t.rec('emptyNameWindow',bool(D.u32.FindWindowW(None,'Colour Editor')))
        if t.rec('stillOpen',bool(D.u32.FindWindowW(None,'Colour Editor'))):editor(t);t.rec('refusal',t.tree('colourEditor'));await capture(t,'empty-name');await close(t)
    elif n==11:
        await opened(t);colourdrag(t);await c('colour.swatch.set',{'colourId':i['Red'],'rgba':'#112233FF'});await asyncio.sleep(1);t.rec('externalSet',t.tree('colourEditor'));await capture(t,'dropped');await artwork(t,'dropped-artwork');await hist(t,'externalHistory');await close(t,True);await hist(t,'closeHistory')
        await opened(t);colourdrag(t);await c('colour.swatch.delete',{'colourId':i['Red']});await asyncio.sleep(1);t.rec('windowAfterDelete',bool(D.u32.FindWindowW(None,'Colour Editor')));main(t);t.rec('responsive',await c('app.context.get',{}));await artwork(t,'deleted')
    elif n==12:
        for commit in (True,False):
            await opened(t);colourdrag(t);await capture(t,'pending-'+str(commit));t.rec('before-'+str(commit),await get(t));await hist(t,'historyBefore-'+str(commit));await c('colour.editor.close',{'commit':commit});await asyncio.sleep(1);main(t);t.rec('after-'+str(commit),await get(t));await hist(t,'historyAfter-'+str(commit));await artwork(t,'closed-'+str(commit))
    elif n==13:
        await opened(t);typed(t,'colourEditor.field.g',40);await close(t,True);t.rec('dayEdit',await get(t))
        await opened(t);typed(t,'colourEditor.field.b',80);await capture(t,'pending-Day');main(t);t.select('colour.style',i['night']);await viewshot(t,'selector-at-once');t.rec('afterStyleSwitch',await get(t));editor(t);t.rec('newStyleFields',fields(t));await close(t)
        await c('window.panel.set',{'panelId':'drawingView','visible':False});await c('window.panel.set',{'panelId':'drawingView','visible':True,'focus':True});await viewshot(t,'hide-show')
        await c('app.context.set',{'frame':2});await c('app.context.set',{'frame':1});await viewshot(t,'frame-back')
        await c('colour.swatch.set',{'colourId':i['Red'],'styleId':i['night'],'rgba':'#700000FF'});await viewshot(t,'Night-swatch-edit')
        await c('window.panel.set',{'panelId':'cameraView','visible':True,'focus':True});await asyncio.sleep(.7);await viewshot(t,'camera-Night','cameraView')
        t.rec('export',await c('render.frame.run',{'frame':1,'width':960,'height':540,'output':'file','path':str(OUT/'step13-export.png'),'onConflict':'overwrite'}))
        await c('window.panel.set',{'panelId':'drawingView','visible':True,'focus':True});await c('colour.style.select',{'paletteId':i['pal'],'styleId':i['day']});await viewshot(t,'agent-Day');await c('colour.style.select',{'paletteId':i['pal'],'styleId':i['night']});await viewshot(t,'agent-Night')
        await c('project.saveAs',{'path':str(FILES/'style.animpkg'),'onExists':'overwrite'});t.rec('savedProject',str(FILES/'style.animpkg'))
    elif n==313:
        await c('project.open',{'path':str(FILES/'style.animpkg'),'onUnsaved':'discard'});t.ids.update(json.loads((OUT/'step13.json').read_text())['ids']);await asyncio.sleep(1);await viewshot(t,'restarted-Night');await c('window.panel.set',{'panelId':'cameraView','visible':True,'focus':True});await viewshot(t,'restarted-camera','cameraView');t.rec('restartedSwatch',await get(t))
    elif n==14:
        await opened(t);t.select('colourEditor.kind','linearGradient');t.rec('gradient',await get(t));t.rec('gradientControls',t.tree('colourEditor'));await capture(t,'gradient');t.select('colourEditor.kind','solid');t.rec('solid',await get(t));await close(t)
    elif n in (15,16,17):
        if n==16:await c('colour.swatch.set',{'colourId':i['Fade'],'stops':[{'position':0,'rgba':'#FF0000FF'},{'position':.5,'rgba':'#800080FF'},{'position':1,'rgba':'#0000FFFF'}]})
        await opened(t,'Fade')
        if n==15:
            t.click('colourEditor.stop.1');await capture(t,'blue');t.click('colourEditor.gradientBar.add');await capture(t,'added');await artwork(t,'added-artwork');await close(t,True);t.rec('after',await get(t,'Fade'))
        elif n==16:
            r=t.rect('colourEditor.gradientBar');drag(t,t.centre('colourEditor.stop.1'),[r['x']+r['width']+35,t.centre('colourEditor.stop.1')[1]]);await capture(t,'crossed');await close(t,True);t.rec('crossed',await get(t,'Fade'));await opened(t,'Fade')
            # Use first stop away from overlapping end handles.
            a=t.centre('colourEditor.stop.0');drag(t,a,[a[0],a[1]+70]);await capture(t,'removed');a=t.centre('colourEditor.stop.1');drag(t,a,[a[0],a[1]+70]);await capture(t,'minimum-two');await close(t,True);t.rec('after',await get(t,'Fade'))
        else:
            t.click('colourEditor.stop.0');colourdrag(t,True);await capture(t,'gradient-held');await artwork(t,'gradient-held-artwork');button(False,h=t.handle);await close(t);await artwork(t,'gradient-cancelled')
    elif n==18:
        pref='drawing.onionSkin.previousColour';await c('ui.preferences.open',{'category':'drawingAids'});await asyncio.sleep(1);t.rec('prefsControls',t.tree('preferences'));ident='preferences.'+pref+'.chooser';t.click(ident);t.rec('chooser',t.tree('colourChooser'));await t.shot('chooser',None)
        typed(t,'colourChooser.field.r',17);typed(t,'colourChooser.field.g',34);typed(t,'colourChooser.field.b',51);t.rec('chosenFields',t.tree('colourChooser'));t.click('colourChooser.ok');t.rec('staged',t.tree('preferences.'+pref));t.click('preferences.submit');t.rec('committed',await c('prefs.get',{'keys':[pref]}))
        await c('ui.preferences.open',{'category':'drawingAids'});await asyncio.sleep(.6);t.click(ident);typed(t,'colourChooser.field.r',200);await t.shot('two-chooser-chips',None);t.click('colourChooser.cancel');t.rec('cancelled',t.tree('preferences.'+pref));t.rec('dialogRemains',t.js('!!'+t.q('preferences')));t.click('preferences.cancel')
    elif n==19:
        sk=(await c('anim.skeleton.create',{'name':'Review skeleton'}))['skeletonId'];i['sk']=sk;await c('window.panel.set',{'panelId':'properties','visible':True,'focus':True});await c('app.context.set',{'elementId':sk,'frame':1});await c('xsheet.currentCell.set',{'elementId':sk,'frame':1});await asyncio.sleep(.8);t.click('properties.page.element');await asyncio.sleep(.7);t.rec('properties',t.tree('properties'));await hist(t,'skeletonBefore')
        t.click('properties.skeleton.boneColour');typed(t,'colourChooser.field.r',17);typed(t,'colourChooser.field.g',34);typed(t,'colourChooser.field.b',51);await t.shot('bone-chooser',None);t.click('colourChooser.ok');await asyncio.sleep(.5);t.rec('picked',await c('anim.skeleton.get',{'skeletonId':sk}));await hist(t,'boneCommitted')
        t.click('properties.skeleton.boneColour');typed(t,'colourChooser.field.r',200);t.click('colourChooser.cancel');t.rec('cancelled',await c('anim.skeleton.get',{'skeletonId':sk}));await hist(t,'boneCancelled')
    elif n==20:
        await opened(t,'Tex',True);t.rec('properties',t.tree('textureProperties'));await t.shot('properties','textureProperties');t.rec('sizeIsReadOnly',t.js('({tag:'+t.q('textureProperties.size')+'.tagName,editable:'+t.q('textureProperties.size')+'.isContentEditable})'));typed(t,'textureProperties.name','Cloth');t.click('textureProperties.tile');t.click('textureProperties.ok');await asyncio.sleep(.7);main(t);t.rec('afterOK',await get(t,'Tex'));await hist(t,'textureCommit');await opened(t,'Tex');typed(t,'textureProperties.name','Discard me');t.click('textureProperties.cancel');main(t);t.rec('afterCancel',await get(t,'Tex'))
    elif n==21:
        t.rec('beforeTexture',await get(t,'Tex'));await opened(t,'Tex');t.click('textureProperties.replace');await t.file(FILES/'replacement.png');t.click('textureProperties.ok');await asyncio.sleep(.7);main(t);t.rec('replaced',await get(t,'Tex'));await viewshot(t,'replaced-artwork');await opened(t,'Tex');t.rec('newSize',t.tree('textureProperties'));await t.shot('new-size','textureProperties');t.click('textureProperties.replace');await t.file(FILES/'bad.png');t.click('textureProperties.ok');await asyncio.sleep(.7);t.rec('refusal',t.tree('textureProperties'));await t.shot('refusal','textureProperties');t.rec('afterInvalid',await get(t,'Tex'));t.click('textureProperties.cancel');main(t)
    elif n in (22,23,24,25):
        mode='tintBlend' if n==25 else 'tintOffset';prefix='colour.'+mode;t.menu(mode);await asyncio.sleep(.8);t.rec('initial',t.tree(prefix));await t.shot('tint-dialog',None)
        async def tintshot(label):await asyncio.sleep(.7);t.rec(label+'Fields',t.tree(prefix));await viewshot(t,label)
        if n==22:
            typed(t,prefix+'.red',300);t.rec('redClamp',t.tree(prefix));r=t.rect(prefix+'.red.slider');drag(t,[r['right']-8,r['y']+r['height']/2],[r['x']+r['width']/2,r['y']+r['height']/2]);t.rec('redMid',t.tree(prefix));t.click(prefix+'.mode.hsb');typed(t,prefix+'.hue',-400);t.rec('hueClamp',t.tree(prefix));typed(t,prefix+'.blending',150);t.rec('blendClamp',t.tree(prefix));t.click(prefix+'.cancel')
        elif n==23:
            typed(t,prefix+'.red',-100);typed(t,prefix+'.blending',50);await tintshot('offset-preview');t.rec('heldDocument',await get(t));t.click(prefix+'.cancel');await viewshot(t,'offset-cancel');await hist(t,'cancelHistory');t.menu(mode);typed(t,prefix+'.red',-100);typed(t,prefix+'.blending',50);t.click(prefix+'.submit');await asyncio.sleep(.8);t.rec('committedAll',await c('colour.palette.get',{'paletteId':i['pal']}));await viewshot(t,'offset-committed')
        elif n==24:
            for val in (-200,-50):
                r=t.rect(prefix+'.red.slider');f=(val+255)/510;drag(t,[r['x']+r['width']/2,r['y']+r['height']/2],[r['x']+8+(r['width']-16)*f,r['y']+r['height']/2]);await tintshot('R'+str(val))
            t.click(prefix+'.mode.hsb');typed(t,prefix+'.brightness',-50);await tintshot('HSBminus50');t.click(prefix+'.mode.rgb');typed(t,prefix+'.red',0);await tintshot('RGBzero');t.click(prefix+'.mode.hsb');await tintshot('HSBretained');t.click(prefix+'.cancel')
        else:
            t.rec('beforeAll',await c('colour.palette.get',{'paletteId':i['pal']}));await viewshot(t,'blend-default');typed(t,prefix+'.colour.field.b',255);typed(t,prefix+'.blending',25);t.rec('blueBlendFields',t.tree(prefix));await viewshot(t,'blend-blue25');t.click(prefix+'.submit');await asyncio.sleep(.7);t.rec('afterAll',await c('colour.palette.get',{'paletteId':i['pal']}));await hist(t,'blendHistory');t.click(t.sw('Red'));key(0x5a,0x11);await asyncio.sleep(.7);t.rec('undoneAll',await c('colour.palette.get',{'paletteId':i['pal']}));await viewshot(t,'blend-undone')
    else:raise RuntimeError('step implementation pending')
    main(t);await hist(t,'afterHistory')
