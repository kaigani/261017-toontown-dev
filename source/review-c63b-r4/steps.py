import asyncio, io, json, math
from types import SimpleNamespace
import numpy as np
from PIL import Image
from scipy.spatial import cKDTree

async def run(env):
 s=SimpleNamespace(**env); c=s.c; ids=s.ids; n=s.n
 def rec(k,v): s.out[k]=v; return v
 def key(v,*mods):
  for k in (*mods,v):s.hold(k,True)
  for k in reversed((*mods,v)):s.hold(k,False)
 def image(label): return np.array(Image.open(s.OUT/f'step{n}-{label}.png').convert('RGB')).astype(int)
 def difference(a,b):
  d=np.max(abs(image(a)-image(b)),axis=2); yy,xx=np.where(d>0)
  return {'changedPixels':int(len(xx)), 'maxChannel':int(d.max()), 'bounds':None if not len(xx) else [int(xx.min()),int(yy.min()),int(xx.max()),int(yy.max())]}
 async def held(a,b,label,escape=False,arc=None):
  await s.shot(label+'-before')
  async def mid():
   await asyncio.sleep(1.1);await s.shot(label+'-held');rec(label+'Held',s.canvas())
   if escape:
    key(0x1b);await asyncio.sleep(.7);await s.shot(label+'-escaped');await s.state(label+' escaped while held')
  await s.drag(a,b,during=mid,arcRoot=arc)
  await s.shot(label+'-released');rec(label+'Released',s.canvas())
  rec(label+'Difference',difference(label+'-held',label+'-released'))
  rec(label+'PreviewChange',difference(label+'-before',label+'-held'))
 async def selected(tool,name):
  await s.tool(tool);await s.select(name)
  await c('edit.selection.set',{'context':'staging','ids':[ids[name],ids['Bob']]})
  await asyncio.sleep(.8)
 def bend():
  a=s.body('Hand');r=s.bone('Hand')['root'];b=[r[0]+math.dist(a,r)*math.cos(math.pi/6),r[1]-math.dist(a,r)*math.sin(math.pi/6)]
  return a,b,r
 async def edge(label,fill_label=None):
  # Independent image-only comparison: fill-only upper/lower silhouettes against
  # the blue selection ink captured while held. Ten columns across the bent half.
  await c('drawAid.selectionDisplay.set',{'boxHighlighting':False,'outlineOnSelection':False})
  await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False})
  await asyncio.sleep(.8);await s.shot(label+'-fill')
  a=image(fill_label or label+'-fill');h=image(label+'-held');grey=np.max(abs(a-147),axis=2)<=3
  blue=(h[:,:,2]>h[:,:,0]+35)&(h[:,:,2]>h[:,:,1]+5)
  yy,xx=np.where(blue);tree=cKDTree(np.c_[xx,yy]);gy,gx=np.where(grey)
  samples=[]
  for j,x in enumerate(np.linspace(np.quantile(gx,.48),np.quantile(gx,.92),10).astype(int)):
   ys=np.where(grey[:,x])[0]
   if not len(ys):raise RuntimeError('no fill at measurement column')
   y=int(ys.min() if j%2==0 else ys.max());d,idx=tree.query([int(x),y])
   samples.append({'fillEdge':[int(x),y],'outlinePixel':[int(xx[idx]),int(yy[idx])],'distance':float(d)})
  rec(label+'Edge',{'samples':samples,'maximumDistance':max(x['distance'] for x in samples)})
  # Restore visibility by undoing only the inspection toggle, so a subsequent
  # single Undo still addresses the tested drag rather than this capture aid.
  await c('edit.undo',{})
  await c('drawAid.selectionDisplay.set',{'boxHighlighting':True,'outlineOnSelection':True})
  await asyncio.sleep(.8)
 await c('drawAid.selectionDisplay.set',{'boxHighlighting':True,'outlineOnSelection':True})
 if n==1:
  await selected('boneManipulate','Hand');a,b,r=bend()
  await held(a,b,'manipulator',arc=r);await s.state('committed');await edge('manipulator')
 elif n==2:
  await selected('boneManipulate','Hand');await s.state('before escape')
  a,b,r=bend();await held(a,b,'escape',True,r);await s.state('after escape')
  rec('escapeRestoration',difference('escape-before','escape-escaped'))
  a,b,r=bend();await held(a,b,'second',arc=r);await s.state('after second')
  key(0x5a,0x11);await asyncio.sleep(.8);await s.shot('undo');await s.state('after undo')
  rec('undoRestoration',difference('escape-before','undo'))
 elif n==3:
  await c('edit.selection.set',{'context':'staging','ids':[]})
  await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':False,'showRoot':False})
  await asyncio.sleep(.8);await s.shot('rest-fill')
  await c('anim.skeleton.set',{'skeletonId':ids['sk'],'showBones':True,'showRoot':True})
  await selected('boneSetup','Hand');a=s.bone('Hand')['tip'];await held(a,[a[0]+35,a[1]-45],'setup');await s.state('setup committed')
  # Setup changes weights: held must remain aligned at its previous drawing.
  rec('setupHeldRest',difference('setup-before','setup-held'))
  # Save a second held-pose image from the release for the independent edge check.
  (s.OUT/f'step{n}-setup-after-held.png').write_bytes((s.OUT/f'step{n}-setup-released.png').read_bytes())
  await edge('setup','rest-fill')
  await edge('setup-after')
  key(0x5a,0x11);await asyncio.sleep(.8)
  await selected('boneInverse','Finger');a=s.bone('Finger')['tip'];await held(a,[a[0]-40,a[1]-60],'inverse');await s.state('inverse committed');await edge('inverse')
  key(0x5a,0x11);await asyncio.sleep(.8)
  await selected('boneForward','Hand');a=s.body('Hand');r=s.bone('Hand')['root'];await held(a,[a[0]-10,a[1]-40],'forward',arc=r);await s.state('forward committed');await edge('forward')
 elif n==4:
  await s.tool('select');await c('edit.selection.set',{'context':'staging','ids':[ids['Bob']]});await asyncio.sleep(.8)
  cf=s.canvas()['cameraFrame'];a=[(cf[0][0]+cf[1][0])/2-140,(cf[0][1]+cf[1][1])/2+12]
  await held(a,[a[0]+60,a[1]],'select');await s.state('select committed')
  key(0x5a,0x11);await asyncio.sleep(.8)
  pg=(await c('element.create',{'type':'peg','name':'Path'}))['elementIds'][0]
  await c('anim.path.set',{'nodeId':pg,'points':[{'kind':'key','frame':1,'x':-1,'y':-1,'z':0},{'kind':'key','frame':12,'x':0,'y':-1,'z':0},{'kind':'key','frame':24,'x':1,'y':-1,'z':0}]})
  await c('app.context.set',{'elementId':pg,'frame':12});await c('edit.selection.set',{'context':'staging','ids':[pg]})
  await c('anim.node.pathDisplay.set',{'nodeIds':[pg],'visible':True});await s.tool('motion');await asyncio.sleep(.8)
  rec('motionBefore',s.canvas());p=next(p for p in s.canvas()['motionPoints'] if p['nodeId']==pg and p.get('frame')==12)
  await held(p['at'],[p['at'][0]+45,p['at'][1]-25],'motion');rec('pathAfter',await c('anim.path.get',{'nodeId':pg}))
  await s.tool('boneManipulate');await s.select('Hand');await asyncio.sleep(.8)
  a,b,r=bend();await held(a,b,'bone-only',arc=r);await s.state('bone only committed')
 else:raise ValueError(n)
