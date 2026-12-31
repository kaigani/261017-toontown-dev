import json,re,shutil,subprocess
from pathlib import Path
import psutil
HERE=Path(__file__).resolve().parent;ROOT=HERE.parents[1];OUT=ROOT/'reviews/evidence/M7-C7.1b-r2-live';report=ROOT/'reviews/M7-C7.1b-review-r2-live.md'
paths=subprocess.check_output(['git.exe','diff','--name-only','6ebab249'],cwd=ROOT,text=True).splitlines()
allowed=('source/review-c71b-r2/','reviews/evidence/M7-C7.1b-r2-live/','reviews/M7-C7.1b-review-r2-live.md')
assert all(any(p.startswith(prefix) for prefix in allowed) for p in paths)
texts=[p for p in HERE.iterdir() if p.is_file() and p.suffix in ('.py','.sh','.json','.md')]+list(OUT.glob('*.json'))+[report,HERE/'assets/.gitignore',HERE/'runtime/.gitignore']
for p in texts:
    data=p.read_bytes();assert b'\r' not in data and not data.startswith(b'\xef\xbb\xbf'),p.name
    text=data.decode('utf-8');assert not re.search(r'Bearer\s+[A-Za-z0-9_-]{20,}',text),p.name
    assert not re.search(r'"token"\s*:\s*"[^"\s]+"',text),p.name
assert not list(OUT.rglob('*.log'))
large=max((p.stat().st_size,p.name) for p in OUT.iterdir() if p.is_file())
assert large[0]<300000
free=shutil.disk_usage(ROOT).free;assert free>120_000_000_000
ours=[]
for p in psutil.process_iter(['exe','pid']):
    try:
        if p.info['exe'] and Path(p.info['exe']).resolve()==(ROOT/'target/release/toontown.exe').resolve():ours.append(p.pid)
    except (psutil.AccessDenied,psutil.NoSuchProcess):pass
assert not ours,ours
d=json.loads((HERE/'assessments.json').read_text());summary={'productHead':'f267204f','reviewBase':'6ebab249','done':sum(s['status']=='DONE' for s in d['steps'].values()),'notDone':{n:s['note'] for n,s in d['steps'].items() if s['status']!='DONE'},'severityCounts':{sev:sum(f['severity']==sev for f in d['findings']) for sev in ('P1','P2','P3')},'reportLines':len(report.read_text().splitlines()),'largestEvidence':{'bytes':large[0],'file':large[1]},'freeDiskGiB':round(free/1073741824,1),'productFilesChanged':False,'textUtf8LfNoBom':True,'credentialPatternCheck':'passed','ownedApplicationProcessesRemaining':0}
(OUT/'audit.json').write_text(json.dumps(summary,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(summary,indent=1))
