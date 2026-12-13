import json,re,subprocess
from pathlib import Path
R=Path(__file__).resolve().parents[2];report=R/'reviews/M6-C6.3b-review-r1-live-b.md';evidence=R/'reviews/evidence/M6-C6.3b-r1b'
body=report.read_text(encoding='utf-8');assert len(body.splitlines())<=400
steps=re.findall(r'^(\d+)\. (DONE|NOT DONE)',body,re.M);assert sorted(int(n) for n,s in steps)==list(range(1,26))
allowed=('source/review-c63b-b/','reviews/evidence/M6-C6.3b-r1b/','reviews/M6-C6.3b-review-r1-live-b.md')
changed=subprocess.check_output(['git.exe','diff','--name-only','3dabf121'],cwd=R,text=True).splitlines()
assert all(p.startswith(allowed) for p in changed),changed
def walk(o):
 if isinstance(o,dict):
  for k,v in o.items():
   assert k.lower() not in ('token','password','authorization','bearer','secret'),k
   walk(v)
 elif isinstance(o,list):
  for v in o:walk(v)
for p in evidence.iterdir():
 assert p.stat().st_size<300000,(p,p.stat().st_size)
 if p.suffix=='.json':walk(json.loads(p.read_text(encoding='utf-8')))
for p in [report,*[p for p in (R/'source/review-c63b-b').iterdir() if p.is_file()]]:
 b=p.read_bytes();assert not b.startswith(b'\xef\xbb\xbf'),p;assert b'\r\n' not in b,p;b.decode('utf-8')
print('Report lines',len(body.splitlines()),'steps',len(steps),'DONE',sum(s=='DONE' for n,s in steps),'NOT DONE',sum(s=='NOT DONE' for n,s in steps))
print('Only authorized paths changed; text formats, evidence sizes and credential-key scan passed')
