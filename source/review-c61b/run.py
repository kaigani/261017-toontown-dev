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
 frame={3:5,5:8,6:10}.get(n,1)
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
  for v in ('cameraView','topView','sideView'):await c('window.panel.set',{'panelId':v,'visible':True,'focus':True})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':({'left':[{'tabs':['topView'],'current':'topView','size':400}],'right':[{'tabs':['sideView'],'current':'sideView','size':400}]} if n==1 else {'right':[{'tabs':['topView'],'current':'topView','size':400},{'tabs':['sideView'],'current':'sideView','size':400}],'bottom':[] if n==1 else [{'tabs':['timeline'],'current':'timeline','size':100 if n==1 else 220}]}),'floating':[],'toolPalettes':[{'id':'animationTools','visible':n==10,'floating':False}],'mainToolbar':{'visible':True,'items':[]}}})
  for v in ('cameraView','topView','sideView'):await c('view.zoom.set',{'viewId':v,'zoom':0.0625 if n==1 and v!='cameraView' else ((0.0625 if n==10 else 0.25) if v=='topView' else 0.35)})
  await c('app.context.set',{'frame':frame,'elementId':els['Alice']})
  await c('edit.selection.set',{'context':'staging','ids':[els['Alice']]})
  await tool('select');await asyncio.sleep(2);t.cdp=D.Cdp(D.CDP_PORT);D.front()
  out['initialUI']=ui();out['scene']={v:scene(v) for v in ('cameraView','topView','sideView')};await state('fixture')
  if n==1:
   for v,types in [('cameraView',('top','camera')),('topView',('side','top')),('sideView',('top','side'))]:
    for typ in types:t.click(v+'.type.'+typ);await asyncio.sleep(.6);out['checks'].append({'view':v,'state':await c('anim.view.get',{'viewId':v})})
  if n in (2,3,4):
   await tool('transform' if n==3 else 'select');v='topView' if n==4 else 'cameraView';a=inside(v);click(a);await state('clicked')
   a=inside(v);drag(a,[a[0]+45,a[1]]);await state('right')
   if n==2:await c('edit.undo',{});await asyncio.sleep(1);await state('undo')
   if n==3:
    a=inside(v);drag(a,[a[0]+35,a[1]+15],True);await state('abort')
   if n==4:
    a=inside(v);drag(a,[a[0],a[1]-35]);await state('up')
  if n in (5,6):
   v='cameraView';await tool('rotate' if n==5 else 'scale');f=scene(v)['staging']['furniture'];out['furniture']=f
   if n==5:
    circle=f['circle'];a=point(v,[circle['centre'][0]+circle['radius'],circle['centre'][1]]);b=point(v,[circle['centre'][0],circle['centre'][1]-circle['radius']]);drag(a,b);await state('rotated')
    f=scene(v)['staging']['furniture'];a=point(v,[f['circle']['centre'][0]+f['circle']['radius'],f['circle']['centre'][1]])
    hold(0x10,True);drag(a,[a[0]-20,a[1]-35]);hold(0x10,False);await state('constrained')
    f=scene(v)['staging']['furniture'];a=point(v,f['pivot']);drag(a,[a[0]+20,a[1]+10]);await state('pivot')
   else:
    a=point(v,next(h['at'] for h in f['handles'] if h['kind']=='corner'));drag(a,[a[0]-20,a[1]-20]);await state('scaled')
    await tool('skew');f=scene(v)['staging']['furniture'];a=point(v,next(h['at'] for h in f['handles'] if h['kind']=='skew' and h['index']==0));drag(a,[a[0]+25,a[1]]);await state('skewed')
    out['keymap']=await c('keymap.list',{})
    await c('keymap.set',{'commandId':'anim.tool.set','params':{'tool':'rotate','cycleRotate':True},'keys':'Shift+R','context':'global'})
    out['keyFocus']=t.cdp.js('document.activeElement.outerHTML.slice(0,600)')
    for i in range(2):old.key(0x52,0x10);await state('cycle'+str(i))
  if n==7:
   for active,mod in [('rotate',0x11),('transform',0x12)]:
    await tool(active);hold(mod,True);await state(active+'held')
    await c('edit.selection.set',{'context':'staging','ids':[els['Bob']]});await asyncio.sleep(.8);a=inside('cameraView');await c('edit.selection.set',{'context':'staging','ids':[els['Alice']]});await asyncio.sleep(.8);click(a);await state(active+'click')
    if active=='rotate':
     a=inside('cameraView');drag(a,[a[0]+20,a[1]]);await state('temporarySelectMove')
    else:
     f=scene('cameraView')['staging']['furniture'];out['temporaryFurniture']=f;a=point('cameraView',next(h['at'] for h in f['handles'] if h['kind']=='skew' and h['index']==0));drag(a,[a[0]+20,a[1]]);await state('temporarySkewDrag')
    hold(mod,False);await state(active+'released')
  if n==9:
   await c('edit.selection.set',{'context':'staging','ids':[els['Bob']]});await asyncio.sleep(.8);bob=inside('cameraView')
   await c('edit.selection.set',{'context':'staging','ids':[els['Alice']]});await asyncio.sleep(.8);alice=inside('cameraView')
   await c('anim.pegOnlyMode.set',{'enabled':True});click(bob);await state('pegBob');await c('edit.selection.set',{'context':'staging','ids':[]});click(alice);out['pegUI']=ui();out['pegStatus']=await c('ui.statusBar.get',{});await state('pegAlice')
   await c('anim.pegOnlyMode.set',{'enabled':False});await c('element.lock.set',{'elementIds':[els['Alice']],'locked':True});click(alice);await state('locked')
   await c('element.lock.set',{'elementIds':[els['Alice']],'locked':False});click(bob);hold(0x10,True);click(alice);hold(0x10,False);await state('extended')
   b=box('cameraView');drag([b[0]-25,b[1]-25],[b[2]+25,b[3]+25]);await state('rubber')
  if n==10:
   await c('window.toolbar.set',{'toolbarId':'animationTools','visible':True});await asyncio.sleep(1)
   out['palette']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=animationTools]')].map(e=>({id:e.dataset.ttId,title:e.title,disabled:e.disabled}))")
   for name in ('record','motion'):t.click('animationTools.'+name);await state(name+'clicked')
   sc=scene('topView');cam=sc['cameras'][0];a=point('topView',cam['handles'][0]);out['wedgePress']=a;out['cameraBefore']=await c('anim.node.get',{'nodeId':cam['elementId']});move(a);D.e6._send_button(True);await asyncio.sleep(.25);out['wedgeHeldStatus']=await c('ui.statusBar.get',{});out['wedgeHeldUI']=ui();move([a[0]+20,a[1]+20]);D.e6._send_button(False);await asyncio.sleep(.5);await state('wedge');out['wedgeStatus']=await c('ui.statusBar.get',{});out['cameraAfter']=await c('anim.node.get',{'nodeId':cam['elementId']})
  if n==8:
   for v,vk in [('cameraView',0x27),('topView',0x26)]:
    click(inside(v));await state(v+'focus');old.key(vk);await state(v+'fine');old.key(vk,0x10);await state(v+'coarse')
  if n==8:
   ident='timeline.row.'+els['Alice']+'.label';r=t.rect(ident);move([r['x'],r['y']]);
   for _ in range(2):D.e6._send_button(True);time.sleep(.03);D.e6._send_button(False);time.sleep(.07)
   await asyncio.sleep(.5)
   out['renameFocus']=t.cdp.js('document.activeElement.outerHTML');old.key(0x27);old.key(0x26);await state('textArrows');old.key(0x1b)
  out['finalUI']=ui()
 except Exception as ex:out['error']=str(ex);print('ERROR',str(ex),flush=True)
 finally:
  dest=ROOT/'reviews/evidence/M6-C6.1b-r1/review';dest.mkdir(parents=True,exist_ok=True)
  (dest/f'step{n}.json').write_text(json.dumps(out,ensure_ascii=True,indent=2)+'\n',encoding='utf-8',newline='\n')
  print('saved',n,flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
