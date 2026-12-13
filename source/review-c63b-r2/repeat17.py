import json,shutil,subprocess,sys
from pathlib import Path
P=Path(__file__).resolve().parent;R=P.parents[1];E=R/'reviews/evidence/M6-C6.3b-r2-live'
runs=[]
for i in range(1,4):
 subprocess.run([sys.executable,str(P/'live.py'),'17',*sys.argv[1:]],cwd=R,check=True)
 q=json.loads((E/'step17.json').read_text())
 for name in q.get('captures',[]):
  p=E/name
  if p.exists():shutil.copy2(p,E/name.replace('step17-',f'step17-run{i}-'))
 (E/f'step17-run{i}.json').write_text(json.dumps(q,ensure_ascii=True,indent=1)+'\n',encoding='utf-8',newline='\n')
 runs.append({'run':i,'error':q.get('error'),'afterJobsClick':q.get('afterJobsClick'),'firstJob':q.get('firstJob'),'cancelHit':q.get('cancelHit')})
 if q.get('error'):raise RuntimeError('launch '+str(i)+' failed: '+q['error'])
(E/'step17.json').write_text(json.dumps({'step':17,'checks':[],'runs':runs},ensure_ascii=True,indent=1)+'\n',encoding='utf-8',newline='\n')
