import json,subprocess,sys,shutil
from pathlib import Path
HERE=Path(__file__).resolve().parent;ROOT=HERE.parents[1];OUT=ROOT/'reviews/evidence/M7-C7.1b-r1b'
# Remove only this harness's superseded failure captures and the closed fixture's stale lock.
for p in OUT.glob('step*-error.png'):p.unlink()
lock=HERE/'assets/style.animpkg.lock'
if lock.exists():lock.unlink()
p=HERE/'findings.json';d=json.loads(p.read_text());d['10']=d['10'].replace('; a single undo leaves the name and flag changed.', '.')
if '27' in d:d['27']=d['27'].replace('[140,30,24,-112,-72,56]','[140,30,-24,112,-48,-56]')
p.write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
subprocess.run([sys.executable,str(HERE/'record.py')],check=True)
report=ROOT/'reviews/M7-C7.1b-review-r1-live-b.md';text=report.read_text();assert len(text.splitlines())<=400
a=json.loads((HERE/'assessments.json').read_text());assert set(a['steps'])==set(map(str,range(1,31))) and all(x['status']=='DONE' for x in a['steps'].values())
for n in list(range(1,31))+[313]:
 d=json.loads((OUT/f'step{n:02}.json').read_text());assert not d.get('error'),(n,d.get('error'))
for p in OUT.iterdir():
 if p.is_file():assert p.stat().st_size<300000,(p.name,p.stat().st_size)
for p in list(HERE.glob('*.py'))+list(HERE.glob('*.sh'))+list(HERE.glob('*.json'))+[HERE/'layout_finding.md',report]+list(OUT.glob('*.json')):
 raw=p.read_bytes();assert not raw.startswith(b'\xef\xbb\xbf') and b'\r' not in raw,p
 raw.decode('utf-8');assert all(x<128 for x in raw),p
allowed=('source/review-c71b-b/','reviews/evidence/M7-C7.1b-r1b/','reviews/M7-C7.1b-review-r1-live-b.md')
changed=subprocess.check_output(['git.exe','diff','--name-only','e95e26ed'],cwd=ROOT,text=True).splitlines();assert all(p.startswith(allowed) for p in changed),changed
assert shutil.disk_usage(ROOT).free>120*1024**3
print(json.dumps({'stepsDone':len(a['steps']),'findings':len(a['findings']),'reportLines':len(text.splitlines()),'evidenceFiles':sum(p.is_file() for p in OUT.iterdir()),'maxEvidenceBytes':max(p.stat().st_size for p in OUT.iterdir() if p.is_file()),'scopeOnly':True,'freeDiskGB':round(shutil.disk_usage(ROOT).free/1024**3,1)}))
