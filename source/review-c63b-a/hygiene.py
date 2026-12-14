"""Check the review's file scope and evidence packaging, without running tests."""
import json, re, subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[2]
report=root/'reviews/M6-C6.3b-review-r1-live-a.md'
raw=report.read_bytes();text=raw.decode('utf-8')
assert not raw.startswith(b'\xef\xbb\xbf') and b'\r' not in raw
assert all(ord(c)<128 for c in text), 'report must use ASCII punctuation'
assert len(text.splitlines())<=400
done=re.findall(r'^\d+\. DONE',text,re.M);notdone=re.findall(r'^\d+\. NOT DONE',text,re.M)
assert len(done)==18 and len(notdone)==6
evidence=root/'reviews/evidence/M6-C6.3b-r1a'
for n in range(1,25):
    q=json.loads((evidence/f'step{n}.json').read_text())
    assert not q.get('error'), (n,q.get('error'))
    assert all(a['pass'] for a in q['assertions']), (n,q['assertions'])
for p in evidence.iterdir():
    assert p.stat().st_size<300000, (p.name,p.stat().st_size)
    if p.suffix=='.json':
        content=p.read_bytes();assert b'\r' not in content and not content.startswith(b'\xef\xbb\xbf')
        assert not re.search(rb'"(?:token|authorization|password|secret)"\s*:',content,re.I),p.name
paths=subprocess.check_output(['git.exe','diff','--name-only','3bd0a007'],cwd=root,text=True).splitlines()
allowed=('source/review-c63b-a/','reviews/evidence/M6-C6.3b-r1a/','reviews/M6-C6.3b-review-r1-live-a.md')
assert all(p.startswith(allowed) for p in paths),paths
print('Review hygiene passes:',len(text.splitlines()),'report lines;',len(done),'DONE;',len(notdone),'NOT DONE;',len(list(evidence.iterdir())),'small evidence files.')
