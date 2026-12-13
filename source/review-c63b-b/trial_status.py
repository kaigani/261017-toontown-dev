import json
from pathlib import Path
P=Path(__file__).resolve().parents[2]/'reviews/evidence/M6-C6.3b-r1b'
for n in range(231,236):
 p=P/f'step{n}.json'
 if not p.exists():continue
 q=json.loads(p.read_text());a=q.get('afterPointer',{});events=a.get('events',[]);e=next((e for e in events if e['type']=='click'),{})
 print(n,'error',q.get('error'),'DOM',q.get('openedByPointer'),'hit',e.get('id'),'delay',round((e.get('time',0)-a.get('firstSeen',0))/1000,3),'Cancel hit',q.get('cancelGeometry',{}).get('hit'),'notice',q.get('cancelledUI',{}).get('notice'))
 if e.get('id')!='status.jobs':print('before',q['beforeClick']['rect'],'at event',e.get('jobsRect'),'pointer',e.get('x'),e.get('y'))
