import json,math
from pathlib import Path
from PIL import Image
OUT=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r1b';d=json.loads((OUT/'step27.json').read_text())
def inv(m,x,y):
 a,b,c,e,tx,ty=m;det=a*e-b*c;x-=tx;y-=ty;return [(e*x-c*y)/det,(-b*x+a*y)/det]
def expected(m,p):
 u=max(0,min(1,inv(m,*p)[0]));return [round(255*(1-u)),0,round(255*u)]
def at(m,u,v):return [m[0]*u+m[2]*v+m[4],m[1]*u+m[3]*v+m[5]]
bm=d['beforeMapping']['matrix'];vm=d['linear-held']['mapping'];det=vm[0]*vm[3]-vm[1]*vm[2]
def delta(x,y):return [(vm[3]*x-vm[2]*y)/det,(-vm[1]*x+vm[0]*y)/det]
S=at(bm,0,.5);E=at(bm,1,.5);dv=delta(40,-30);X=[E[k]+dv[k]-S[k] for k in (0,1)];ratio=math.hypot(bm[2],bm[3])/math.hypot(bm[0],bm[1]);hand=-1 if bm[0]*bm[3]-bm[1]*bm[2]<0 else 1;Y=[-hand*X[1]*ratio,hand*X[0]*ratio];heldExpected=X+Y+[S[k]-Y[k]/2 for k in (0,1)];axisExpected=heldExpected.copy();dv=delta(30,10);axisExpected[4]+=dv[0];axisExpected[5]+=dv[1]
held=Image.open(OUT/'step27-linear-held.png').convert('RGB');late=Image.open(OUT/'step27-linear-held-late.png').convert('RGB');released=Image.open(OUT/'step27-linear-released.png').convert('RGB');axis=Image.open(OUT/'step27-axis-moved.png').convert('RGB');before=Image.open(OUT/'step27-linear-before.png').convert('RGB');vm=d['linear-held']['mapping'];out=[]
for x,y in [(310,360),(340,360),(360,330)]:
 p=inv(vm,x+.5,y+.5);out.append({'viewPixel':[x,y],'drawingPoint':p,'initialExpected':expected(bm,p),'heldExpected':expected(heldExpected,p),'axisExpected':expected(axisExpected,p),'initialPixel':before.getpixel((x,y)),'heldPixel':held.getpixel((x,y)),'lateHeldPixel':late.getpixel((x,y)),'releasedPixel':released.getpixel((x,y)),'axisPixel':axis.getpixel((x,y))})
receipt={'inputViewDelta':[40,-30],'expectedHeldMatrix':heldExpected,'releasedMatrix':d['releasedMapping']['matrix'],'matrixMatchesIndependentExpected':all(abs(a-b)<1e-8 for a,b in zip(heldExpected,d['releasedMapping']['matrix'])),'pixels':out}
(OUT/'step27-fill-pixels.json').write_text(json.dumps(receipt,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(receipt,indent=2))
