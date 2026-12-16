import asyncio, ctypes, json, time
from review_live import D, Test, key, text, front, button, OUT, FILES

def main(t):
    if not hasattr(t,'mainpage'):t.mainpage=t.page
    t.page=t.mainpage;t.handle=t.mainhandle
def editor(t):
    if not hasattr(t,'edpage'):t.edpage=D.Cdp(D.CDP_PORT,surface='colourEditor')
    t.page=t.edpage;t.handle=D.u32.FindWindowW(None,'Colour Editor')
    if not t.handle:raise RuntimeError('editor window absent')
async def opened(t,name='Red',double=False):
    main(t);await asyncio.sleep(.7);t.click(t.sw(name),double=double)
    if not double:t.click('colour.editColour')
    await asyncio.sleep(3);t.edpage=D.Cdp(D.CDP_PORT,surface='colourEditor');editor(t)
def fields(t):return t.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("colourEditor.field.")).map(e=>({id:e.dataset.ttId,value:e.value}))')
def value(t,axis):return float(t.js(t.q('colourEditor.field.'+axis)+'.value'))
def typed(t,id,s):
    r=t.rect(id);x,y=t.centre(id)
    if not t.js('(()=>{let e='+t.q(id)+';return e.contains(document.elementFromPoint('+str(x)+','+str(y)+'))})()'):tabto(t,id)
    t.typefield(id,str(s));key(9,h=t.handle);time.sleep(.3)
def tabto(t,id):
    for _ in range(100):
        if t.js('document.activeElement.dataset.ttId')==id:return
        key(9,h=t.handle)
    raise RuntimeError('physical Tab could not reach '+id)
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
    sampleSource='composited screenshot'
    if 22<=t.n<=25:
        # Read the canvas itself: the modal's dark backdrop changes screenshot RGB by 0.6.
        expr='new Promise((resolve,reject)=>requestAnimationFrame(()=>{try{resolve('+t.q(view+'.canvas')+'.querySelector("canvas").toDataURL("image/png"))}catch(e){reject(String(e))}}))'
        answer=t.page.call('Runtime.evaluate',{'expression':expr,'returnByValue':True,'awaitPromise':True})
        url=answer['result']['result']['value'];raw=base64.b64decode(url.split(',',1)[1]);cp=OUT/f'step{t.n:02}-{label}-canvas.png';cp.write_bytes(raw)
        if len(raw)>=300000:raise RuntimeError('canvas capture exceeds limit')
        sampleSource=cp.name
    m=(await t.c('draw.viewMapping.get',{'view':view}))['drawingToView'];im=Image.open(io.BytesIO(raw)).convert('RGB');samples={}
    for name in ('Red','Green','Fade','Glow','Tex'):
        x,y=D.c42.apply(m,*t.ids[name+'Point']);x,y=round(x),round(y)
        samples[name]={'pixel':[x,y],'rgb':im.getpixel((x,y)) if 0<=x<im.width and 0<=y<im.height else None}
    t.rec(label,{'view':view,'mapping':m,'canvasOrigin':[r['x'],r['y']],'samples':samples,'summary':summary(t,view),'capture':p.name,'sampleSource':sampleSource});return samples
async def close(t,ok=False):
    ident='colourEditor.ok' if ok else 'colourEditor.cancel';tabto(t,ident);t.click(ident);await asyncio.sleep(.8);main(t)
async def mapping(t,name):return await t.c('colour.fillMapping.get',{'drawingId':t.ids['drawing'],'objectId':t.ids[name+'Zone']})
def summary(t,view='drawingView'):
    s=t.js(t.q(view+'.canvas')+'.getAttribute("data-tt-value")');s=json.loads(s) if isinstance(s,str) else s
    s={k:v for k,v in s.items() if k!='metrics'}
    if isinstance(s.get('lastGesture'),dict):
        g=dict(s['lastGesture']);ev=g.pop('events',[])
        if ev:g['firstEvent']=ev[0];g['lastEvent']=ev[-1]
        s['lastGesture']=g
    return s
def handles(t,view='drawingView'):
    s=summary(t,view);t.rec('lastSummary',s);r=t.rect(view+'.canvas');return [[r['x']+p[0],r['y']+p[1]] for p in s.get('fillHandles',[])]
async def pick(t,name,view='drawingView'):
    m=(await t.c('draw.viewMapping.get',{'view':view}))['drawingToView'];p=D.c42.apply(m,*t.ids[name+'Point']);r=t.rect(view+'.canvas');a=[r['x']+p[0],r['y']+p[1]];drag(t,a,a);await asyncio.sleep(.5)
def holdkey(t,v,down):
    front(t.handle);i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(v,0),8 if down else 10,0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))

