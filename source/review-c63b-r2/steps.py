import asyncio, base64, ctypes, hashlib, io, json, math, time
from types import SimpleNamespace
from PIL import Image, ImageChops

async def run(env):
 s=SimpleNamespace(**env); c=s.c; n=s.n; ids=s.ids
 def rec(k,v):s.out[k]=v;return v
 def check(k,v,detail=None):s.check(k,v,detail)
 def el(i):return 'document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+')'
 def fields(prefix):return s.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith('+json.dumps(prefix)+')).map(e=>({id:e.dataset.ttId,text:e.children.length?null:e.textContent,value:e.value,checked:e.checked,disabled:e.disabled}))')
 def menu_state():
  b=ctypes.create_string_buffer(72);ctypes.c_uint.from_buffer(b).value=72
  ok=s.D.u32.GetGUIThreadInfo(0,ctypes.byref(b))
  return {'ok':bool(ok),'active':bool(ctypes.c_uint.from_buffer(b,4).value&4)}
 def expand():
  for _ in range(12):
   a=s.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("timeline.")&&e.getAttribute("aria-expanded")==="false").map(e=>e.dataset.ttId)')
   if not a:return
   s.click(a[0])
 def row(name):return 'timeline.row.'+ids.get(name,name)
 def point(i):
  s.js(el(i)+'.scrollIntoView({block:"nearest"})');time.sleep(.08);r=s.rect(i)
  return [r['x']+r['width']/2,r['y']+r['height']/2]
 def clickat(p,right=False):
  s.move(*p);s.D.front()
  if right:s.D.u32.mouse_event(8,0,0,0,0);s.D.front();s.D.u32.mouse_event(16,0,0,0,0)
  else:s.button(True);s.button(False)
  time.sleep(.2)
 def typeval(i,v):
  s.click(i);s.old.key(0x24);s.old.key(0x23,0x10);s.old.text(str(v));s.old.key(0x0d);time.sleep(.3)
 async def rawdrag(a,b,label,view='cameraView',escape=False,agent=False):
  async def mid():
   await asyncio.sleep(1.05)
   await s.shot(label+'-held');await s.state(label+' held')
   if agent:
    rec('agentDuringHold',await s.old.e.run_cmd(s.t.s,'anim.bone.pose.set',{'frame':12,'bones':[{'boneId':ids['Leg'],'rotation':40}]}))
   if escape:
    s.old.key(0x1b);await asyncio.sleep(.3);await s.shot('escaped');await s.state('escaped')
  await s.drag(a,b,view=view,during=mid)
  await s.shot(label+'-release');await s.state(label+' released')
 async def select(name):await s.select(name)
 async def arc(label,escape=False,agent=False):
  await s.tool('boneManipulate');await select('Hand');a=s.body('Hand');r=s.bone('Hand')['root']
  b=[r[0]+math.dist(a,r)*math.cos(math.pi/6),r[1]-math.dist(a,r)*math.sin(math.pi/6)]
  await s.shot('before');h=(await c('edit.history.get',{'limit':1}))['position']
  await rawdrag(a,b,label,escape=escape,agent=agent)
  g=s.out['gestures'][-1];aa,bb=g['sentFrom'],g['sentTo']
  rec('expectedAngle',math.degrees(math.atan2(-(bb[1]-r[1]),bb[0]-r[0])-math.atan2(-(aa[1]-r[1]),aa[0]-r[0])))
  rec('historyDelta',(await c('edit.history.get',{'limit':1}))['position']-h)
  if n==1:
   s.old.key(0x5a,0x11);await asyncio.sleep(.5);await s.state('undo');await s.shot('undo')
 if n in (1,2,5):await arc('body',n==2,n==5)
 elif n==3:
  await s.tool('boneManipulate');await select('Hand');a=s.handle('boneTip');b=[a[0]+20,a[1]-50]
  rec('target',b);await rawdrag(a,b,'tip')
 elif n==4:
  await s.tool('boneCreate');await c('edit.selection.set',{'context':'staging','ids':[ids['sk']]});await c('app.context.set',{'elementId':ids['sk']});await asyncio.sleep(.4)
  a=s.body('Leg');a=[a[0]-90,a[1]+20];await rawdrag(a,[a[0]+70,a[1]-30],'creator')
  await s.tool('boneInverse');await select('Finger');a=s.bone('Finger')['tip'];await rawdrag(a,[a[0]-40,a[1]-60],'inverse')
  await s.tool('boneSetup');await select('Hand');a=s.body('Hand');await rawdrag(a,[a[0],a[1]-35],'setup')
 elif n==6:
  await s.tool('boneSetup');await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.4)
  h=(await c('edit.history.get',{'limit':1}))['position']
  for name in ('Arm','Hand'):
   await select(name);await s.state(name+' clicked');rec(name+'Timeline',{'row':fields('timeline.row.'+ids[name]),'ariaSelected':s.js(el(row(name))+'.getAttribute("aria-selected")'),'className':s.js(el(row(name))+'.className')});rec(name+'Properties',fields('properties.bone'));await s.shot(name);await s.shot('cycle-message')
  check('clicks add no undo',(await c('edit.history.get',{'limit':1}))['position']==h)
 elif n==7:
  await c('view.zoom.set',{'viewId':'cameraView','zoom':.8});await asyncio.sleep(.5)
  await s.tool('boneSetup')
  for name in ('Arm','Hand'):await select(name);await s.shot(name);await s.state(name+' handles')
  await s.tool('scale');await s.shot('scale');await s.state('scale handles')
 elif n==8:
  await c('anim.bone.influence.set',{'boneId':ids['Arm'],'type':'elliptical','lengthRadius':1.5,'widthRadius':.7})
  await s.tool('boneInfluence');await select('Arm');await s.state('ellipse');await s.shot('ellipse')
  b=s.bone('Arm');scale=math.dist(b['root'],b['tip'])/2;rec('ellipseExpectedPixels',{'scale':scale,'width':3*scale,'height':1.4*scale})
  a=s.handle('zoneLength');await rawdrag(a,[a[0]+30,a[1]],'influence')
 elif n==9:
  async def topshot(label):
   r=s.rect('topView.canvas');clip={k:r[k] for k in ('x','y','width','height')};clip['scale']=1
   raw=base64.b64decode(s.t.cdp.call('Page.captureScreenshot',{'format':'png','clip':clip})['result']['data']);(s.OUT/f'step9-{label}.png').write_bytes(raw);s.out.setdefault('captures',[]).append(f'step9-{label}.png');return raw
  s.shot=topshot
  layout={'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['topView'],'current':'topView','size':450}]},'floating':[],'toolPalettes':[{'id':'animationTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':[]}}
  await c('workspace.layout.set',{'layout':layout});await c('edit.selection.set',{'context':'staging','ids':[ids['Bob']]});await s.tool('boneCreate');await asyncio.sleep(.5)
  q=s.canvas('topView');rec('topBefore',q);r=s.rect('topView.canvas');a=[r['width']/2,r['height']/2]
  await s.shot('before');await rawdrag(a,[a[0]+60,a[1]-30],'top','topView');rec('topAfter',s.canvas('topView'))
 elif n==10:
  s.js('window.reviewKeys=[];for(let k of ["keydown","keyup"])document.addEventListener(k,e=>{window.reviewKeys.push({type:e.type,key:e.key,alt:e.altKey,trusted:e.isTrusted,prevented:e.defaultPrevented});},true)')
  s.old.key(0x12);rec('altAloneBaseline',menu_state());s.old.key(0x1b);rec('baselineMenuClosed',menu_state())
  await s.tool('boneCreate');a=s.body('Leg');a=[a[0]+45,a[1]+30]
  await s.drag(a,[a[0]+50,a[1]-30],0x12);rec('afterAltDragMenu',menu_state())
  s.old.key(0x12);rec('nextAltAloneMenu',menu_state());await asyncio.sleep(1);rec('nextAltSettledMenu',menu_state());rec('altKeys',s.js('window.reviewKeys'));s.old.key(0x1b);rec('finalMenu',menu_state())
 elif n==11:
  await c('anim.skeleton.delete',{'skeletonId':ids['sk'],'keepSkin':True})
  for e in (await c('element.list',{}))['elements']:
   if e['name']!='Bob' and e['type']=='drawing':await c('element.delete',{'elementIds':[e['id']]})
  ids['Below']=(await c('element.create',{'type':'drawing','name':'Below'}))['elementIds'][0]
  ids['Above']=(await c('element.create',{'type':'drawing','name':'Above'}))['elementIds'][0]
  all_els=(await c('element.list',{}))['elements'];rest=[e['id'] for e in all_els if not e.get('parentId') and e['id'] not in (ids['Above'],ids['Bob'],ids['Below'])]
  await c('element.order.set',{'order':'timeline','elementIds':[ids['Above'],ids['Bob'],ids['Below']]+rest})
  rec('beforeOrder',await c('element.list',{}))
  await c('app.context.set',{'elementId':ids['Bob']});await c('edit.selection.set',{'context':'staging','ids':[ids['Bob']]});await s.tool('boneCreate')
  r=s.rect('cameraView.canvas');x,y=r['width']/2,r['height']/2
  await s.drag([x-120,y],[x-40,y]);await s.drag([x-30,y+30],[x+40,y]);rec('afterOrder',await c('element.list',{}));rec('newBones',s.canvas()['bones'])
  ids['sk']=s.canvas()['bones'][0]['skeletonId']
  for name in ('Arm','Hand','Finger','Leg'):ids.pop(name,None)
  await s.shot('automatic')
 elif n==12:
  await s.tool('boneParent');await s.state('before refusal');await s.drag(s.body('Arm'),s.body('Finger'));rec('statusAfterRefusal',s.js('document.body.innerText.slice(-1600)'));await s.shot('refusal');await s.state('after refusal')
 elif n==13:
  expand();s.click(row('Hand')+'.label')
  for v in ('0.0105','0.01'):
   typeval('properties.bone.length',v);rec('value '+v,{'fields':fields('properties.bone.length'),'text':s.js('document.body.innerText.slice(-1000)')});await s.state('length '+v)
  await c('prefs.set',{'values':{'staging.units.coordinate':'centimetres'}});await asyncio.sleep(.4)
  for v in ('0.03','0.02'):
   typeval('properties.bone.length',v);rec('cm '+v,{'fields':fields('properties.bone.length'),'text':s.js('document.body.innerText.slice(-1000)')});await s.state('cm '+v)
 elif n==14:
  expand();s.click(row('sk')+'.label');await s.state('before colour');s.click('properties.skeleton.boneColour');await asyncio.sleep(.6)
  from PIL import ImageGrab
  def nativecap(label):
   r=s.D.wintypes.RECT();s.D.u32.GetWindowRect(s.D.front(),ctypes.byref(r));ImageGrab.grab(bbox=(r.left,r.top,r.right,r.bottom)).save(s.OUT/f'step14-{label}.png',optimize=True)
  nativecap('picker')
  rec('pickerRect',s.rect('properties.skeleton.boneColour'))
  # A second click opens the native popup if the first only focuses the swatch.
  s.click('properties.skeleton.boneColour');await asyncio.sleep(.4);r=s.rect('properties.skeleton.boneColour')
  for _ in range(2):clickat([r['x']+199,r['y']-23])
  clickat([r['x']+110,r['y']-56]);s.old.key(0x41,0x11);s.old.text('#ff0000');s.old.key(0x0d);s.old.key(0x1b);await asyncio.sleep(.5)
  await s.state('colour closed');nativecap('closed');await s.shot('red');s.click(row('sk')+'.label');s.old.key(0x5a,0x11);await asyncio.sleep(.5);await s.state('colour undo');await s.shot('undo')
 elif 15<=n<=18:
  from jobs import run_jobs
  await run_jobs(s,rec,clickat,el,fields)
 elif n in (19,20):
  from raster import run_raster
  await run_raster(s,rec)
 elif n==21:
  expand();bg=next(e['id'] for e in (await c('element.list',{}))['elements'] if e['name']=='Background');ids['Background']=bg
  before=await c('element.list',{});rec('beforeElements',before)
  s.click(row('sk')+'.label');s.hold(0x10,True);s.click(row('Background')+'.label');s.hold(0x10,False);rec('mixedSelection',await c('edit.selection.get',{'context':'staging'}))
  clickat(point(row('sk')+'.label'),True);rec('menu',fields('timeline.rowMenu'));s.click('timeline.rowMenu.timeline.row.delete');await asyncio.sleep(.5);rec('afterDelete',await c('element.list',{}));await s.shot('deleted')
  s.old.key(0x5a,0x11);await asyncio.sleep(.5);rec('restored',await c('element.list',{}))
  expand();s.click(row('sk')+'.label');s.hold(0x11,True);s.click(row('Arm')+'.label');s.hold(0x11,False);rec('skeletonArmSelection',await c('edit.selection.get',{'context':'staging'}))
  # Shift-Tab changes focus by real input while preserving the selected rows.
  focus=[]
  for _ in range(120):
   active=s.js('document.activeElement.dataset.ttId');focus.append(active)
   if active=='cameraView.canvas':break
   s.old.key(0x09,0x10)
  rec('deleteFocusTraversal',focus);rec('deleteFocus',s.js('document.activeElement.dataset.ttId'))
  if focus[-1]!='cameraView.canvas':raise RuntimeError('Camera focus not reachable after 120 real Shift-Tab keys')
  s.old.key(0x2e);await asyncio.sleep(.5);rec('afterKeyDelete',await c('element.list',{}));s.old.key(0x5a,0x11);await asyncio.sleep(.5);rec('keyRestored',await c('element.list',{}))
 elif n==22:
  expand()
  async def rowdrag(name):
   a=point(row(name)+'.label');b=point(row('Hand')+'.label');s.move(*a);s.button(True)
   for k in range(1,13):s.move(a[0]+(b[0]-a[0])*k/12,a[1]+(b[1]-a[1])*k/12)
   await asyncio.sleep(1.05)
   rec(name+'DropMark',s.js('({cursor:getComputedStyle(document.elementFromPoint('+str(b[0])+','+str(b[1])+')).cursor,text:document.body.innerText.slice(-500),drag:[...document.querySelectorAll("[data-tt-id]")].filter(e=>/drop|drag/i.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,value:e.getAttribute("data-tt-value"),style:e.getAttribute("style")}))})'))
   await s.shot(name+'-held');s.button(False);await asyncio.sleep(.5);await s.state(name+' dropped')
  await rowdrag('Arm');await rowdrag('Leg')
 elif n==23:
  await c('anim.bone.pose.set',{'frame':12,'bones':[{'boneId':ids['Hand'],'rotation':45}]});await c('view.zoom.set',{'viewId':'cameraView','zoom':.35});await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False});await c('edit.selection.set',{'context':'staging','ids':[]});await asyncio.sleep(.8);await s.shot('before')
  rec('delete',await c('anim.bone.delete',{'boneIds':[ids['Hand']],'children':'reparent'}));ids.pop('Hand');start=time.monotonic()
  for k in range(5):await s.shot('after'+str(k));rec('captureTime'+str(k),time.monotonic()-start);await asyncio.sleep(.08)
 elif n==24:
  await arc('regression');await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False});await c('edit.selection.set',{'context':'staging','ids':[]})
  await c('anim.bone.pose.set',{'frame':24,'bones':[{'boneId':ids['Hand'],'rotation':0}]});await s.frame(1);s.click('mainToolbar.playStop')
  for k in range(4):await asyncio.sleep(.2);await s.shot('playing'+str(k));rec('playing'+str(k),await c('app.state.get',{}))
  s.click('mainToolbar.playStop');await s.frame(12);await asyncio.sleep(.5);a=await s.shot('saved');p=s.t.work/'Saved.animpkg';await c('project.saveAs',{'path':str(p),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'discard'});await c('project.open',{'path':str(p),'onUnsaved':'discard'});fresh=s.D.Cdp(s.D.CDP_PORT);s.t.cdp.call=fresh.call;await s.frame(12);await asyncio.sleep(.6);b=await s.shot('reopened');rec('savedCaptureHashes',[hashlib.sha256(a).hexdigest(),hashlib.sha256(b).hexdigest()])
  plain=(await c('element.create',{'type':'drawing','name':'Plain'}))['elementIds'][0];await c('element.drawing.create',{'elementId':plain,'name':'1','exposeFrom':1,'exposeTo':48});await c('draw.stroke.add',{'elementId':plain,'frame':12,'kind':'pencil','points':[{'x':-60,'y':-120},{'x':60,'y':-120}],'thickness':20,'colourId':'palette:"Default"/swatch:"Colour 2"'});await c('app.context.set',{'elementId':plain});await c('edit.selection.set',{'context':'staging','ids':[plain]});await s.tool('transform');await asyncio.sleep(.5);r=s.rect('cameraView.canvas');a=[r['width']/2,r['height']/2+96];await rawdrag(a,[a[0]+30,a[1]-20],'plain');rec('plainPath',await c('anim.path.get',{'nodeId':plain}))
