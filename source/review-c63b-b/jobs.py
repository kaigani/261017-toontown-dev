import asyncio,json,math,time

async def run(t,n,out,rec,js,el,click,point,move,button,shot,canvas,old,D):
 c=t.cmd
 await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
 for e in (await c('element.list',{}))['elements']:
  if e['type']=='skeleton':await c('anim.skeleton.delete',{'skeletonId':e['id'],'keepSkin':False})
 for e in (await c('element.list',{}))['elements']:
  if e['type']=='drawing':await c('element.delete',{'elementIds':[e['id']]})
 await c('app.context.set',{'frame':1})
 skin=(await c('element.create',{'type':'drawing','name':'Skin'}))['elementIds'][0]
 await c('element.drawing.create',{'elementId':skin,'name':'1','exposeFrom':2,'exposeTo':48})
 await c('draw.stroke.add',{'elementId':skin,'frame':2,'kind':'pencil','points':[{'x':-300+600*i/4799,'y':80*math.sin(23*i/4799)} for i in range(4800)],'fit':False,'thickness':8,'colourId':'palette:"Default"/swatch:"Colour 2"'})
 sk=(await c('anim.skeleton.create',{'name':'Body','skinIds':[skin]}))['skeletonId']
 await c('anim.skeleton.set',{'skeletonId':sk,'vectorQuality':'highest','showBones':False,'showRoot':False})
 bones=[]
 for i in range(600):
  x=-3+6*i/600;b=(await c('anim.bone.create',{'skeletonId':sk,'root':{'x':x,'y':0},'tip':{'x':x+.05,'y':0}}))['boneId'];bones.append(b)
  await c('anim.bone.influence.set',{'boneId':b,'type':'elliptical','lengthRadius':.3,'widthRadius':.6})
  if i%100==0:print('fixture',i,flush=True)
 await c('anim.bone.pose.set',{'frame':2,'bones':[{'boneId':b,'rotation':round(20*math.sin(.4*i),3)} for i,b in enumerate(bones)]})
 await c('edit.selection.set',{'context':'staging','ids':[]})
 await c('view.active.set',{'viewId':'cameraView'})
 rec('fixture',{'points':4800,'bones':600,'quality':'highest','skin':skin,'skeleton':sk})
 def ui():
  return js('(()=>{let e='+el('status.jobs')+';let r=e?.getBoundingClientRect();return {now:performance.now(),firstSeen:window.reviewJobStarted,disabled:e?.disabled,text:e?.textContent,expanded:e?.getAttribute("aria-expanded"),window:!!'+el('jobsWindow')+',notice:'+el('cameraView.skinNotice')+'?.textContent,rect:r?.toJSON(),focus:document.activeElement?.dataset.ttId,events:window.reviewInput??[]}})()')
 js('window.reviewInput=[];for(let k of ["pointerdown","pointerup","click"]){document.addEventListener(k,e=>{window.reviewInput.push({type:k,id:e.target?.dataset?.ttId,tag:e.target?.tagName,x:e.clientX,y:e.clientY,trusted:e.isTrusted,time:performance.now(),jobsRect:'+el('status.jobs')+'?.getBoundingClientRect().toJSON()});},{capture:true,passive:true})}')
 js('new MutationObserver(()=>{let e='+el('status.jobs')+';if(e&&!e.disabled&&window.reviewJobStarted===undefined)window.reviewJobStarted=performance.now()}).observe(document.body,{attributes:true,childList:true,subtree:true})')
 await c('app.context.set',{'elementId':skin,'frame':2});started=time.monotonic();pending=[];job=None
 try:
  while time.monotonic()-started<90:
   s=ui()
   if not s.get('disabled'):break
   await asyncio.sleep(.03)
  rec('beforeClick',ui());rec('clickSeconds',time.monotonic()-started)
  if ui().get('disabled'):
   rec('notStartedApp',await c('app.state.get',{}));rec('notStartedCanvas',canvas());rec('notStartedJobs',await c('job.list',{}));await shot('not-started')
  # Coordinates and enablement are checked immediately before physical input.
  click('status.jobs');rec('afterPointer',ui());rec('openedByPointer',ui()['window']);rec('secondsAfterPointer',time.monotonic()-started)
  if n==22:
   rec('editDuringJob',await old.e.run_cmd(t.s,'draw.stroke.add',{'elementId':skin,'frame':2,'kind':'pencil','points':[{'x':0,'y':0},{'x':1,'y':0}],'thickness':2,'colourId':'palette:"Default"/swatch:"Colour 2"'}))
   rec('pendingCanvas',canvas());await shot('pending');rec('pendingUI',ui())
  else:
   rec('pendingCanvas',canvas());await shot('pending');rec('pendingUI',ui())
  if not ui()['window']:
   # The segment may move while the agent description changes. Establish focus
   # explicitly, as the builder does; the first pointer's actual target is kept.
   js(el('status.jobs')+'.focus()');old.key(0x20);rec('afterSpace',ui())
  cancels=js('[...document.querySelectorAll(`[data-tt-id^="jobsWindow.cancel."]`)].map(e=>e.dataset.ttId)')
  if not cancels:
   await asyncio.sleep(.1);cancels=js('[...document.querySelectorAll(`[data-tt-id^="jobsWindow.cancel."]`)].map(e=>e.dataset.ttId)')
  rec('cancelControls',cancels)
  if cancels:
   ident=cancels[0];job=ident.split('jobsWindow.cancel.',1)[1];rec('beforeCancel',ui())
   rec('cancelGeometry',js('(()=>{let e='+el(ident)+';let r=e.getBoundingClientRect();let h=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);let ancestors=[];for(let p=e;p;p=p.parentElement){let s=getComputedStyle(p);ancestors.push({tag:p.tagName,class:p.className,overflow:s.overflow,rect:p.getBoundingClientRect().toJSON()})}return {cancelRect:r.toJSON(),hit:h?.dataset.ttId??h?.tagName,windowRect:'+el('jobsWindow')+'.getBoundingClientRect().toJSON(),ancestors}})()'))
   # Establish the real pointer failure at the enabled Cancel's actual centre.
   g=out['cancelGeometry'];r=g['cancelRect'];move(r['x']+r['width']/2,r['y']+r['height']/2);button(True);button(False);await asyncio.sleep(.03);rec('afterCancelPointer',ui())
   if ui().get('notice')!='Skin deformation cancelled':
    rec('cancelFallback','Builder path: focus the clipped Cancel, then physical Space; pointer cancellation did not reach the control')
    js(el(ident)+'.focus()');old.key(0x20)
   rec('cancelSeconds',time.monotonic()-started)
  else:
   jobs=await c('job.list',{});rec('jobsWithoutWindow',jobs)
   for j in jobs:
    if j['state'] in ('running','queued'):job=j['jobId'];rec('emergencyCancel',await c('job.cancel',{'jobId':job}))
  for _ in range(150):
   s=ui()
   if s.get('notice')=='Skin deformation cancelled':break
   await asyncio.sleep(.1)
  rec('cancelledUI',ui());rec('cancelledCanvas',canvas());await shot('cancelled');rec('pageAnswered',js('document.readyState'))
 finally:
  if job:
   try:await c('job.cancel',{'jobId':job})
   except Exception:pass
