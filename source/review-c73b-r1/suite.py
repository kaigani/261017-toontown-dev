import json,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live';HERE=Path(__file__).resolve().parent
limits={4:'held colour and live artwork comparison not yet established',8:'bar end/body, Escape and concurrent-agent drag cases not yet established',10:'Cancel and every notice exit not yet established',11:'frame timing packet awaits visual and dropped-frame assessment',12:'held peg pixel comparison and particle hit selection not yet established',13:'Jobs window and all range-edit states not yet established',14:'restart and project close assessment pending',15:'unknown icon and picture assessment pending',16:'captures await visual inspection at both scales',17:'function editor and Blur preset paths not yet exercised'}
for n in map(int,sys.argv[1:]):
 with (HERE/f'runtime/step{n:02}.log').open('wb') as log:
  result=subprocess.run([sys.executable,str(HERE/'run.py'),str(n)],cwd=ROOT,stdout=log,stderr=subprocess.STDOUT,timeout=530)
 p=OUT/f'step{n:02}.json'
 if not p.exists():raise RuntimeError('case did not produce evidence: '+str(n))
 d=json.loads(p.read_text());cause=d.get('notDoneCause');leaf=''
 if cause:
  lines=[s.strip(' |') for s in d.get('trace','').splitlines() if 'RuntimeError:' in s or 'Error:' in s]
  leaf=lines[-1][:600] if lines else cause
 state='NOT DONE: '+(leaf if cause else limits.get(n if n<100 else n%100,'remaining sentences require assessment'))
 if n>=100 and n!=116:subprocess.run([sys.executable,str(HERE/'compact.py'),'supplement',str(n)],cwd=ROOT,check=True)
 subprocess.run([sys.executable,str(HERE/'checkpoint.py'),str(n if n<100 else n%100),state],cwd=ROOT,check=True)
 subprocess.run(['git','add','source/review-c73b-r1','reviews/M7-C7.3b-review-r1-live.md','reviews/evidence/M7-C7.3b-r1-live'],cwd=ROOT,check=True)
 subprocess.run(['git','commit','--quiet','-m',f'Review C7.3b live step {n}'],cwd=ROOT,check=True)
 print('CASE',n,'checks',len(d.get('assertions',[])),'fails',[x['check'] for x in d.get('assertions',[]) if not x['pass']],'cause',leaf or limits.get(n),flush=True)
