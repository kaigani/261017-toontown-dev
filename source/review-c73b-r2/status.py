import json,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
for n in sys.argv[1:]:
    p=root/('reviews/evidence/M7-C7.3b-r2-live/step%02d.json'%int(n))
    if not p.exists():continue
    d=json.loads(p.read_text());print(n,d.get('notDoneCause'),d.get('trace',''));print('FAILS',[(a['check'],a.get('detail')) for a in d.get('assertions',[]) if not a['pass']])
    if d.get('memoryCases'):print('MEMORY',[(x['case'],x['memory'],x['summary'].get('effects'),x['summary'].get('residentBytes')) for x in d['memoryCases']])
    if d.get('requests'):print('REQUESTS',d.get('seeks'),'maxMs',max(x[2] for x in d['requests'] if x[0]=='places'))
    if d.get('race'):print('FOLLOW',d['race'],d.get('initialRange'),d.get('rangeCaptions'))
    if d.get('playback'):print('PLAYBACK',[(x['case'],x['physicalCaptures'],x['captureWorstGapMs'],x['analysis']) for x in d['playback']])
