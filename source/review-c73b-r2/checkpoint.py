import json,subprocess,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
out=root/'reviews/evidence/M7-C7.3b-r2-live'
lines=['# M7 C7.3b round 2 live review','', 'Reviewed commit: a330e0ec531a1bf963f6282f1eab48d15aa9459f. Fix range: 420e37d6..a330e0ec. Machine: K-AI, Windows. Local commits only.','', 'This is a checkpoint; the final assessment follows after all nine steps.','', 'Step results','']
for p in sorted(out.glob('step*.json')):
    data=json.loads(p.read_text());failed=[a['check'] for a in data.get('assertions',[]) if not a['pass']]
    lines.append('- Step '+str(data['step'])+': '+('NOT DONE: '+data['notDoneCause'] if data.get('notDoneCause') else 'Exercised; '+str(len(data.get('assertions',[])))+' assertions; '+str(len(failed))+' failed.')+' Evidence: [receipt](evidence/M7-C7.3b-r2-live/'+p.name+').')
(root/'reviews/M7-C7.3b-review-r2-live.md').write_text('\n'.join(lines)+'\n',encoding='utf-8',newline='\n')
subprocess.run(['git','add','source/review-c73b-r2','reviews/evidence/M7-C7.3b-r2-live','reviews/M7-C7.3b-review-r2-live.md'],cwd=root,check=True)
subprocess.run(['git','commit','-m','review: C7.3b round 2 live step '+sys.argv[1]],cwd=root,check=True)
