import asyncio,hashlib,sys

async def run_regression(s,rec,held,raster,pose,bare,expand,key):
 c=s.c;ids=s.ids
 await s.tool('boneCreate');a=s.body('Leg');a=[a[0]-90,a[1]+20];await held(a,[a[0]+70,a[1]-30],'creator')
 await s.tool('boneInverse');await s.select('Finger');a=s.bone('Finger')['tip'];await held(a,[a[0]-40,a[1]-60],'inverse')
 await s.tool('boneManipulate');await s.select('Hand');a=s.body('Hand');await held(a,[a[0]+20,a[1]-30],'escape',escape=True)
 await pose(60);await bare(.5);await c('anim.bone.pose.set',{'frame':24,'bones':[{'boneId':ids['Hand'],'rotation':0}]});await s.frame(1);s.click('mainToolbar.playStop')
 for k in range(4):
  await asyncio.sleep(.2);await s.shot('playing'+str(k));rec('playing'+str(k),s.canvas())
 s.click('mainToolbar.playStop');await s.frame(12);await raster('saved')
 a=await s.shot('saved-camera');p=s.t.work/'Saved.animpkg';await c('project.saveAs',{'path':str(p),'onExists':'overwrite'});await c('project.close',{'onUnsaved':'discard'});await c('project.open',{'path':str(p),'onUnsaved':'discard'});fresh=s.D.Cdp(s.D.CDP_PORT);s.t.cdp.call=fresh.call;await s.frame(12);await asyncio.sleep(.8);b=await s.shot('reopened-camera');rec('saveHashes',[hashlib.sha256(a).hexdigest(),hashlib.sha256(b).hexdigest()])
 expand();s.click('timeline.row.'+ids['sk']+'.label');s.hold(0x10,True);s.click('timeline.row.'+ids['Background']+'.label');s.hold(0x10,False)
 rec('mixedSelection',await c('edit.selection.get',{'context':'staging'}));rec('beforeDelete',await c('element.list',{}))
 r=s.rect('timeline.row.'+ids['sk']+'.label');s.move(r['x']+r['width']/2,r['y']+r['height']/2);s.D.front();s.D.u32.mouse_event(8,0,0,0,0);s.D.front();s.D.u32.mouse_event(16,0,0,0,0);await asyncio.sleep(.3);s.click('timeline.rowMenu.timeline.row.delete');await asyncio.sleep(.5);rec('deleted',await c('element.list',{}));key(0x5a,0x11);await asyncio.sleep(.5);rec('undoRestored',await c('element.list',{}))
 from jobs import run_jobs
 def clickat(p):s.move(*p);s.button(True);s.button(False)
 def el(i):
  import json
  return 'document.querySelector('+json.dumps('[data-tt-id="'+i+'"]')+')'
 # The long fixture replaces the rig only after all rig regression cases.
 original=s.n;s.n=15
 try:await run_jobs(s,rec,clickat,el,None)
 finally:s.n=original
