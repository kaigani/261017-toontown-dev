import asyncio, ctypes, importlib.util, json, sys, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'source/review-c52b'))
import live as old
D=old.d
async def test(t,n):
 c=t.cmd;out={'step':n,'checks':[],'inputs':[]}
 async def state(label):
  a={'label':label}
  for cmd,p in [('anim.node.get',{'nodeId':els['Alice']}),('anim.evaluate',{'nodeIds':list(els.values()),'frames':[frame],'include':['world']}),('edit.selection.get',{}),('edit.history.get',{'limit':3}),('anim.tool.get',{}),('app.state.get',{})]:
   a[cmd]=await c(cmd,p)
  a['bob']=await c('anim.node.get',{'nodeId':els['Bob']})
  a['keys']=await c('anim.key.list',{'nodeId':els['Alice']})
  a['timelineSelection']=await c('edit.selection.get',{'context':'timeline'})
  out['checks'].append(a);return a
 def ui():return t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/canvas$|type\.|animation|status/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,value:e.getAttribute('data-tt-value'),text:e.textContent?.slice(0,160),title:e.title,disabled:e.disabled}))")
 def move(p):
  h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));r=t.cdp.js('devicePixelRatio');D.u32.SetCursorPos(int(o.x+p[0]*r),int(o.y+p[1]*r))
 def click(p):
  out['inputs'].append({'click':p})
  move(p);D.e6._send_button(True);time.sleep(.06);D.e6._send_button(False);time.sleep(.6)
 def hold(vk,down):
  D.front();i=D.INPUT(type=1);i.ki=D.KEYBDINPUT(0,D.u32.MapVirtualKeyW(vk,0),8 if down else 10,0,None);D.u32.SendInput(1,ctypes.byref(i),ctypes.sizeof(i))
 def drag(a,b,abort=False):
  out['inputs'].append({'drag':[a,b],'escape':abort});move(a);D.e6._send_button(True);time.sleep(.15)
  for f in (.25,.5,.75,1):move([a[0]+(b[0]-a[0])*f,a[1]+(b[1]-a[1])*f]);time.sleep(.15)
  if abort:old.key(0x1b)
  D.e6._send_button(False);time.sleep(1)
 def canvas(v):
  return t.cdp.js("JSON.parse(document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getAttribute('data-tt-value'))"%json.dumps(v+'.canvas'))
 def scene(v):
  return t.cdp.js("window.__TAURI_INTERNALS__.invoke('canvas_scene',{json:JSON.stringify({viewId:%s})}).then(x=>JSON.parse(typeof x==='string'?x:new TextDecoder().decode(x)))"%json.dumps(v))['scene']
 def point(v,p):
  r=t.cdp.js("document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getBoundingClientRect().toJSON()"%json.dumps(v+'.canvas'));return [r['x']+p[0],r['y']+p[1]]
 def box(v):
  a=canvas(v)['furniture']['box'];r=t.cdp.js("document.querySelector('[data-tt-id='+JSON.stringify(%s)+']').getBoundingClientRect().toJSON()"%json.dumps(v+'.canvas'));return [r['x']+a[0],r['y']+a[1],r['x']+a[2],r['y']+a[3]]
 def inside(v):
  b=box(v);return [b[0]+(b[2]-b[0])*.75,b[1]+(b[3]-b[1])*.5]
 async def tool(name):await c('anim.tool.set',{'tool':name});await asyncio.sleep(.8)
 frame=5 if n==8 else 1
 els={}
 try:
  await c('project.create',{'name':'C61BReview','onUnsaved':'fail'})
  found=await c('doc.object.find',{'type':'element','name':'Drawing'})
  for it in found.get('items',found.get('matches',[])):await c('element.delete',{'elementIds':[it['id']]})
  for name,typ in [('Peg-A','peg'),('Bob','drawing'),('Alice','drawing')]:els[name]=(await c('element.create',{'type':typ,'name':name}))['elementIds'][0]
  await c('element.parent.set',{'elementIds':[els['Bob']],'parentId':els['Peg-A']})
  for name in ('Bob','Alice'):
   await c('element.drawing.create',{'elementId':els[name],'name':'1','exposeFrom':1,'exposeTo':24})
   await c('draw.stroke.add',{'elementId':els[name],'frame':1,'kind':'brush','points':[{'x':-100,'y':-50},{'x':0,'y':50},{'x':100,'y':-50}],'pen':{'tipShape':'round','minSize':5,'maxSize':5,'tipAngle':0}})
  await c('anim.transform.set',{'nodeIds':[els['Alice']],'target':'static','position':{'x':3,'y':0,'z':0}})
  await c('element.timing.set',{'elementIds':[els['Peg-A']],'duration':24})
  for v in ('cameraView','topView','sideView'):await c('window.panel.set',{'panelId':v,'visible':True,'focus':True})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':({'left':[{'tabs':['topView'],'current':'topView','size':400}],'right':[{'tabs':['sideView'],'current':'sideView','size':400}]} if n==1 else {'right':[{'tabs':['topView'],'current':'topView','size':400},{'tabs':['properties'],'current':'properties','size':340}],'bottom':[] if n==1 else [{'tabs':['timeline'],'current':'timeline','size':100 if n==1 else 220}]}),'floating':[],'toolPalettes':[{'id':'animationTools','visible':n==10,'floating':False}],'mainToolbar':{'visible':True,'items':[]}}})
  for v in ('cameraView','topView','sideView'):await c('view.zoom.set',{'viewId':v,'zoom':0.0625 if n==3 and v!='cameraView' else ((0.0625 if n==10 else 0.25) if v=='topView' else 0.35)})
  await c('app.context.set',{'frame':frame,'elementId':els['Alice']})
  await c('edit.selection.set',{'context':'staging','ids':[els['Alice']]})
  await tool('select');await asyncio.sleep(2);t.cdp=D.Cdp(D.CDP_PORT);D.front()
  out['initialUI']=ui();out['scene']={v:scene(v) for v in ('cameraView','topView','sideView')};await state('fixture')
  async def extra(label):
   await state(label);out['checks'][-1]['peg']=await c('anim.node.get',{'nodeId':els['Peg-A']});out['checks'][-1]['statusUI']=ui()
  async def quiet():
   for opt in ('allPegs','pegGhosts'):await c('anim.display.'+opt+'.set',{'enabled':False})
  await quiet()
  if n==1:
   a=inside('cameraView');await c('edit.selection.set',{'context':'staging','ids':[]});await c('anim.pegOnlyMode.set',{'enabled':True});await extra('beforePick');click(a);await extra('afterPick')
  if n==2:
   await c('edit.selection.set',{'context':'staging','ids':[els['Bob']]});await asyncio.sleep(.8);click(inside('cameraView'));await c('anim.pegOnlyMode.set',{'enabled':True});await asyncio.sleep(.8);await extra('beforeDrag');a=inside('cameraView');drag(a,[a[0]+30,a[1]+10]);await extra('afterDrag');old.key(0x27);await extra('afterRight')
  if n==3:
   sc=scene('topView');cam=sc['cameras'][0];out['cameraBefore']=await c('anim.node.get',{'nodeId':cam['elementId']});await extra('beforeWedge');a=point('topView',cam['handles'][0]);out['handle']=a;drag(a,[a[0]+20,a[1]+20]);out['cameraAfter']=await c('anim.node.get',{'nodeId':cam['elementId']});await extra('afterWedge')
  if n==4:
   t.click('properties.page.element');await extra('beforeValues')
   for val in ('95','40'):
    t.click('properties.element.skew');old.key(0x41,0x11);old.text(val);old.key(0x0d);await asyncio.sleep(.7);await extra('skew'+val);out['fieldParent'+val]=t.cdp.js("document.querySelector('[data-tt-id=\"properties.element.skew\"]').parentElement.parentElement.textContent");out['field'+val]=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/skew|status/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,value:e.value,text:e.textContent}))")
  if n==5:
   import base64,io
   from PIL import Image
   for f,x in [(1,-2),(24,0)]:await c('anim.transform.set',{'nodeIds':[els['Peg-A']],'target':'key','frame':f,'position':{'x':x,'y':1+f/24,'z':0}})
   await c('anim.display.allPegs.set',{'enabled':True});await c('anim.display.frameMarkers.set',{'enabled':False});await tool('rotate');await asyncio.sleep(1);out['smoothGeometry']=scene('cameraView')
   shots=[]
   for paths,furniture in [(False,False),(True,False),(False,True)]:
    
    for label,want,key in [('Smooth Paths',paths,'smoothPaths'),('Smooth Tool Furniture',furniture,'antialiasToolOverlays')]:
     if (await c('anim.display.get',{}))[key]!=want:D.choose_menu(['View','Staging Display',label]);await asyncio.sleep(.5)
    await asyncio.sleep(1);out.setdefault('smoothStates',[]).append(await c('anim.display.get',{}));raw=t.cdp.call('Page.captureScreenshot',{})['result']['data'];shots.append(Image.open(io.BytesIO(base64.b64decode(raw))).convert('RGB'))
   from collections import Counter
   sc=out['smoothGeometry'];mat=sc['camera']['cameraToView'];r=t.cdp.js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getBoundingClientRect().toJSON()");ratio=t.cdp.js('devicePixelRatio')
   pp=sc['staging']['paths'][0]['points'];pts=[[mat[0]*a+mat[2]*b+mat[4],mat[1]*a+mat[3]*b+mat[5]] for a,b in pp];circle=sc['staging']['furniture']['circle'];cx,cy=circle['centre'];rad=circle['radius']
   regions={'path':[min(v[0] for v in pts)+12,min(v[1] for v in pts)-4,max(v[0] for v in pts)-12,max(v[1] for v in pts)+4],'circle':[cx+rad-12,cy-30,cx+rad+4,cy+30]};out['regions']=regions
   for name,reg in regions.items():
    bounds=tuple(round((v+(r['x'] if i%2==0 else r['y']))*ratio) for i,v in enumerate(reg));crops=[im.crop(bounds) for im in shots];base=list(crops[0].getdata());bg=Counter(base).most_common(1)[0][0];fg=max(base,key=lambda v:sum((v[j]-bg[j])**2 for j in range(3)));delta=[fg[j]-bg[j] for j in range(3)];den=sum(v*v for v in delta)
    def intermediate(im):
     return sum(0.02<sum((v[j]-bg[j])*delta[j] for j in range(3))/den<0.98 for v in im.getdata()) if den else 0
    out.setdefault('coverage',{})[name]={'bounds':bounds,'background':bg,'solid':fg,'intermediate':[intermediate(im) for im in crops],'changedFromBase':[sum(a!=b for a,b in zip(base,im.getdata())) for im in crops]}

   out['captureSizes']=[list(im.size) for im in shots]

  if n==6:
   r=t.rect('cameraView.canvas');h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));D.right_click_screen(o.x+r['x']*r['dpr'],o.y+r['y']*r['dpr']);await asyncio.sleep(.5);out['contextMenu']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"cameraView.sceneMenu\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,disabled:e.getAttribute('aria-disabled'),title:e.title}))");old.key(0x1b)
   item=D.native_item(['View','Staging Display']);mh=D.u32.GetSubMenu(item[0],item[1]);out['nativeLabels']=D.menu_labels(mh);label=next(a for a in out['nativeLabels'] if 'Effects in Views' in a);out['nativeEffects']={'label':label,'enabled':D.native_enabled(['View','Staging Display',label])};D.choose_menu(['View','Staging Display']);mi=D.native_item(['View','Staging Display',label]);rr=D.wintypes.RECT();D.u32.GetMenuItemRect(D.window_handle(),mi[0],mi[1],ctypes.byref(rr));D.front();D.u32.SetCursorPos((rr.left+rr.right)//2,(rr.top+rr.bottom)//2);await asyncio.sleep(.7);out['nativeHoverUI']=ui();out['nativeHoverStatus']=await c('ui.statusBar.get',{});old.key(0x1b);old.key(0x1b);out['keymap']=await c('keymap.list',{});click(inside('cameraView'))
   for i in range(2):old.key(0x52,0x10);await extra('cycle'+str(i))
  if n==7:
   await c('edit.selection.set',{'context':'timeline','ids':[els['Peg-A']]});await asyncio.sleep(.5);click(inside('cameraView'));await extra('beforeDepth');out['keymap']=await c('keymap.list',{});old.key(0x26,0x11,0x12);await extra('afterDepth')
  if n==8:
   await tool('transform');a=inside('cameraView');await extra('beforeKeyDrag');drag(a,[a[0]+45,a[1]]);await extra('afterKeyDrag');a=inside('cameraView');drag(a,[a[0]+30,a[1]+10],True);await extra('afterEscape');await tool('select');await asyncio.sleep(.5);a=inside('topView');out['beforeTopBox']=box('topView');await extra('beforeTop');drag(a,[a[0]+30,a[1]]);await extra('afterTop');start=time.perf_counter();await c('edit.undo',{});
   for i in range(30):
    b=box('topView')
    if b==out['beforeTopBox']:break
    await asyncio.sleep(.1)
   out['undoBox']=b;out['undoSeconds']=time.perf_counter()-start;await extra('afterUndo')
  if n==9:
   for f,x in [(1,0),(12,2)]:await c('anim.transform.set',{'nodeIds':[els['Peg-A']],'target':'key','frame':f,'position':{'x':x,'y':0,'z':0}})
   await c('view.zoom.set',{'viewId':'cameraView','zoom':0.5})
   await c('anim.display.allPegs.set',{'enabled':True});await c('anim.display.frameMarkers.set',{'enabled':True});await asyncio.sleep(1)
   sc=scene('cameraView');out['geometry']=sc['staging'];out['camera']=sc['camera']
   def point(at):
    a,b,cc,dd,e,f=sc['camera']['cameraToView'];r=t.cdp.js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getBoundingClientRect().toJSON()");return [r['x']+a*at[0]+cc*at[1]+e,r['y']+b*at[0]+dd*at[1]+f]
   def move(pt):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));ratio=t.cdp.js('devicePixelRatio');D.u32.SetCursorPos(int(o.x+pt[0]*ratio),int(o.y+pt[1]*ratio))
   marker=next(m for m in sc['staging']['markers'] if m['nodeId']==els['Peg-A'] and m['frame']==6);pt=point(marker['at']);move(pt);D.e6._send_button(True);D.e6._send_button(False);await asyncio.sleep(.8);await extra('tick6')
   await c('anim.transform.set',{'nodeIds':[els['Bob']],'target':'static','position':{'y':1}})
   await c('anim.display.pegGhosts.set',{'enabled':True});await asyncio.sleep(1);sc=scene('cameraView');out['ghostGeometry']=sc['staging'];out['bobBefore']=await c('anim.node.get',{'nodeId':els['Bob']});await extra('beforeGhost')
   g=sc['staging']['ghosts'][0];pt=point(g['points'][len(g['points'])//3]);move(pt);D.e6._send_button(True)
   for i in range(1,6):move([pt[0]+80*i/5,pt[1]-40*i/5]);time.sleep(.15)
   D.e6._send_button(False);await asyncio.sleep(1);out['bobAfter']=await c('anim.node.get',{'nodeId':els['Bob']});await extra('ghostDrag')
   await c('edit.selection.set',{'context':'staging','ids':[els['Peg-A']]});await c('edit.selection.set',{'context':'timeline','ids':[els['Peg-A']]});await c('app.context.set',{'elementId':els['Peg-A'],'frame':1});await c('element.timing.set',{'elementIds':[els['Peg-A']],'duration':12});await extra('beforeStretch');out['keysBeforeStretch']=await c('anim.key.list',{'nodeId':els['Peg-A']});await asyncio.sleep(1);D.choose_menu(['Animation','Stretch']);await asyncio.sleep(.6);out['stretchDialogBefore']=t.cdp.js("document.body.innerText.slice(-2500)");t.click('animStretch.value');old.key(0x41,0x11);old.text('23');out['stretchTyped']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=animStretch]')].map(e=>({id:e.dataset.ttId,value:e.value,text:e.textContent,disabled:e.disabled}))");t.click('animStretch.submit');await asyncio.sleep(.6);await extra('stretched');out['keysStretched']=await c('anim.key.list',{'nodeId':els['Peg-A']});D.choose_menu(['Animation','Stretch']);await asyncio.sleep(.5);t.click('animStretch.cancel');await extra('stretchCancelled');out['keysCancelled']=await c('anim.key.list',{'nodeId':els['Peg-A']});await c('edit.selection.set',{'context':'staging','ids':[els['Alice']]});await c('edit.selection.set',{'context':'timeline','ids':[els['Alice']]});await extra('beforeFlip');D.choose_menu(['Animation','Flip Horizontal']);await asyncio.sleep(.6);await extra('flipped')
  out['finalUI']=ui()
 except Exception as ex:out['error']=str(ex);out['errorUI']=t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].map(e=>({id:e.dataset.ttId,text:e.children.length?null:e.textContent}))") if t.cdp else [];print('ERROR',str(ex),flush=True)
 finally:
  dest=ROOT/'reviews/evidence/M6-C6.1b-r2/review';dest.mkdir(parents=True,exist_ok=True)
  (dest/f'step{n}.json').write_text(json.dumps(out,ensure_ascii=True,indent=2)+'\n',encoding='utf-8',newline='\n')
  print('saved',n,flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
