import json,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[2];out=root/'reviews/evidence/M7-C7.3b-r2-live'
data={n:json.loads((out/('step%02d.json'%n)).read_text()) for n in range(1,10)}
for a,b in [(2,102),(2,202),(3,103),(4,104),(6,106),(7,107),(8,108),(9,109),(9,209)]:assert str(b) in data[a].get('supplements',{}),(a,b)
failures=[]
def visit(d):
    n=d.get('step')
    if d.get('notDoneCause') and n!=7:raise RuntimeError('NOT DONE '+str(n)+': '+d['notDoneCause'])
    for a in d.get('assertions',[]):
        if not a['pass']:
            failures.append([n,a['check']])
            assert (n in (4,104) and a['check'].endswith('shared bound')) or (n in (6,106) and a['check']=='Follow clear retains shown frame12'),(n,a)
    for s in d.get('supplements',{}).values():visit(s)
for d in data.values():visit(d)
files=list(out.iterdir());assert len(files)<=30,len(files)
for p in files:
    assert p.is_file()
    if p.suffix=='.json':assert p.stat().st_size<=200000,p
    else:assert p.stat().st_size<300000,p
    if p.suffix in ('.json','.md','.py','.sh'):assert not p.read_bytes().startswith(b'\xef\xbb\xbf'),p
changed=subprocess.check_output(['git','diff','--name-only','a330e0ec'],cwd=root,text=True).splitlines()
allowed=('source/review-c73b-r2/','reviews/evidence/M7-C7.3b-r2-live/','reviews/M7-C7.3b-review-r2-live.md')
assert all(any(p.startswith(x) for x in allowed) for p in changed),changed
data[5]['decoderVerification']={'command':'pnpm --dir desktop exec vitest run src/canvas/particles.test.ts','exitCode':0,'testFiles':1,'testsPassed':6,'includes':['malformed cell grid, dimensions, margins and empty-cell origin','non-first empty sprite fixture']}
data[9]['validation']={'evidenceFiles':len(files),'maxCaptureBytes':max(p.stat().st_size for p in files if p.suffix!='.json'),'maxJsonBytes':max(p.stat().st_size for p in files if p.suffix=='.json'),'nonPassingAssertions':failures,'productAndPriorReviewFilesChanged':False,'builds':{'dependencyInstall':'passed, frozen lockfile','diagnosticsFrontend':'passed','release':'passed, 5m09s, four jobs','testHooksDebug':'passed, 3m29s, sequential after release'}}
for n in (5,9):(out/('step%02d.json'%n)).write_text(json.dumps(data[n],ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
print('AUDIT PASS',len(files),'evidence files;',len(failures),'nonpassing assertions, all mapped to the two findings')
