import asyncio, base64, ctypes, json, math, sys, time, traceback
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'source/review-c63b-a'))
import bootstrap as B
D,old=B.D,B.old
B.RUNTIME=ROOT/'source/review-c63b-b/runtime'
B.RUNTIME.mkdir(exist_ok=True)
old.tempfile.mkdtemp=lambda **kw:B._mktemp(dir=B.RUNTIME,**kw)
OUT=ROOT/'reviews/evidence/M6-C6.3b-r1b'
OUT.mkdir(parents=True,exist_ok=True)

async def test(t,n):
 c=t.cmd; out={'step':n,'checks':[]}; ids={}
 def rec(k,v):out[k]=v;return v
 try:
  await c('project.create',{'name':'Live B','onUnsaved':'discard'})
  for e in (await c('element.list',{}))['elements']:
   if e['type']=='drawing':await c('element.delete',{'elementIds':[e['id']]})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{'bottom':[{'tabs':['timeline'],'current':'timeline','size':330}],'right':[{'tabs':['properties'],'current':'properties','size':360}]},'floating':[],'toolPalettes':[{'id':'animationTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]}}})
  await c('project.properties.set',{'frameRate':24})
  if not (n==22 or 231<=n<=235):
   for name,y in [('Bob',0),('Background',150)]:
    ids[name]=(await c('element.create',{'type':'drawing','name':name}))['elementIds'][0]
    await c('element.drawing.create',{'elementId':ids[name],'name':'1','exposeFrom':1,'exposeTo':48})
    await c('draw.stroke.add',{'elementId':ids[name],'frame':1,'kind':'pencil','points':[{'x':-300+i*10,'y':y,'pressure':1} for i in range(61)],'fit':False,'thickness':26,'colourId':'palette:"Default"/swatch:"Colour 2"'})
   ids['sk']=(await c('anim.skeleton.create',{'name':'Body','skinIds':[ids['Bob']]}))['skeletonId']
   for name,root,tip in [('Arm',[-3,0],[-1,0]),('Hand',None,[1,0]),('Leg',[0,-1.3],[0,-.5])]:
    p={'skeletonId':ids['sk'],'name':name,'tip':dict(zip(('x','y'),tip))}
    if root:p['root']=dict(zip(('x','y'),root))
    else:p['parentBoneId']=ids['Arm']
    ids[name]=(await c('anim.bone.create',p))['boneId']
   for name,f,v in [('Hand',12,40),('Leg',20,25)]:await c('anim.bone.pose.set',{'frame':f,'bones':[{'boneId':ids[name],'rotation':v}]})
   await c('app.context.set',{'elementId':ids['Hand'],'frame':1})
   await c('edit.selection.set',{'context':'staging','ids':[ids['Hand']]})
  await c('view.active.set',{'viewId':'cameraView'})
  await c('view.zoom.set',{'viewId':'cameraView','zoom':.35})
  await asyncio.sleep(1)
  t.cdp=D.Cdp(D.CDP_PORT);js=t.cdp.js;ratio=rec('dpr',js('devicePixelRatio'));rec('dpi',D.u32.GetDpiForWindow(D.front()));rec('ids',ids)
  def el(ident):return 'document.querySelector('+json.dumps('[data-tt-id="'+ident+'"]')+')'
  def rect(ident):return js(el(ident)+'.getBoundingClientRect().toJSON()')
  def fields(prefix='properties.'):
   return js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith('+json.dumps(prefix)+')).map(e=>({id:e.dataset.ttId,tag:e.tagName,text:e.children.length?undefined:e.textContent,value:e.value,disabled:e.disabled,checked:e.checked,title:e.title}))')
  def move(x,y):
   h=D.front();o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o));p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p));x=round(o.x+x*ratio);y=round(o.y+y*ratio)
   for k in range(1,7):D.front();D.u32.SetCursorPos(round(p.x+(x-p.x)*k/6),round(p.y+(y-p.y)*k/6));time.sleep(.006)
  def button(down,right=False):
   D.front()
   if right:D.u32.mouse_event(8 if down else 16,0,0,0,0)
   else:D.e6._send_button(down)
  def point(ident):
   js(el(ident)+'.scrollIntoView({block:"nearest"})');time.sleep(.08);r=rect(ident);x=r['x']+r['width']/2;y=r['y']+r['height']/2
   hit=js('(()=>{let e='+el(ident)+';let r=e.getBoundingClientRect();let h=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return {ok:!e.disabled&&e.contains(h),hit:h?.dataset.ttId,tag:h?.tagName,disabled:e.disabled}})()')
   if not hit['ok']:raise RuntimeError('control centre unavailable '+ident+': '+json.dumps(hit))
   return x,y
  def click(ident,right=False):
   move(*point(ident));button(True,right);button(False,right);time.sleep(.25)
  def typeval(ident,value):
   click(ident);old.key(0x24);old.key(0x23,0x10);old.text(str(value));old.key(0x0d);time.sleep(.35)
  def choose(ident,value):
   opts=js('[...'+el(ident)+'.options].map(e=>e.value)');click(ident);old.key(0x24)
   for _ in range(opts.index(value)):old.key(0x28)
   old.key(0x0d);time.sleep(.35)
  def native_menu(path):
   h=D.front();handle=D.u32.GetMenu(h)
   for label in path:
    labels=D.menu_labels(handle);i=labels.index(label);r=D.wintypes.RECT()
    if not D.u32.GetMenuItemRect(h,handle,i,ctypes.byref(r)):raise RuntimeError('native menu rectangle missing '+label)
    o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o));move(((r.left+r.right)/2-o.x)/ratio,((r.top+r.bottom)/2-o.y)/ratio);button(True);button(False);time.sleep(.15);handle=D.u32.GetSubMenu(handle,i)
  def native_capture(label):
   from PIL import ImageGrab
   r=D.wintypes.RECT();D.u32.GetWindowRect(D.front(),ctypes.byref(r));im=ImageGrab.grab(bbox=(r.left,r.top,r.right,r.bottom));im.save(OUT/f'step{n}-{label}.png',optimize=True)
  async def manual():
   control=B.RUNTIME/'control.json'
   if control.exists():control.unlink()
   print('MANUAL READY',flush=True)
   end=time.monotonic()+180
   while time.monotonic()<end:
    if control.exists():
     actions=json.loads(control.read_text());control.unlink()
     for a in actions:
      if 'click' in a:move(*a['click']);button(True);button(False)
      if 'key' in a:old.key(*a['key'])
      if 'text' in a:old.text(a['text'])
      if 'field' in a:typeval(*a['field'])
      await asyncio.sleep(.15)
     native_capture('manual');print('MANUAL ACTIONS DONE',flush=True)
     if any(a.get('done') for a in actions):return
    await asyncio.sleep(.2)
   raise RuntimeError('manual control deadline')
  def drag(a,b):
   move(*a);button(True)
   for k in range(1,13):move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12)
   button(False);time.sleep(.6)
  async def shot(label,ident=None):
   clip={'x':0,'y':0,'width':js('innerWidth'),'height':js('innerHeight'),'scale':1}
   if ident:
    r=rect(ident);clip={k:r[k] for k in ('x','y','width','height')};clip['scale']=1
   raw=base64.b64decode(t.cdp.call('Page.captureScreenshot',{'format':'png','clip':clip})['result']['data'])
   if len(raw)>300000:raise RuntimeError('capture too large')
   p=OUT/f'step{n}-{label}.png';p.write_bytes(raw);out.setdefault('captures',[]).append(p.name)
  def canvas():
   q=json.loads(js(el('cameraView.canvas')+'.getAttribute("data-tt-value")'));q.pop('metrics',None);q.pop('lastGesture',None);return q
  async def state(label):
   q={'label':label,'rig':await c('anim.skeleton.get',{'skeletonId':ids['sk'],'frame':(await c('app.state.get',{}))['frame']}),'keys':{name:await c('anim.key.list',{'nodeId':ids[name]}) for name in ('Arm','Hand','Leg') if name!='Arm' or label!='deleted'},'history':await c('edit.history.get',{'limit':2}),'selection':await c('edit.selection.get',{'context':'staging'}),'fields':fields(),'canvas':canvas()}
   out['checks'].append(q);return q
  async def frame(f):await c('timeline.currentFrame.set',{'frame':f});await asyncio.sleep(.4)
  def row(name):return 'timeline.row.'+ids.get(name,name)
  async def select(name):
   click(row(name));await asyncio.sleep(.4)
  def expand():
   for _ in range(12):
    a=js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("timeline.")&&e.getAttribute("aria-expanded")==="false").map(e=>e.dataset.ttId)')
    if not a:break
    click(a[0])
  if n==22 or 231<=n<=235:
   from jobs import run
   await run(t,n,out,rec,js,el,click,point,move,button,shot,canvas,old,D)
   return
  click('properties.page.element');expand();await state('initial')
  if n==1:
   rig=out['checks'][0]['rig']
   for ident in (ids['sk'],rig['boneGroupId'],rig['skinGroupId']):
    click('timeline.row.'+ident+'.collapsed');click('timeline.row.'+ident+'.collapsed')
   rec('rows',await c('timeline.rows.list',{}));rec('timeline',fields('timeline.'));await shot('rows','timeline')
  elif n==2:
   await select('Hand');rec('bonePage',fields());await shot('bone-page')
  elif n==3:
   await select('Hand');rec('chainedFields',fields());await select('Arm');typeval('properties.bone.x','-2.5');await state('typed X')
  elif n==4:
   click('animationTools.select');await frame(30);await select('Hand');await state('before');typeval('properties.bone.rotation',25);await state('typed25');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo');old.key(0x59,0x11);await frame(12);await state('frame12')
  elif n==5:
   await frame(12);await select('Hand');click('animationTools.boneSetup');await state('rest before');typeval('properties.bone.rotation',10);await state('rest after');click('animationTools.select');await state('select again')
  elif n in (6,60):
   await frame(30);await select('Hand');typeval('properties.bone.length',3);await state('length3')
   for v in ('0','0.005','word'):
    typeval('properties.bone.length',v);rec('refusal '+v,{'field':fields('properties.bone.length'),'text':js('document.body.innerText.slice(-1800)')});await state('after '+v)
   if n==60:
    typeval('properties.bone.length','0.0105');rec('boundaryText',js('document.body.innerText'));await state('valid boundary');await shot('boundary')
  elif n==7:
   await select('Hand');await state('before units');await c('prefs.set',{'values':{'staging.units.coordinate':'centimetres'}});await asyncio.sleep(.6);await state('centimetres');typeval('properties.bone.length','5.08');await state('typed centimetres')
  elif n==8:
   await select('Arm');choose('properties.bone.influenceType','elliptical');await state('elliptical');typeval('properties.bone.lengthRadius','1.8');await state('radius');choose('properties.bone.influenceType','infinite');await state('infinite')
  elif n==9:
   await select('Hand');click('properties.bone.functionEditor');await asyncio.sleep(.5);rec('editor',await c('anim.functionEditor.get',{}));rec('editorFields',fields('functionEditor'));await shot('function-editor')
  elif n==10:
   await select('sk');rec('skeletonFields',fields());await shot('skeleton-page')
  elif n==11:
   await select('sk');await state('before colour');await shot('before','cameraView.canvas');click('properties.skeleton.boneColour');await asyncio.sleep(.7);click('properties.skeleton.boneColour');await asyncio.sleep(.4)
   r=rect('properties.skeleton.boneColour');native_capture('colour-dialog')
   # Picker above its swatch: switch RGB -> HSL -> Hex, then one complete colour.
   for _ in range(2):move(r['x']+199,r['y']-23);button(True);button(False);await asyncio.sleep(.15)
   move(r['x']+110,r['y']-56);button(True);button(False);old.key(0x41,0x11);old.text('#ff0000');old.key(0x0d);old.key(0x1b);await asyncio.sleep(.5)
   await state('red');await shot('red','cameraView.canvas');native_capture('red-native');rec('focusBeforeUndo',js('({tag:document.activeElement.tagName,id:document.activeElement.dataset.ttId})'));click(row('sk')+'.label');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo');await shot('undo','cameraView.canvas');rec('colourHistory',await c('edit.history.get',{'offset':12,'limit':20}))
  elif n==12:
   await c('anim.bone.influence.set',{'boneId':ids['Arm'],'type':'elliptical','lengthRadius':1.5,'widthRadius':.7});await select('sk');await shot('before','cameraView.canvas')
   for f in ('showBones','showRoot','showInfluence'):
    click('properties.skeleton.'+f);await state(f);await shot(f,'cameraView.canvas')
    if f=='showBones':click('properties.skeleton.showBones');await shot('bones-restored','cameraView.canvas')
  elif n==13:
   await frame(12);await select('sk');choose('properties.skeleton.vectorQuality','highest');await state('highest');await shot('highest','cameraView.canvas')
   for label in ('off','on'):
    click('properties.skeleton.deformationEnabled');await state(label);await shot(label,'cameraView.canvas')
  elif n==14:
   await select('sk');await state('before transform');rec('nodeBefore',await c('anim.node.get',{'nodeId':ids['sk']}));await shot('before','cameraView.canvas');typeval('properties.skeleton.rotation',30);await state('rotated');rec('nodeAfter',await c('anim.node.get',{'nodeId':ids['sk']}));await shot('rotated','cameraView.canvas');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo')
  elif n in (15,16):
   await frame(5 if n==15 else 1);await select('sk');await state('before action');click('properties.skeleton.'+('restPoseFrame' if n==15 else 'restPoseAll'));await state('copied')
   if n==16:
    for f in (12,20):await frame(f);await state('copied frame '+str(f))
   click(row('sk')+'.label');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo')
  elif n==17:
   for name in ('Hand','Bob'):
    await select(name);native_menu(['Animation','Select Skeleton Root']);await asyncio.sleep(.4);rec('selection from '+name,await c('edit.selection.get',{'context':'staging'}))
   await select('Background');native_menu(['Animation']);rec('backgroundItemEnabled',D.native_enabled(['Animation','Select Skeleton Root']));old.key(0x1b)
  elif n==18:
   await select('Arm');await state('before delete');click(row('Arm'),True);rec('rowMenu',fields('timeline.rowMenu'));await shot('row-menu');click('timeline.rowMenu.timeline.row.delete');await asyncio.sleep(.5);await state('deleted');rec('elementsAfter',await c('element.list',{}));old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo')
  elif n==19:
   await state('before drop');drag(point(row('Leg')),point(row('Hand')));await state('dropped');old.key(0x5a,0x11);await asyncio.sleep(.4);await state('undo')
  elif n==20:
   rig=out['checks'][0]['rig'];drag(point(row('Background')+'.label'),point(row(rig['skinGroupId'])+'.label'));await state('Background in skin')
   # Outside target before the first top-level row: left of all indentation.
   a=point(row('Bob')+'.label');r=rect(row('sk'));drag(a,[r['x']+5,r['y']+1]);await state('Bob out');await frame(12);await shot('bar-out','cameraView.canvas');rec('rows',await c('timeline.rows.list',{}))
  elif n==21:
   click(row('sk')+'.collapsed');rec('rows',await c('timeline.rows.list',{}));rec('tracks',fields('timeline.tracks'));await shot('collapsed','timeline')
  elif n==24:
   await state('before detach');rec('detach',await c('anim.hierarchy.detach',{'nodeIds':[ids['Hand']]}));await state('detached');await shot('detached','cameraView.canvas')
  elif n==25:
   ids['Peg']=(await c('element.create',{'type':'peg','name':'Regression Peg'}))['elementIds'][0]
   ids['Plain']=(await c('element.create',{'type':'drawing','name':'Plain'}))['elementIds'][0]
   await c('element.drawing.create',{'elementId':ids['Plain'],'name':'1','exposeFrom':1,'exposeTo':48})
   await c('draw.stroke.add',{'elementId':ids['Plain'],'frame':1,'kind':'pencil','points':[{'x':-30,'y':-130},{'x':30,'y':-130}],'thickness':12,'colourId':'palette:"Default"/swatch:"Colour 2"'})
   await asyncio.sleep(.5);await select('Peg');rec('pegFields',fields());rec('pegHistoryBefore',await c('edit.history.get',{'limit':1}));typeval('properties.peg.rotation',30);rec('pegAfter',await c('anim.node.get',{'nodeId':ids['Peg']}));rec('pegHistoryAfter',await c('edit.history.get',{'limit':1}));click(row('Peg')+'.label');old.key(0x5a,0x11);await asyncio.sleep(.3);rec('pegUndo',await c('anim.node.get',{'nodeId':ids['Peg']}))
   drag(point(row('Plain')+'.label'),point(row('Peg')+'.label'));rec('plainAfterDrop',await c('element.get',{'elementId':ids['Plain']}));rec('rowsAfterDrop',await c('timeline.rows.list',{}))
   await c('anim.path.set',{'nodeId':ids['Peg'],'points':[{'kind':'key','frame':1,'x':-.6,'y':0,'z':0},{'kind':'key','frame':6,'x':0,'y':.5,'z':0},{'kind':'key','frame':12,'x':.6,'y':0,'z':0}]})
   await c('app.mode.set',{'mode':'staging'});await c('app.context.set',{'elementId':ids['Peg'],'frame':1});await c('edit.selection.set',{'context':'staging','ids':[ids['Peg']]});await c('edit.selection.set',{'context':'functionEditor','ids':[]});await c('anim.node.pathDisplay.set',{'nodeIds':[ids['Peg']],'visible':True});click('animationTools.motion');click('properties.page.toolOptions');await asyncio.sleep(.6)
   rec('motionBefore',canvas());p=next(p for p in canvas()['motionPoints'] if p.get('nodeId')==ids['Peg'] and p.get('frame')==6);r=rect('cameraView.canvas');move(r['x']+p['at'][0],r['y']+p['at'][1]);button(True);button(False);await asyncio.sleep(.5);rec('motionSelection',await c('edit.selection.get',{'context':'functionEditor'}));rec('motionPage',js(el('properties.page.motionPoint')+'.getAttribute("aria-selected")'));rec('motionFields',fields());await shot('regression')
  await state('final')
 except Exception as e:
  rec('error',str(e));rec('trace',traceback.format_exc())
  try:rec('diagnostic',{'fields':fields(),'text':js('document.body.innerText.slice(-2200)'),'foreground':bool(D.front())});await shot('error')
  except Exception:pass
 finally:
  try:button(False)
  except Exception:pass
  (OUT/f'step{n}.json').write_text(json.dumps(out,indent=1,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
  print('STEP',n,'ERROR',out.get('error'),flush=True)

old.test=test
if __name__=='__main__':
 if int(sys.argv[1])==22 or 231<=int(sys.argv[1])<=235:
  import subprocess
  def job_launch(app,user,discovery):
   log=open(discovery.with_suffix('.log'),'ab')
   p=subprocess.Popen([app,'--user-dir',str(user),'--mcp-http','127.0.0.1:0','--mcp-discovery',str(discovery)],stdout=log,stderr=subprocess.STDOUT)
   old.e.APP_PID['pid']=p.pid;return p
  old.e.launch=job_launch
 asyncio.run(old.main(int(sys.argv[1])))
