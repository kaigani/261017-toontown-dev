from pathlib import Path
r=Path(__file__).resolve().parents[2]
p=r/'source/review-c62b-r4'
(p/'bootstrap.py').write_text((r/'source/review-c62b-r3/bootstrap.py').read_text().replace('review-c62b-r3/runtime','review-c62b-r4/runtime'),encoding='utf-8',newline='\n')
s=(r/'source/review-c62b-r3/live.py').read_text()
start=s.index('  if n==1:\n')
end=s.index('  else:raise RuntimeError',start)
branches='''  if n==1:
   await choose('functionEditor.channel','position');await choose('functionEditor.projection','x');await select(10);await snap('key10');await typed('frame',12);await snap('frame12')
  elif n in [2,3]:
   await select(10);a=point(10);b=point(20);await drag(a,[a[0]+(b[0]-a[0])/2,a[1]],0x10);await snap('drag15')
   if n==3:
    old.key(0x5a,0x11);await asyncio.sleep(.5);await snap('real undo');old.key(0x59,0x11);await asyncio.sleep(.5);await snap('real redo')
  elif n==4:
   await select(10);await snap('selected10');await c('anim.key.move',{'nodeId':pg,'fromFrame':10,'toFrame':14,'channels':['rotation']});await asyncio.sleep(.6);await snap('agent14')
  elif n==5:
   await choose('functionEditor.channel','position');await choose('functionEditor.projection','x')
   await c('window.panel.set',{'panelId':'properties','visible':True});await c('view.zoom.set',{'viewId':'cameraView','zoom':.25});await asyncio.sleep(.5)
   click('animationTools.motion');q=json.loads(js('document.querySelector(\'[data-tt-id="cameraView.canvas"]\').getAttribute("data-tt-value")'))
   k=next(k for k in q['motionPoints'] if k['frame']==10 and k['kind']=='key');r=rect('cameraView.canvas');a=[r['x']+k['at'][0],r['y']+k['at'][1]];await drag(a,a)
   click('properties.motionPoint.frame');old.key(0x41,0x11);old.key(0x31);old.key(0x33);old.key(0x0d);await asyncio.sleep(.6);await snap('motion13')
  elif n in [6,7,8]:
   def screen_click(x,y):
    h=D.front();o=D.wintypes.POINT(0,0);D.u32.ClientToScreen(h,ctypes.byref(o));move((x-o.x)/out['dpr'],(y-o.y)/out['dpr']);button(True);button(False);time.sleep(.25)
   D.click_screen=screen_click
   async def press(panel,ident):
    await c('window.panel.set',{'panelId':panel,'visible':True});await asyncio.sleep(.5);click(ident)
   async def zoom(label,key=False):
    async def z():return {'editor':await c('anim.functionEditor.get',{}),'camera':await c('view.transform.get',{'viewId':'cameraView'}),'top':await c('view.transform.get',{'viewId':'topView'}),'timeline':await c('timeline.view.set',{})}
    b=await z()
    if key:old.key(0xBB,0x11)
    else:D.choose_menu(['View','Zoom In'])
    await asyncio.sleep(.5);out.setdefault('zooms',[]).append({'label':label,'before':b,'after':await z()})
   if n==6:
    await press('functionEditor','functionEditor.plot');await zoom('editor');await press('cameraView','cameraView.canvas');await zoom('camera')
   elif n==7:
    await press('cameraView','cameraView.canvas');await press('functionEditor','functionEditor.plot');await zoom('camera then editor');await press('topView','topView.canvas');await zoom('top');await press('functionEditor','functionEditor.plot');await zoom('top then editor')
   else:
    await press('timeline','timeline.tracks');await zoom('timeline');await press('cameraView','cameraView.canvas');await zoom('camera key',True)
  elif n==9:
   await select(10);a=point(10);await drag(a,[a[0],a[1]-20]);await snap('value drag')
   a=point(10);b=point(20);p=[(a[0]+b[0])/2,(a[1]+b[1])/2];await drag(p,p,0x12);await snap('alt add');old.key(0x2e);await asyncio.sleep(.5);await snap('delete')
   click('functionEditor.syncFrame');click('timeline.showAll');r=rect('timeline.ruler');a=[r['x']+19*16+8,r['y']+r['height']/2];await drag(a,a);await snap('sync20')
   click('animationTools.select');r=rect('cameraView.canvas');a=[r['right']-25,r['y']+25];await drag(a,a);await snap('empty select')
   click('animationTools.grabber');out['panBefore']=await c('view.transform.get',{'viewId':'cameraView'});await drag(a,[a[0]-40,a[1]+30]);out['panAfter']=await c('view.transform.get',{'viewId':'cameraView'})
'''
# Keep Python quoting in the Camera diagnostics expression unambiguous.
branches=branches.replace("js('document.querySelector('[data-tt-id=\"cameraView.canvas\"]').getAttribute(\"data-tt-value\")')",'js(\'document.querySelector("[data-tt-id=\\"cameraView.canvas\\"]").getAttribute("data-tt-value")\')')
s=s[:start]+branches+s[end:]
s=s.replace('review-c62b-r3','review-c62b-r4').replace('M6-C6.2b-r3','M6-C6.2b-r4')
(p/'live.py').write_text(s,encoding='utf-8',newline='\n')
