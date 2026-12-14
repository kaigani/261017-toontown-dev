import asyncio, base64, ctypes, hashlib, importlib.util, json, math, sys, time, traceback
from pathlib import Path
import bootstrap as B
D, old, ROOT = B.D, B.old, B.ROOT
OUT = ROOT/'reviews/evidence/M6-C6.3b-r4-live'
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
        D.u32.ShowWindow(D.front(),3)
        await c('project.create', {'name': 'Live A', 'onUnsaved': 'discard'})
        for e in (await c('element.list',{}))['elements']:
            if e['type']=='drawing':await c('element.delete',{'elementIds':[e['id']]})
        await c('workspace.layout.set', {'layout': {'fullScreen': {'centralPanel': 'cameraView', 'corners': 'sides', 'docks': {}, 'floating': [], 'toolPalettes': [], 'mainToolbar': {'visible': False, 'items': []}}, 'centralPanel': 'cameraView', 'corners': 'sides', 'docks': {'bottom':[{'tabs':['timeline'],'current':'timeline','size':240}], 'right':[{'tabs':['properties'],'current':'properties','size':320}]}, 'floating': [], 'toolPalettes': [{'id': 'animationTools', 'visible': True, 'floating': False}], 'mainToolbar': {'visible': True, 'items': ['playStop']}}})
        await c('project.properties.set', {'frameRate': 24})
        ids['Bob'] = (await c('element.create', {'type': 'drawing', 'name': 'Bob'}))['elementIds'][0]
        await c('element.drawing.create', {'elementId': ids['Bob'], 'name': '1', 'exposeFrom': 1, 'exposeTo': 48})
        await c('app.context.set', {'elementId': ids['Bob'], 'frame': 1})
        await c('draw.rectangle.add', {'elementId':ids['Bob'],'frame':1,'from':{'x':-300,'y':-30},'to':{'x':300,'y':30},'layer':'new','thickness':2,'colourId':'palette:"Default"/swatch:"Colour 2"'})
        await c('colour.paint.apply', {'elementId':ids['Bob'],'frame':1,'points':[{'x':0,'y':0}],'colourId':'palette:"Default"/swatch:"Colour 14"'})
        if True:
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
            aa=local(a,view);bb=local(b,view)
            rr_check=rect(view+'.canvas')
            if not all(0 <= p[0] < rr_check['width'] and 0 <= p[1] < rr_check['height'] for p in (a,b)):
                raise RuntimeError('drag endpoint outside visible '+view)
            under=js('document.elementFromPoint('+str(aa[0])+','+str(aa[1])+')?.closest("[data-tt-id]")?.getAttribute("data-tt-id")')
            if under != view+'.canvas':raise RuntimeError('pointer is over '+str(under)+' instead of '+view)
            move(*aa)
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
            if actual.get('ids') != [ids[name]]:
                raise RuntimeError('real bone click did not select '+name+': '+json.dumps(actual))
            await asyncio.sleep(.2)
        def handle(kind):
            return next(x['at'] for x in canvas()['boneHandles'] if x['kind']==kind)
        async def state(label):
            q={'label':label,'canvas':canvas(),'tool':await c('anim.tool.get',{}),'selection':await c('edit.selection.get',{'context':'staging'}),'history':await c('edit.history.get',{'limit':12}),'app':await c('app.state.get',{}),'text':js('document.body.innerText.slice(-1400)')}
            if 'sk' in ids:
                q['rig']=await c('anim.skeleton.get',{'skeletonId':ids['sk'],'frame':12})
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
        # All launches have an explicit straight pose at frame 1.
        await c('anim.skeleton.restPose.apply', {'skeletonId':ids['sk'],'scope':'frame'})
        await frame(12)
        ids['Background']=(await c('element.create', {'type':'drawing','name':'Background'}))['elementIds'][0]
        click('properties.page.element')
        await state('initial')
        from steps import run
        await run({**globals(), **locals()})
        await state('final')
    except Exception as e:
        out['error']=type(e).__name__+': '+str(e)
        out['trace']=traceback.format_exc()
        try:
            out['diagnostic']={'canvas':canvas(),'text':js('document.body.innerText.slice(-1800)'),'foreground':bool(D.front())}
            await shot('error')
        except Exception:pass
    finally:
        try:button(False)
        except Exception:pass
        for st in out['checks']:
            rig=st.get('rig',{})
            if len(rig.get('bones',[]))>20:
                rig['boneCount']=len(rig['bones']);rig['bones']=rig['bones'][:3]+rig['bones'][-3:]
        (OUT/f'step{n}.json').write_text(json.dumps(out,indent=1,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
        print('STEP',n,'ERROR',out.get('error'),flush=True)

old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
