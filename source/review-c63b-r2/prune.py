import json
from pathlib import Path
E=Path(__file__).resolve().parents[2]/'reviews/evidence/M6-C6.3b-r2-live'
for p in E.glob('*.json'):
 q=json.loads(p.read_text())
 ack=q.get('acknowledgement')
 if ack and ack.get('ui',{}).get('events'):
  ack['pressToReadMs']=ack['ui']['now']-ack['ui']['events'][-1]['t']
  ack['pressToCaptureUpperMs']=ack['pressToReadMs']+q.get('ackCaptureSeconds',0)*1000
  ack.pop('seconds',None)
 for st in q.get('checks',[]):
  rig=st.get('rig',{})
  if len(rig.get('bones',[]))>20:rig['boneCount']=len(rig['bones']);rig['bones']=rig['bones'][:3]+rig['bones'][-3:]
 p.write_text(json.dumps(q,indent=1,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
