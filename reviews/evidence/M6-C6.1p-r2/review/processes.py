import json, os, re, subprocess
from pathlib import Path
root=Path(os.environ['TEMP'])
a,b=[(root/f'c61p-r2-process-{i}.txt').read_text(encoding='utf-8').splitlines() for i in (1,2)]
out=[]
for i,lines in enumerate((a,b),1):
    calls=[json.loads(x) for x in lines if x.startswith('{') and json.loads(x).get('command')=='doc.object.find']
    # F-25/F-30 item 4: real successful nonempty find results in both processes.
    assert len(calls)==10
    for call in calls:
        assert call['error'] is None
        assert call['result']['items']
    out.append(f'process {i}: {len(calls)} successful nonempty find calls; item counts {[len(x["result"]["items"]) for x in calls]}')
ca=[json.loads(x) for x in a if x.startswith('{') and json.loads(x).get('command')=='doc.object.find']
cb=[json.loads(x) for x in b if x.startswith('{') and json.loads(x).get('command')=='doc.object.find']
# F-25: the index-derived query lists agree between processes.
assert ca==cb
out.append('Find envelopes agree exactly across both processes.')
log=Path('reviews/evidence/M6-C6.1p-r2/review/ordering-builder.txt').read_text(encoding='ascii')
exe=re.search(r'\((target.*?\.exe)\)',log)[1]
receipts=[]
for i in (1,2):
    env=dict(os.environ, TT_C61P_CHILD='1')
    p=subprocess.run([exe,'--exact','hash_order_child','--nocapture','--test-threads','1'],env=env,capture_output=True,text=True,encoding='utf-8',creationflags=subprocess.CREATE_NO_WINDOW)
    # F-25/F-30 item 4: all builder process steps succeed and find real objects.
    assert p.returncode==0
    calls=[json.loads(x[5:]) for x in p.stdout.splitlines() if x.startswith('C61P ') and json.loads(x[5:]).get('what')=='doc.object.find']
    assert len(calls)==3
    assert all(x['error'] is None and x['result']['items'] for x in calls)
    receipts.append(calls)
    out.append(f'builder child {i}: 3 successful nonempty finds; item counts {[len(x["result"]["items"]) for x in calls]}')
assert receipts[0]==receipts[1] # F-25: stable index-derived answers across processes.
out.append('Builder find envelopes agree exactly across both processes.')
Path('reviews/evidence/M6-C6.1p-r2/review/process-comparison.txt').write_text('\n'.join(out)+'\n',encoding='ascii',newline='\n')
