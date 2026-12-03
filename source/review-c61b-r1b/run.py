import asyncio,sys,json,ctypes,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'source/review-c52b'))
import live as old
D=old.d
async def test(t,n):
 c=t.cmd; out={'step':n,'checks':[]}
 async def snap(label):
  r={'label':label}
  for cmd,p in [('anim.node.get',{'nodeId':els['Alice']}),('anim.key.list',{'nodeId':els['Alice']}),('anim.hierarchy.get',{}),('anim.display.get',{}),('anim.view.get',{'viewId':'cameraView'}),('edit.history.get',{'limit':5}),('edit.selection.get',{}),('app.state.get',{}),('anim.evaluate',{'nodeIds':list(els.values()),'frames':[1,6,12],'include':['world']})]:r[cmd]=await c(cmd,p)
  r['pegKeys']=await c('anim.key.list',{'nodeId':els['Peg-A']});out['checks'].append(r)
 async def menu(label,root='Animation'):
  old.key(0x1b);old.key(0x1b);D.front();out.setdefault('menus',[]).append({'label':label,'enabled':D.native_enabled([root,label])});D.choose_menu([root,'Select',label[7:]] if label.startswith('Select ') else [root,'Stretch' if label=='Stretch...' else label]);await asyncio.sleep(.8)
 async def select(name):
  await c('app.context.set',{'elementId':els[name],'frame':1});await c('edit.selection.set',{'context':'staging','ids':[els[name]]});await c('edit.selection.set',{'context':'timeline','ids':[els[name]]});await asyncio.sleep(.6)
 def scene():return t.cdp.js("window.__TAURI_INTERNALS__.invoke('canvas_scene',{json:JSON.stringify({viewId:'cameraView'})}).then(x=>JSON.parse(typeof x==='string'?x:new TextDecoder().decode(x)))")['scene']
 def tree():return t.cdp.js("[...document.querySelectorAll('[data-tt-id]')].filter(e=>/properties|Menu|slot|cameraView/.test(e.dataset.ttId)).map(e=>({id:e.dataset.ttId,text:e.children.length?null:e.textContent,value:e.value,checked:e.checked,disabled:e.disabled,title:e.title}))")
 try:
  await c('project.create',{'name':'C61BPartB','onUnsaved':'fail'});els={}
  found=await c('doc.object.find',{'type':'element','name':'Drawing'})
  for it in found.get('items',found.get('matches',[])):await c('element.delete',{'elementIds':[it['id']]})
  for name,typ in [('Peg-A','peg'),('Bob','drawing'),('Alice','drawing')]:els[name]=(await c('element.create',{'type':typ,'name':name}))['elementIds'][0]
  await c('element.parent.set',{'elementIds':[els['Bob']],'parentId':els['Peg-A']})
  for name in ('Bob','Alice'):
   await c('element.drawing.create',{'elementId':els[name],'name':'1','exposeFrom':1,'exposeTo':24})
   await c('draw.stroke.add',{'elementId':els[name],'frame':1,'kind':'brush','points':[{'x':-100,'y':-50},{'x':100,'y':50}],'pen':{'tipShape':'round','minSize':5,'maxSize':5,'tipAngle':0}})
  await c('anim.transform.set',{'nodeIds':[els['Alice']],'target':'static','position':{'x':3,'y':0,'z':0}})
  await c('element.timing.set',{'elementIds':[els['Peg-A']],'duration':24})
  for f,x in [(1,0),(12,2)]:await c('anim.transform.set',{'nodeIds':[els['Peg-A']],'target':'key','frame':f,'position':{'x':x,'y':0,'z':0}})
  await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['properties'],'current':'properties','size':340}],'bottom':[{'tabs':['timeline'],'current':'timeline','size':220}]},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
  await c('anim.tool.set',{'tool':'select'});await select('Alice');await asyncio.sleep(2);t.cdp=D.Cdp(D.CDP_PORT);D.front();await snap('fixture')
  if n==1:
   await menu('Flip Horizontal');await snap('staticFlip');await c('anim.tool.set',{'tool':'transform'});await c('app.context.set',{'frame':6});await menu('Flip Horizontal');await snap('keyFlip')
  if n==2:
   for label in ['Move Forward','Move Backward','Move Backward']:await menu(label);await snap(label)
   out['keymap']=await c('keymap.list',{})
   for direction,keys in [('forward','Ctrl+Alt+Up'),('backward','Ctrl+Alt+Down')]:await c('keymap.set',{'commandId':'anim.depth.move','params':{'direction':direction},'keys':keys,'context':'global'})
   for vk in [0x26,0x28]:old.key(vk,0x11,0x12);await asyncio.sleep(.6);await snap('CtrlAlt'+str(vk))
  if n==3:
   await menu('Add Parent Peg');await snap('parent');await select('Alice');await menu('Detach from Parent');await snap('detach');await menu('Attach to Next Object');await snap('noTarget');out['noTargetStatus']=await c('ui.statusBar.get',{});out['noTargetUI']=t.cdp.js('document.body.innerText.slice(-1500)');els['AttachPeg']=(await c('element.create',{'type':'peg','name':'AttachPeg'}))['elementIds'][0];await select('Alice');await menu('Attach to Next Object');await snap('attach');out['attachStatus']=await c('ui.statusBar.get',{});out['attachUI']=t.cdp.js('document.body.innerText.slice(-1200)')
  if n==4:
   await select('Bob')
   for label in ['Select Parent','Select Children','Select First Child']:await menu(label);await snap(label)
   await select('Peg-A')
   for label in ['Select Previous Sibling','Select Next Sibling']:await menu(label);await snap(label)
  if n==5:
   out['pathsOff']=scene()['staging']
   for label in ['Show All Pegs','Pivot Path','Peg Ghosts','Element Arms','Frame Markers']:
    D.choose_menu(['View','Staging Display',label]);await asyncio.sleep(.6);await snap(label);a=D.native_item(['View','Staging Display',label]);out.setdefault('marks',[]).append({'label':label,'checked':bool(D.u32.GetMenuState(a[0],a[1],0x400)&8)});out['pathsOn']=scene()['staging']
  if n==6:
   await c('view.zoom.set',{'viewId':'cameraView','zoom':0.5})
   await c('anim.display.allPegs.set',{'enabled':True});await c('anim.display.frameMarkers.set',{'enabled':True});await asyncio.sleep(1)
   sc=scene();out['geometry']=sc['staging'];out['camera']=sc['camera']
   def point(at):
    a,b,cc,dd,e,f=sc['camera']['cameraToView'];r=t.cdp.js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getBoundingClientRect().toJSON()");return [r['x']+a*at[0]+cc*at[1]+e,r['y']+b*at[0]+dd*at[1]+f]
   def move(pt):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));ratio=t.cdp.js('devicePixelRatio');D.u32.SetCursorPos(int(o.x+pt[0]*ratio),int(o.y+pt[1]*ratio))
   marker=next(m for m in sc['staging']['markers'] if m['nodeId']==els['Peg-A'] and m['frame']==6);pt=point(marker['at']);move(pt);D.e6._send_button(True);D.e6._send_button(False);await asyncio.sleep(.8);await snap('tick6')
   await c('anim.transform.set',{'nodeIds':[els['Bob']],'target':'static','position':{'y':1}})
   await c('anim.display.pegGhosts.set',{'enabled':True});await asyncio.sleep(1);sc=scene();out['ghostGeometry']=sc['staging'];out['bobBefore']=await c('anim.node.get',{'nodeId':els['Bob']});await snap('beforeGhost')
   g=sc['staging']['ghosts'][0];pt=point(g['points'][len(g['points'])//3]);move(pt);D.e6._send_button(True)
   for i in range(1,6):move([pt[0]+80*i/5,pt[1]-40*i/5]);time.sleep(.15)
   D.e6._send_button(False);await asyncio.sleep(1);out['bobAfter']=await c('anim.node.get',{'nodeId':els['Bob']});await snap('ghostDrag')
  if n==7:
   t.click('properties.page.element');await asyncio.sleep(.8);out['fields']=tree()
   for field,value,enter in [('rotation','30',True),('skew','95',True),('scaleEW','2',True),('offsetEW','5',False)]:
    if field=='scaleEW':t.click('properties.element.keepProportions');await asyncio.sleep(.5)
    t.click('properties.element.'+field);old.key(0x41,0x11);old.text(value)
    old.key(0x0d) if enter else t.click('properties.element.rotation')
    await asyncio.sleep(.8);await snap(field);out[field+'UI']=tree();out[field+'Text']=t.cdp.js('document.body.innerText.slice(-5000)')
  if n==8:
   await select('Peg-A');await c('element.timing.set',{'elementIds':[els['Peg-A']],'duration':12});await snap('duration12');await menu('Stretch...');out['dialog']=tree();t.click('animStretch.value');old.key(0x41,0x11);old.text('23');t.click('animStretch.submit');await asyncio.sleep(.8);await snap('stretch');await menu('Stretch...');t.click('animStretch.cancel');await snap('cancel')
  if n==9:
   await c('anim.display.allPegs.set',{'enabled':False});await c('anim.node.pathDisplay.set',{'nodeIds':[els['Peg-A']],'visible':False});await asyncio.sleep(.6);out['pathsBefore']=scene()['staging']['paths']
   t.click('timeline.row.'+els['Peg-A']+'.path');await asyncio.sleep(.8);out['pathsAfter']=scene()['staging']['paths'];await snap('pathSwitch')
   t.click('cameraView.slot');await asyncio.sleep(.6);await snap('slotB');t.click('cameraView.type.top');await asyncio.sleep(.6)
   r=t.rect('cameraView.canvas');h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));D.u32.SetCursorPos(int(o.x+r['x']*r['dpr']),int(o.y+r['y']*r['dpr']));D.u32.mouse_event(0x800,0,0,120,0);await asyncio.sleep(.8);await snap('topZoom')
   t.click('cameraView.slot');await asyncio.sleep(.8);await snap('restoreA');t.click('cameraView.slot');await asyncio.sleep(.8);await snap('restoreB')
   await select('Peg-A');await menu('Reset');await snap('reset');out['pegAfterReset']=await c('anim.node.get',{'nodeId':els['Peg-A']})
  if n==10:
   await select('Bob');r=t.rect('cameraView.canvas');h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));D.right_click_screen(o.x+r['x']*r['dpr'],o.y+r['y']*r['dpr']);await asyncio.sleep(.7);out['contextMenu']=tree();out['menuInventory']=t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"cameraView.sceneMenu.\"]')].map(e=>({id:e.dataset.ttId,text:e.textContent,disabled:e.getAttribute('aria-disabled'),title:e.title}))");t.click('cameraView.sceneMenu.lock');await asyncio.sleep(.5);out['lockedBob']=await c('element.get',{'elementId':els['Bob']});out['lockedAlice']=await c('element.get',{'elementId':els['Alice']});await snap('lock');await c('element.lock.set',{'locked':True,'apply':'all'});D.front();D.right_click_screen(o.x+r['x']*r['dpr'],o.y+r['y']*r['dpr']);await asyncio.sleep(.7);t.click('cameraView.sceneMenu.unlockAll');await asyncio.sleep(.7);out['unlocked']={name:await c('element.get',{'elementId':ident}) for name,ident in els.items()};await snap('unlockAll')
  out['finalUI']=tree()
 except Exception as ex:out['error']=str(ex);print('ERROR',str(ex),flush=True)
 finally:
  p=ROOT/'reviews/evidence/M6-C6.1b-r1b/review'/('step%d.json'%n);p.write_text(json.dumps(out,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n');print('saved',n,p.stat().st_size,flush=True)
old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
