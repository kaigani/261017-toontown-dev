import asyncio, ctypes, io, json, math, time, sys
from PIL import ImageGrab

async def run_jobs(s,rec,clickat,el,fields):
 c=s.c;n=s.n
 async def whole(label):
  r=s.D.wintypes.RECT();s.D.u32.GetWindowRect(s.D.front(),ctypes.byref(r));im=ImageGrab.grab(bbox=(r.left,r.top,r.right,r.bottom));buf=io.BytesIO();im.save(buf,format='PNG',optimize=True);raw=buf.getvalue()
  if len(raw)>=300000:raise RuntimeError('whole-window capture exceeds evidence bound')
  (s.OUT/f'step{n}-{label}.png').write_bytes(raw);s.out.setdefault('captures',[]).append(f'step{n}-{label}.png');return raw
 s.shot=whole
 await c('project.saveAs',{'path':str(s.t.work/'Initial.animpkg'),'onExists':'overwrite'})
 if len(sys.argv)>2:
  await c('project.open',{'path':sys.argv[2],'onUnsaved':'fail'})
  els=(await c('element.list',{}))['elements'];skin=next(e['id'] for e in els if e['name']=='Skin');sk=next(e['id'] for e in els if e['type']=='skeleton');bones=[e['id'] for e in els if e['type']=='bone']
 else:
  await c('project.create',{'name':'Long skin','onUnsaved':'fail'})
  await c('app.context.set',{'frame':1})
  skin=(await c('element.create',{'type':'drawing','name':'Skin'}))['elementIds'][0]
  sk,bones=await build_fixture(s,c,skin)
  await c('project.saveAs',{'path':str(s.t.work/'LongFixture.animpkg'),'onExists':'overwrite'})
 # Reconnect the page observer after replacing the project and its large fixture.
 fresh=s.D.Cdp(s.D.CDP_PORT);s.t.cdp.call=fresh.call
 await c('app.context.set',{'frame':1})
 await c('edit.selection.set',{'context':'staging','ids':[]})
 if not any(e['name']=='Background' for e in (await c('element.list',{}))['elements']):
  await c('element.create',{'type':'drawing','name':'Background'})
 rec('fixture',{'points':4800,'bones':len(bones),'quality':'highest','loadedFromReviewOwnedSave':True})
 def ui():return s.js('({now:performance.now(),firstSeen:window.reviewFirstJob,disabled:'+el('status.jobs')+'?.disabled,window:!!'+el('jobsWindow')+',notice:'+el('cameraView.skinNotice')+'?.textContent,events:window.reviewEvents||[],rows:[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("jobsWindow.step.")).map(e=>({id:e.dataset.ttId,text:e.textContent}))})')
 s.js('window.reviewEvents=[];document.addEventListener("pointerdown",e=>window.reviewEvents.push({id:e.target.dataset.ttId,tag:e.target.tagName,trusted:e.isTrusted,t:performance.now()}),true);new MutationObserver(()=>{let e='+el('status.jobs')+';if(e&&!e.disabled&&window.reviewFirstJob===undefined)window.reviewFirstJob=performance.now()}).observe(document.body,{subtree:true,attributes:true,childList:true})')
 await c('app.context.set',{'elementId':skin,'frame':2});start=time.monotonic()
 while ui().get('disabled') and time.monotonic()-start<30:await asyncio.sleep(.02)
 rec('firstJob',ui())
 if n!=18:
  s.click('status.jobs');rec('afterJobsClick',ui());await s.shot('progress-window')
  controls=s.js('[...document.querySelectorAll("[data-tt-id]")].filter(e=>e.dataset.ttId.startsWith("jobsWindow.cancel.")).map(e=>e.dataset.ttId)')
  if not controls:raise RuntimeError('no Cancel after real jobs click: '+json.dumps(ui()))
  ident=controls[0];r=s.rect(ident);p=[r['x']+r['width']/2,r['y']+r['height']/2]
  rec('cancelHit',s.js('document.elementFromPoint('+str(p[0])+','+str(p[1])+').dataset.ttId'))
  clickat(p);clicked=time.monotonic();rec('acknowledgement',{'seconds':time.monotonic()-clicked,'ui':ui(),'cancelDisabled':s.js(el(ident)+'.disabled')});await s.shot('acknowledged');rec('ackCaptureSeconds',time.monotonic()-clicked)
  if n==16:
   # Close only the popup, then focus the Camera with a real empty-space click.
   s.click('status.jobs');r=s.rect('cameraView.canvas');clickat([r['x']+20,r['y']+20]);before=await c('app.state.get',{});s.old.key(0xBE);rec('frameKey',{'before':before,'after':await c('app.state.get',{})})
   bg=next(e['id'] for e in (await c('element.list',{}))['elements'] if e['name']=='Background');rec('renameDuringCancel',await c('element.rename',{'elementId':bg,'name':'Background renamed'}))
 while time.monotonic()-start<240:
  q=ui()
  if q.get('disabled'):break
  await asyncio.sleep(.2)
 rec('finishedAfterSeconds',time.monotonic()-start);rec('finished',ui());rec('finishedCanvas',s.canvas());rec('agentResponsive',len((await c('element.list',{}))['elements']));await s.shot('finished')
 if n==18:
  r=s.rect('cameraView.canvas');clickat([r['x']+20,r['y']+20]);before=await c('app.state.get',{});s.old.key(0xBE);rec('frameKey',{'before':before,'after':await c('app.state.get',{})});await c('anim.bone.pose.set',{'frame':3,'bones':[{'boneId':bones[300],'rotation':65}]});await asyncio.sleep(1);rec('afterPose',s.canvas());await s.shot('posed')
 # The outer fixture was replaced; outer state must use this skeleton only.
 s.ids.clear();s.ids.update(sk=sk,Bob=skin)

async def build_fixture(s,c,skin):
 await c('element.drawing.create',{'elementId':skin,'name':'1','exposeFrom':2,'exposeTo':48})
 await c('draw.stroke.add',{'elementId':skin,'frame':2,'kind':'pencil','points':[{'x':-300+600*i/4799,'y':80*math.sin(23*i/4799)} for i in range(4800)],'fit':False,'thickness':8,'colourId':'palette:"Default"/swatch:"Colour 2"'})
 sk=(await c('anim.skeleton.create',{'name':'Body','skinIds':[skin]}))['skeletonId']
 await c('anim.skeleton.set',{'skeletonId':sk,'vectorQuality':'highest','showBones':False,'showRoot':False})
 bones=[]
 for i in range(600):
  x=-3+6*i/600;b=(await c('anim.bone.create',{'skeletonId':sk,'root':{'x':x,'y':0},'tip':{'x':x+.05,'y':0}}))['boneId'];bones.append(b)
  await c('anim.bone.influence.set',{'boneId':b,'type':'elliptical','lengthRadius':.3,'widthRadius':.6})
  if i%100==0:print('long fixture',i,flush=True)
 await c('anim.bone.pose.set',{'frame':2,'bones':[{'boneId':b,'rotation':round(20*math.sin(.4*i),3)} for i,b in enumerate(bones)]})
 await c('edit.selection.set',{'context':'staging','ids':[]})
 return sk,bones
