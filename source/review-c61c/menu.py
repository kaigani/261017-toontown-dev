import asyncio,ctypes,json,time
async def check(t,n,D,old):
 out={'step':n,'stops':[]};c=t.cmd
 try:
  await c('project.create',{'name':'MenuReview','onUnsaved':'fail'});await asyncio.sleep(2);t.cdp=D.Cdp(D.CDP_PORT)
  def move(x,y):
   D.front();p=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(p))
   for i in range(1,9):D.front();D.u32.SetCursorPos(round(p.x+(x-p.x)*i/8),round(p.y+(y-p.y)*i/8));time.sleep(.025)
  def at(menu,i):
   h=D.front();r=D.wintypes.RECT()
   if not D.u32.GetMenuItemRect(h,menu,i,ctypes.byref(r)):raise RuntimeError('missing menu rectangle')
   move((r.left+r.right)//2,(r.top+r.bottom)//2)
  def click():
   D.front();D.e6._send_button(True);time.sleep(.06);D.front();D.e6._send_button(False)
  async def stop(label):
   await asyncio.sleep(1.5)
   kernel=await c('ui.statusBar.get',{});await asyncio.sleep(.5)
   drawn=None if n==9 and 'escape' not in label else t.cdp.js("document.querySelector('[data-tt-id=\"status.description\"]')?.textContent")
   out['stops'].append({'at':label,'kernel':kernel,'drawn':drawn})
   if n in (8,81) and not label.startswith('choose'):
    clip=t.cdp.js('({x:0,y:innerHeight-24,width:Math.min(innerWidth,700),height:24,scale:1})');raw=t.cdp.call('Page.captureScreenshot',{'format':'png','clip':clip})['result']['data'];print('STATUS '+label,flush=True);print('REVIEW_IMAGE:'+raw,flush=True)
  h=D.front();bar=D.u32.GetMenu(h);labels=D.menu_labels(bar);out['menus']=labels;view=D.u32.GetSubMenu(bar,labels.index('View'));items=D.menu_labels(view);out['viewItems']=items
  if n==9:
   old.key(0x12)
   for i in range(labels.index('View')):old.key(0x27)
   old.key(0x28)
   for k in range(8):await stop('keyboard item '+str(k));old.key(0x28)
   old.key(0x1b);old.key(0x1b);await stop('keyboard escape');return out
  for close in (() if n==81 else ('escape','outside','choose')):
   at(bar,labels.index('View'));click();await asyncio.sleep(.4)
   at(view,items.index('Status Bar'));await stop(close+' enabled Status Bar')
   sep=next((i for i,x in enumerate(items) if not x or x=='separator'),None)
   if sep is not None:at(view,sep);await stop(close+' separator')
   at(view,items.index('Staging Display'));await stop(close+' submenu header');await asyncio.sleep(.7)
   sub=D.u32.GetSubMenu(view,items.index('Staging Display'));subitems=D.menu_labels(sub);out['submenu']=subitems
   at(sub,subitems.index('Effects in Views'));await stop(close+' disabled Effects in Views')
   if close=='escape':old.key(0x1b);old.key(0x1b);old.key(0x1b)
   elif close=='outside':
    r=t.cdp.js("document.querySelector('[data-tt-id=\"status.description\"]').getBoundingClientRect().toJSON()");o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o));ratio=t.cdp.js('devicePixelRatio');move(o.x+(r['x']+10)*ratio,o.y+(r['y']+5)*ratio);click()
   else:
    old.key(0x1b);at(view,items.index('Status Bar'));click()
   await stop(close+' closed');await c('ui.statusBar.set',{'visible':True})
  out['toolbarIds']=t.cdp.js("[...document.querySelectorAll('button[data-tt-id]')].filter(e=>e.closest('[role=toolbar]')).map(e=>({id:e.dataset.ttId,title:e.title,rect:e.getBoundingClientRect().toJSON()}))")
  if n in (8,81):
   t.cdp.js("window.reviewHover=[];window.addEventListener('pointerover',e=>window.reviewHover.push(e.target?.closest('[data-tt-id]')?.dataset.ttId),true)")
   if n==81:
    q=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(q));move(q.x+600,q.y+400);click();await asyncio.sleep(.4)
   ratio=t.cdp.js('devicePixelRatio');o=D.wintypes.POINT();D.u32.ClientToScreen(h,ctypes.byref(o))
   b=out['toolbarIds'][0]['rect'];move(o.x+(b['x']+b['width']/2)*ratio,o.y+(b['y']+b['height']/2)*ratio);await stop('toolbar Grid')
   q=D.wintypes.POINT();D.u32.GetCursorPos(ctypes.byref(q));D.u32.ScreenToClient(h,ctypes.byref(q));out['toolbarPointer']={'x':q.x/ratio,'y':q.y/ratio,'hit':t.cdp.js("(()=>{let e=document.elementFromPoint(%s,%s)?.closest('[data-tt-id]');return e?{id:e.dataset.ttId,title:e.title,disabled:e.disabled}:null})()"%(q.x/ratio,q.y/ratio))}
   move(o.x+700*ratio,o.y+500*ratio);await stop('nothing');out['hoverEvents']=t.cdp.js('window.reviewHover')
 except Exception as ex:out['error']=str(ex)
 return out
