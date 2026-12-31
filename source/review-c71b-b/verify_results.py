import json,math,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];OUT=ROOT/'reviews/evidence/M7-C7.1b-r1b';n=int(sys.argv[1]);d=json.loads((OUT/f'step{n:02}.json').read_text());checks=[]
def check(name,ok,detail=None):checks.append({'check':name,'pass':bool(ok),'detail':detail})
def at(m,u,v):return [m[0]*u+m[2]*v+m[4],m[1]*u+m[3]*v+m[5]]
def close(a,b,tol=1e-7):return len(a)==len(b) and all(abs(x-y)<=tol for x,y in zip(a,b))
if n==25:
 day=d['ids']['day'];after={s['name']:s['values'] for s in d['afterAll']['swatches']};before={s['name']:s['values'] for s in d['beforeAll']['swatches']};undo={s['name']:s['values'] for s in d['undoneAll']['swatches']}
 check('Red round(255*.75),0,round(255*.25) = 191,0,64',after['Red'][day]['rgba']=='#BF0040FF',after['Red'][day])
 check('Glass alpha round(128+127*.25) = 160',after['Glass'][day]['rgba'].endswith('A0'),after['Glass'][day])
 check('every swatch value restored',before==undo)
 check('default preview is half red',close(d['blend-default']['samples']['Red']['rgb'],[128,0,0],1))
 check('blue25 preview matches commit',close(d['blend-blue25']['samples']['Red']['rgb'],[191,0,64],1))
 check('one Blend Style',d['blendHistory']['position']==d['before']['position']+1 and d['blendHistory']['entries'][-1]['label']=='Blend Style')
 chip=next(x for x in d['initial'] if x['id']=='colour.tintBlend.chip');check('blend chip visible',chip['rect']['width']>0 and chip['rect']['height']>0,chip['rect'])
elif n==27:
 b=d['beforeMapping']['matrix'];h=d['heldMapping']['matrix'];r=d['releasedMapping']['matrix'];a=d['axisMapping']['matrix'];vm=d['linear-held']['mapping'];cv=d['linear-held']['canvasOrigin']
 check('held document unchanged',b==h)
 check('start fixed',close(at(b,0,.5),at(r,0,.5)))
 expected=d['chosenEnd'];p=at(vm,*at(r,1,.5));p=[p[0]+cv[0],p[1]+cv[1]];check('released end at chosen pointer <= .5px',close(expected,p,.5),{'expected':expected,'actual':p})
 delta=[a[4]-r[4],a[5]-r[5]];check('axis drag 30 by 10 view pixels',close([vm[0]*delta[0]+vm[2]*delta[1],vm[1]*delta[0]+vm[3]*delta[1]],[30,10],.5),delta)
 check('one Edit Fill Mapping at release',d['endHistory']['position']==d['before']['position']+1 and d['endHistory']['entries'][-1]['label']=='Edit Fill Mapping')
elif n==28:
 b=d['radialBefore']['matrix'];r=d['radialRadius']['matrix'];s=d['radialSecond']['matrix'];length=lambda m,k:math.hypot(m[k],m[k+1])
 check('radial radius grew',length(r,0)>length(b,0));check('radial centre fixed',close(at(b,.5,.5),at(r,.5,.5)));check('second-axis X unchanged',close(r[:2],s[:2]));check('second-axis centre fixed',close(at(r,.5,.5),at(s,.5,.5)))
 b=d['textureBefore']['matrix'];c=d['textureConstrained']['matrix'];s=d['textureSkewed']['matrix'];check('Shift preserves axis-length ratio',abs(length(b,0)/length(b,2)-length(c,0)/length(c,2))<1e-7,{'before':length(b,0)/length(b,2),'after':length(c,0)/length(c,2)})
 check('Alt adds skew',abs(s[0]*s[2]+s[1]*s[3])>1e-7,{'before':c,'after':s});check('native menu inactive after Alt',not d['nativeMenuActiveAfterAlt'])
elif n==29:
 check('Paste equals first',d['pasted']['matrix']==d['first']['matrix']);check('Undo restores second',d['undone']['matrix']==d['secondBefore']['matrix']);check('locked drag unchanged',d['lockedMapping']['matrix']==d['undone']['matrix']);check('Paste makes one step',d['pasteHistory']['position']==d['beforePaste']['position']+1 and d['pasteHistory']['entries'][-1]['label']=='Edit Fill Mapping')
 vm=d['paste-undone']['mapping'];m=d['undone']['matrix'];expected=[at(vm,*at(m,0,.5)),at(vm,*at(m,1,.5))];check('undo handles follow restored matrix',all(close(a,b,.5) for a,b in zip(expected,d['paste-undone']['summary']['fillHandles'])),expected);check('locked drag makes no step',d['afterHistory']['position']==d['lockedBefore']['position']);check('locked reason shown','locked' in d['lockedLine'].lower(),d['lockedLine'])
elif n==30:
 base=d['cameraBeforeTransform']['drawingToView'];vm=d['cameraMapping']['drawingToView'];expectedTransform=[base[0]*1.3,base[1]*1.3,base[2]*1.1,base[3]*1.1,base[0]*100+base[2]*50+base[4],base[1]*100+base[3]*50+base[5]]
 check('camera transform independently computed: 1 field = 100 du (02 line 89)',close(expectedTransform,vm),{'elementScale':[1.3,1.1],'translationDu':[100,50],'before':base,'expected':expectedTransform,'actual':vm})
 vm=d['cameraMapping']['drawingToView'];m=d['beforeMapping']['matrix'];r=d['camera-handles']['summary']['fillHandles'];expected=[at(vm,*at(m,0,.5)),at(vm,*at(m,1,.5))];check('camera handles through mapping <=1px',all(close(a,b,1) for a,b in zip(expected,r)),{'expected':expected,'actual':r})
 rm=d['releasedMapping']['matrix'];p=at(vm,*at(rm,1,.5));cv=d['camera-released']['canvasOrigin'];p=[p[0]+cv[0],p[1]+cv[1]];check('released camera end under pointer <= .5px',close(p,d['chosenEnd'],.5),{'expected':d['chosenEnd'],'actual':p});check('temporary select keeps mapping',d['temporaryMapping']['matrix']==rm);check('temporary select returns tool',d['temporaryTool'].get('toolId')=='editTexture',d['temporaryTool']);check('temporary select selects objects',bool(d['temporarySelection'].get('selectedIds')),d['temporarySelection'])
(OUT/f'step{n:02}-calculations.json').write_text(json.dumps(checks,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(checks,indent=2))
