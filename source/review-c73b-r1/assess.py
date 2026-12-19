import json
from pathlib import Path
OUT=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live'
for n in (4,8,11,12,13,14,17):
 p=OUT/f'step{n:02}.json'
 if not p.exists():continue
 d=json.loads(p.read_text());print('STEP',n,'keys',list(d))
 for a in d.get('assertions',[]):
  if not a['pass']:print('FAILED',a)
 if n==12:
  s=d.get('supplements',{}).get('112',{});print('PEG',json.dumps(s,ensure_ascii=True)[:8000])
 if n==17:print('BLUR',json.dumps(d.get('supplements',{}).get('117',{}).get('Blur preset'),ensure_ascii=True))
 if n==11:
  print('MACHINE',d.get('machine'))
  for row in d.get('playbackRuns',[]):print(row['case'],row['frameIntervalsMs'],'FIGURES',{k:v for k,v in row.get('figures',{}).items() if k!='frames'})
