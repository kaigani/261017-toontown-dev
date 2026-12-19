import json
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live/step10.json').read_text())['supplements']['110']
for k in ('pendingBeforeCancel','cancelNotDone','cancelledNotice','cancelledNoticeAfterWait','beforeOff','beforeBobEdit','BobEdit','beforeDelete','beforeLeave'):print(k,d.get(k))
for r in d.get('jobsWhileRunning',[]):
 if r['id'].startswith(('jobsWindow.title.','jobsWindow.step.','jobsWindow.cancel.')):print({k:r.get(k) for k in ('id','text','title','disabled')})
print('FINAL',d.get('waitingSamples',[])[-8:])
print('SIM ACTIVITY',[r for r in d.get('activityQuery',[]) if isinstance(r,dict) and r.get('commandId')=='fx.simulation.run'])
