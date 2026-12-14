import asyncio, base64, ctypes, hashlib, importlib.util, json, math, sys, time, traceback
from pathlib import Path
import bootstrap as B
D, old, ROOT = B.D, B.old, B.ROOT
OUT = ROOT/'reviews/evidence/M6-C6.3b-r1a'
OUT.mkdir(parents=True, exist_ok=True)

async def test(t, n):
    c = t.cmd
    out = {'step': n, 'checks': [], 'assertions': []}
    ids = {}
    def record(label, value):
        out[label] = value
        return value
    def check(label, passed, detail=None):
        out['assertions'].append({'check': label, 'pass': bool(passed), 'detail': detail})
    try:
        await c('project.create', {'name': 'Live A', 'onUnsaved': 'discard'})
        for e in (await c('element.list',{}))['elements']:
            if e['type']=='drawing':await c('element.delete',{'elementIds':[e['id']]})
        await c('workspace.layout.set', {'layout': {'fullScreen': {'centralPanel': 'cameraView', 'corners': 'sides', 'docks': {}, 'floating': [], 'toolPalettes': [], 'mainToolbar': {'visible': False, 'items': []}}, 'centralPanel': 'cameraView', 'corners': 'sides', 'docks': {}, 'floating': [], 'toolPalettes': [{'id': 'animationTools', 'visible': True, 'floating': False}], 'mainToolbar': {'visible': True, 'items': ['playStop'] if n==22 else []}}})
        await c('project.properties.set', {'frameRate': 24})
        ids['Bob'] = (await c('element.create', {'type': 'drawing', 'name': 'Bob'}))['elementIds'][0]
        await c('element.drawing.create', {'elementId': ids['Bob'], 'name': '1', 'exposeFrom': 1, 'exposeTo': 48})
        await c('app.context.set', {'elementId': ids['Bob'], 'frame': 1})
        await c('draw.stroke.add', {'elementId': ids['Bob'], 'frame': 1, 'kind': 'pencil', 'points': [{'x': -300+i*10, 'y': 0, 'pressure': 1} for i in range(61)], 'fit': False, 'thickness': 26, 'colourId': 'palette:"Default"/swatch:"Colour 2"'})
        if n not in (2, 3, 24):
            ids['sk'] = (await c('anim.skeleton.create', {'name': 'Rig', 'skinIds': [ids['Bob']]}))['skeletonId']
            parent = None
            for name, root, tip in [('Arm', [-3,0], [-1,0]), ('Hand', None, [1,0]), ('Finger', None, [3,0]), ('Leg', [0,-1.3], [0,-.5])]:
                p = {'skeletonId': ids['sk'], 'name': name, 'tip': dict(zip(('x','y'), tip))}
                if root is not None: p['root'] = dict(zip(('x','y'),root))
                else: p['parentBoneId'] = parent
                ids[name] = (await c('anim.bone.create',p))['boneId']
                parent = ids[name]
            await c('app.context.set', {'elementId': ids['Hand'], 'frame': 1})
            await c('edit.selection.set', {'context': 'staging', 'ids': [ids['Hand']]})
        else:
            if n in (2,3):
                ids['Above'] = (await c('element.create', {'type':'drawing','name':'Above'}))['elementIds'][0]
            await c('app.context.set', {'elementId':ids['Bob'],'frame':1})
            await c('edit.selection.set', {'context':'staging','ids':[ids['Bob']]})
        await c('view.active.set', {'viewId':'cameraView'})
        await c('view.zoom.set', {'viewId':'cameraView','zoom':.5})
        await asyncio.sleep(1)
        t.cdp = D.Cdp(D.CDP_PORT)
        js = t.cdp.js
        ratio = record('dpr', js('devicePixelRatio'))
        record('windowDpi',D.u32.GetDpiForWindow(D.front()))
        record('ids', ids)
        def rect(ident):
            return js('document.querySelector('+json.dumps('[data-tt-id="'+ident+'"]')+').getBoundingClientRect().toJSON()')
        def canvas(view='cameraView'):
            q = json.loads(js('document.querySelector('+json.dumps('[data-tt-id="'+view+'.canvas"]')+').getAttribute("data-tt-value")'))
            q.pop('metrics',None)
            g=q.get('lastGesture')
            if g and g.get('events'):g['events']=[g['events'][0],g['events'][-1]]
            return q
        def move(x,y):
            h=D.front();o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o));p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p))
            x=round(o.x+x*ratio);y=round(o.y+y*ratio)
            for k in range(1,7):
                D.front();D.u32.SetCursorPos(round(p.x+(x-p.x)*k/6),round(p.y+(y-p.y)*k/6));time.sleep(.008)
        def button(down):
            D.front();D.e6._send_button(down)
        def hold(v,down):
            D.front();i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(v,0),8 if down else 10,0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
        def click(ident):
            js('document.querySelector('+json.dumps('[data-tt-id="'+ident+'"]')+').scrollIntoView({block:"nearest"})');time.sleep(.12)
            r=rect(ident);x=r['x']+r['width']/2;y=r['y']+r['height']/2
            ok=js('(()=>{let e=document.querySelector('+json.dumps('[data-tt-id="'+ident+'"]')+');let r=e.getBoundingClientRect();return !e.disabled&&e.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))})()')
            if not ok: raise RuntimeError('control centre unavailable: '+ident)
            move(x,y);button(True);button(False);time.sleep(.25)
        async def tool(name):
            if name=='translate':name='transform'
            click('animationTools.'+name)
            q=await c('anim.tool.get',{});check('tool '+name,q.get('tool')==name,q)
            await asyncio.sleep(.25)
        def local(p,view='cameraView'):
            r=rect(view+'.canvas');return [r['x']+p[0],r['y']+p[1]]
        async def drag(a,b,mod=None,view='cameraView',during=None,arcRoot=None):
            h=D.front();origin=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(origin));rr=rect(view+'.canvas')
            def sent(p):return [(round(origin.x+(rr['x']+p[0])*ratio)-origin.x)/ratio-rr['x'],(round(origin.y+(rr['y']+p[1])*ratio)-origin.y)/ratio-rr['y']]
            out.setdefault('gestures',[]).append({'from':a,'to':b,'sentFrom':sent(a),'sentTo':sent(b),'modifier':mod,'view':view,'before':canvas(view)})
            aa=local(a,view);bb=local(b,view);move(*aa)
            if mod:hold(mod,True)
            button(True)
            for k in range(1,13):
                if arcRoot:
                    rr0=local(arcRoot,view);radius=math.dist(aa,rr0);ang0=math.atan2(aa[1]-rr0[1],aa[0]-rr0[0]);ang1=math.atan2(bb[1]-rr0[1],bb[0]-rr0[0]);ang=ang0+(ang1-ang0)*k/12
                    move(rr0[0]+radius*math.cos(ang),rr0[1]+radius*math.sin(ang))
                else:move(aa[0]+(bb[0]-aa[0])*k/12,aa[1]+(bb[1]-aa[1])*k/12)
            if during:await during()
            button(False)
            if mod:hold(mod,False)
            if n==140:
                await asyncio.sleep(.05);record('releaseTextBeforeAgentReads',js('document.body.innerText'));await shot('cycle-message')
            await asyncio.sleep(.6)
            if n==140:record('settledTextBeforeAgentReads',js('document.body.innerText'));record('settledCycleGesture',canvas().get('lastGesture'));await shot('cycle-message')
        def bone(name):
            return next(x for x in canvas()['bones'] if x['boneId']==ids[name])
        def body(name):
            b=bone(name);return [(b['root'][i]+b['tip'][i])/2 for i in (0,1)]
        async def select(name):
            p=body(name);await drag(p,p)
            actual=await c('edit.selection.get',{'context':'staging'})
            if ids[name] not in actual.get('ids',[]):
                info=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(info).value=72;D.u32.GetGUIThreadInfo(0,ctypes.byref(info))
                out.setdefault('selectionMisses',[]).append({'name':name,'selected':actual,'foregroundVerified':bool(D.front()),'menuActive':bool(ctypes.c_uint.from_buffer(info,4).value&4),'tool':await c('anim.tool.get',{}),'at':p,'canvas':canvas(),'cause':'bone-tool click returns no selection command; builder rows establish selection through agent setup'})
                await c('app.context.set',{'elementId':ids[name]})
                await c('edit.selection.set',{'context':'staging','ids':[ids[name]]})
                for _ in range(40):
                    if any(b['boneId']==ids[name] and b.get('selected') for b in canvas().get('bones',[])):break
                    await asyncio.sleep(.15)
                else:raise RuntimeError('Camera selection did not update to '+name+' within six seconds')
                await asyncio.sleep(.2)
        def handle(kind):
            return next(x['at'] for x in canvas()['boneHandles'] if x['kind']==kind)
        async def state(label):
            q={'label':label,'canvas':canvas(),'tool':await c('anim.tool.get',{}),'selection':await c('edit.selection.get',{'context':'staging'}),'history':await c('edit.history.get',{'limit':12}),'app':await c('app.state.get',{}),'text':js('document.body.innerText.slice(-1400)')}
            if 'sk' in ids:
                q['rig']=await c('anim.skeleton.get',{'skeletonId':ids['sk'],'frame':12 if n in (7,8,9,10,11,15,19,20,21,22,23,24) else 1})
                q['keys']={name:await c('anim.key.list',{'nodeId':bid}) for name,bid in ids.items() if name in ('Arm','Hand','Finger','Leg') and not (n==23 and out.get('deleteSucceeded') and name=='Hand')}
            out['checks'].append(q);return q
        async def shot(label,frame=False):
            r=rect('cameraView.canvas');clip={'x':r['x'],'y':r['y'],'width':r['width'],'height':r['height'],'scale':1}
            if label in ('palette','cycle-message') or n==16:clip={'x':0,'y':0,'width':js('innerWidth'),'height':js('innerHeight'),'scale':1}
            if frame:
                (x0,y0),(x1,y1)=canvas()['cameraFrame'];clip.update(x=r['x']+min(x0,x1),y=r['y']+min(y0,y1),width=abs(x1-x0),height=abs(y1-y0))
            data=base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png','clip':clip})['result']['data'])
            p=OUT/f'step{n}-{label}.png'
            if len(data)>300000:raise RuntimeError('capture exceeds evidence size limit')
            p.write_bytes(data);out.setdefault('captures',[]).append(p.name);return data
        async def frame(f):
            await c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.5)
        async def compare(label):
            await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False,'showInfluence':False})
            await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.8)
            vp=await shot(label,True)
            sp=importlib.util.spec_from_file_location('raster',ROOT/'scripts/c63b-skin-raster.py');m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m)
            w,h,_=m.decode_png(vp)
            kp=base64.b64decode((await c('render.frame.run',{'frame':(await c('app.state.get',{}))['frame'],'width':w,'height':h,'output':'inline'}))['data'])
            (OUT/f'step{n}-{label}-export.png').write_bytes(kp)
            from pixels import compare as compare_pixels
            record(label+'Comparison',compare_pixels(vp,kp))
        await state('initial')
        if n==1:
            record('palette',js('[...document.querySelectorAll(\'[data-tt-id^="animationTools."]\')].map(e=>({id:e.dataset.ttId,title:e.title,text:e.textContent}))'))
            await shot('palette')
            for name in ('boneCreate','boneSetup','boneManipulate','boneInverse','boneForward','boneInfluence','boneParent'):await tool(name)
        elif n in (2,3,24):
            await tool('boneCreate');r=rect('cameraView.canvas');cx=r['width']/2;cy=r['height']/2
            # 100 drawing units per field, 1.6 CSS pixels per drawing unit at zoom 1.
            a=[cx-240,cy];b=[cx-80,cy]
            record('hierarchyBefore',await c('element.list',{}));h0=(await c('edit.history.get',{'limit':1}))['position']
            await drag(a,b);record('afterFirstElements',await c('element.list',{}))
            q=canvas();ids['sk']=q['bones'][0]['skeletonId'];ids['Arm']=q['bones'][0]['boneId'];await state('first bone')
            if n in (3,24):
                await drag([cx-30,cy+50],[cx+80,cy]);q=canvas();ids['Hand']=q['bones'][-1]['boneId'];await state('second bone')
                record('twoDragUndoSteps',(await c('edit.history.get',{'limit':1}))['position']-h0)
            if n==24:
                await drag([cx+100,cy+30],[cx+240,cy]);ids['Finger']=canvas()['bones'][-1]['boneId'];await frame(12);await tool('boneManipulate');await select('Hand');a=body('Hand');await drag(a,[a[0],a[1]-65])
                await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False});await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.7)
                before=await state('before save');image_before=await shot('before-save')
                saved=t.work/'Saved.animpkg';await c('project.saveAs',{'path':str(saved),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'discard'});await c('project.open',{'path':str(saved),'onUnsaved':'discard'});await frame(12);await asyncio.sleep(.7)
                after=await state('reopened');image_after=await shot('reopened');check('rig persisted',before['rig']==after['rig']);check('keys persisted',before['keys']==after['keys']);check('capture persisted',image_before==image_after)
                record('captureHashes',{'before':hashlib.sha256(image_before).hexdigest(),'after':hashlib.sha256(image_after).hexdigest()});record('savedBytes',saved.stat().st_size)
        elif n==4:
            await tool('boneCreate');a=[body('Leg')[0]+100,body('Leg')[1]];await drag(a,[a[0]+75,a[1]-45],0x12);await state('alt release')
            info=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(info).value=72;ok=D.u32.GetGUIThreadInfo(0,ctypes.byref(info));record('nativeMenu',{'read':bool(ok),'active':bool(ctypes.c_uint.from_buffer(info,4).value&4)})
            old.key(0x52,0x10);record('nextKeyTool',await c('anim.tool.get',{}))
        elif n in (5,6,7,8,9,10,11,15,21,23):
            name={5:'boneSetup',6:'boneSetup',10:'boneInverse',11:'boneForward',15:'scale'}.get(n,'boneManipulate')
            if n in (7,8,9,10,11,15,21,23):await frame(12)
            await tool(name)
            if n==5:
                await select('Arm');await shot('arm');await state('Arm handles');await select('Hand');await shot('hand');await state('Hand handles')
            elif n in (9,11):await select('Arm')
            elif n==10:await select('Finger')
            else:await select('Hand')
            before=await state('before gesture')
            if n in (5,7,11,21,23):
                nm='Arm' if n==11 else 'Hand';a=body(nm);root=bone(nm)['root'];radius=math.dist(a,root);b=[root[0]+radius*math.cos(math.radians(35)),root[1]-radius*math.sin(math.radians(35))]
            elif n in (6,8):a=handle('boneTip');b=[a[0]+35,a[1]-45]
            elif n==9:a=handle('boneRoot');b=[a[0]+30,a[1]+30]
            elif n==10:a=bone('Finger')['tip'];b=[a[0]-80,a[1]-70]
            else:a=handle('boneTip');b=[a[0]+40,a[1]];await shot('scale')
            if n in (5,7,11,21,23):
                root=bone('Arm' if n==11 else 'Hand')['root'];record('expectedSweepDegrees',math.degrees(math.atan2(-(b[1]-root[1]),b[0]-root[0])-math.atan2(-(a[1]-root[1]),a[0]-root[0])))
            async def mid():
                if n==21:
                    await asyncio.sleep(.8);await state('held');await shot('held')
                if n==23:
                    answer=record('deleteAttempt',await old.e.run_cmd(t.s,'anim.bone.delete',{'boneIds':[ids['Hand']],'children':'reparent'}))
                    record('deleteSucceeded',answer.get('status')=='ok');await state('deleted-held');await shot('deleted-held')
            await drag(a,b,during=mid if n in (21,23) else None,arcRoot=root if n in (5,7,11,21,23) else None)
            if n in (5,7,11,21,23):
                sent=out['gestures'][-1];sa,sb=sent['sentFrom'],sent['sentTo'];record('expectedSweepDegrees',math.degrees(math.atan2(-(sb[1]-root[1]),sb[0]-root[0])-math.atan2(-(sa[1]-root[1]),sa[0]-root[0])))
            await state('released');await shot('released')
            if n==6:
                await select('Arm');a=handle('boneRoot');await drag(a,[a[0]+40,a[1]+20]);await state('root moved')
            if n==9:await frame(1);record('frame1Rig',await c('anim.skeleton.get',{'skeletonId':ids['sk'],'frame':1}));await shot('frame1')
            if n==21:
                old.key(0x5a,0x11);await asyncio.sleep(.6);await shot('undo');await state('undo');old.key(0x59,0x11);await asyncio.sleep(.6);await shot('redo');await state('redo')
        elif n==12:
            await c('anim.bone.influence.set',{'boneId':ids['Arm'],'type':'elliptical','lengthRadius':1.5,'widthRadius':.7});await tool('boneInfluence');await select('Arm');await shot('elliptical');await state('ellipse')
            a=handle('zoneLength');await drag(a,[a[0]+30,a[1]]);await state('length radius')
            a=handle('zoneWidth');await drag(a,[a[0],a[1]-25]);await state('width radius');await select('Hand');await shot('infinite');await state('infinite')
        elif n in (13,14,140):
            await tool('boneParent');await state('before parenting')
            a=body('Arm' if n==140 else 'Leg' if n==13 else 'Hand');b=body('Finger') if n in (13,140) else [a[0]-40,a[1]+130]
            await drag(a,b);await state('parented' if n==13 else 'unparented');await shot('result')
        elif n==16:
            await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['topView'],'current':'topView','size':500}]},'floating':[],'toolPalettes':[{'id':'animationTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]}}});await asyncio.sleep(.8)
            for nm in ('boneManipulate','boneCreate'):
                await tool(nm)
                r=rect('topView.canvas');a=[r['width']*.4,r['height']/2];b=[a[0]+100,a[1]-40]
                at=local(a,'topView');move(*at);await asyncio.sleep(.2)
                record(nm+'Cursor',js('(()=>{let e=document.elementFromPoint('+str(at[0])+','+str(at[1])+');return {tag:e.tagName,id:e.dataset.ttId,cursor:getComputedStyle(e).cursor}})()'))
                await state(nm+' before');await shot(nm+'-before')
                await drag(a,b,view='topView');await state(nm+' after');record(nm+'Top',canvas('topView'));await shot(nm)
        elif n==17:
            await tool('boneManipulate');await select('Hand');await c('element.lock.set',{'elementIds':[ids['Hand']],'locked':True});await state('locked Hand');a=body('Hand');await drag(a,[a[0],a[1]-40]);await state('locked Hand dragged')
            await c('element.lock.set',{'elementIds':[ids['Hand']],'locked':False});await drag(a,[a[0],a[1]-40]);await state('unlocked Hand dragged')
            ids['Box']=(await c('element.create',{'type':'drawing','name':'Box'}))['elementIds'][0]
            await c('element.drawing.create',{'elementId':ids['Box'],'name':'1','exposeFrom':1,'exposeTo':48})
            await c('app.context.set',{'elementId':ids['Box'],'frame':1})
            await c('draw.stroke.add',{'elementId':ids['Box'],'frame':1,'kind':'pencil','points':[{'x':-60,'y':100,'pressure':1},{'x':60,'y':100,'pressure':1}],'thickness':20,'colourId':'palette:"Default"/swatch:"Colour 2"'})
            await c('edit.selection.set',{'context':'staging','ids':[ids['Box']]});await tool('translate');await asyncio.sleep(.8)
            await c('element.lock.set',{'elementIds':[ids['Box']],'locked':True});await asyncio.sleep(.5)
            record('BoxBefore',await c('anim.node.get',{'nodeId':ids['Box']}));record('BoxBeforePath',await c('anim.path.get',{'nodeId':ids['Box']}))
            r=rect('cameraView.canvas');a=[r['width']/2,r['height']/2-80]
            await drag(a,[a[0]+40,a[1]+20]);old.key(0x27)
            record('BoxLockedAfter',await c('anim.node.get',{'nodeId':ids['Box']}));record('BoxLockedPath',await c('anim.path.get',{'nodeId':ids['Box']}));record('BoxLockedSelection',await c('edit.selection.get',{'context':'staging'}))
            await c('element.lock.set',{'elementIds':[ids['Box']],'locked':False});await asyncio.sleep(.5)
            await drag(a,[a[0]+40,a[1]+20]);record('BoxFirstUnlockedGesture',canvas().get('lastGesture'))
            # A locked hit clears selection. Restore it with a real click before
            # comparing the same drag on an unlocked, selected element.
            await drag(a,a);await asyncio.sleep(.4);await drag(a,[a[0]+40,a[1]+20])
            record('BoxUnlockedAfter',await c('anim.node.get',{'nodeId':ids['Box']}));record('BoxUnlockedPath',await c('anim.path.get',{'nodeId':ids['Box']}));record('BoxUnlockedKeys',await c('anim.key.list',{'nodeId':ids['Box']}))
        elif n==18:
            await c('anim.bone.influence.set',{'boneId':ids['Arm'],'type':'elliptical','lengthRadius':1.5,'widthRadius':.7});await c('edit.selection.set',{'context':'staging','ids':[]})
            for label,values in [('red',{'boneColour':'#ff0000'}),('hidden',{'showBones':False}),('influence',{'showBones':True,'showInfluence':True})]:
                await c('anim.skeleton.set',{'skeletonId':ids['sk'],**values});await asyncio.sleep(.6);await state(label);await shot(label)
        elif n in (19,20):
            await c('anim.bone.pose.set',{'frame':12,'bones':[{'boneId':ids['Hand'],'rotation':90}]});await frame(12);await compare('bent')
            if n==19:
                await frame(1);await compare('rest')
                record('frame1BeforeExplicitRest',await c('anim.skeleton.get',{'skeletonId':ids['sk'],'frame':1}))
                await c('anim.bone.pose.set',{'frame':1,'bones':[{'boneId':ids['Hand'],'rotation':0}]});await compare('explicit-rest')
            else:
                await c('anim.skeleton.set',{'skeletonId':ids['sk'],'deformationEnabled':False});await compare('deformation-off');await c('anim.skeleton.set',{'skeletonId':ids['sk'],'deformationEnabled':True});await c('element.properties.set',{'elementId':ids['Bob'],'deformable':False});await compare('deformable-off');await c('element.properties.set',{'elementId':ids['Bob'],'deformable':True});await compare('restored')
        elif n==22:
            for f,v in [(1,0),(12,90),(24,0)]:await c('anim.bone.pose.set',{'frame':f,'bones':[{'boneId':ids['Hand'],'rotation':v}]})
            await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False});await c('edit.selection.set',{'context':'staging','ids':[]});await frame(1);await tool('boneManipulate');p=[20,20];await drag(p,p);record('keymap',await c('keymap.list',{}))
            record('focusBeforeEnter',js('(()=>{let e=document.activeElement;return {tag:e.tagName,id:e.dataset.ttId,text:e.textContent}})()'))
            old.key(0x0d);await asyncio.sleep(.15)
            entered=record('enterPlayback',await c('playback.state.get',{}))
            if not entered['playing']:
                record('enterDiagnosis',{'foregroundVerified':bool(D.front()),'focus':js('(()=>{let e=document.activeElement;return {tag:e.tagName,id:e.dataset.ttId,text:e.textContent}})()'),'app':await c('app.state.get',{}),'tool':await c('anim.tool.get',{})})
                click('mainToolbar.playStop')
                check('real Play button started playback',(await c('playback.state.get',{}))['playing'])
            started=time.monotonic()
            for k in range(3):
                await asyncio.sleep(max(0,started+.05+.5*k-time.monotonic()))
                record('captureSeconds'+str(k),time.monotonic()-started)
                await shot('playing'+str(k));record('playing'+str(k),await c('app.state.get',{}));record('playback'+str(k),await c('playback.state.get',{}))
            click('mainToolbar.playStop');await asyncio.sleep(.4);record('stoppedPlayback',await c('playback.state.get',{}));await compare('stopped')
        await state('final')
    except Exception as e:
        out['error']=type(e).__name__+': '+str(e)
        out['trace']=traceback.format_exc()
        try:out['diagnostic']={'foreground':int(D.u32.GetForegroundWindow()),'window':int(D.window_handle()),'canvas':canvas(),'text':js('document.body.innerText.slice(-1600)')};await shot('error')
        except Exception:pass
    finally:
        try:button(False)
        except Exception:pass
        (OUT/f'step{n}.json').write_text(json.dumps(out,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
        print('Saved step',n,'error',out.get('error'),flush=True)

old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
