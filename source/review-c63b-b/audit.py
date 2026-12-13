import json
from pathlib import Path
R=Path(__file__).resolve().parents[2];P=R/'reviews/evidence/M6-C6.3b-r1b'
def read(n):return json.loads((P/f'step{n}.json').read_text())
q=read(6)
for v in ('0','0.005','word'):
 r=q['refusal '+v];assert r['field'][0]['value']=='3';print('Length refusal',v,r['text'][-350:])
q=read(9);print('Editor',q['editor']);print('Editor channel controls',[(f['id'],f.get('text'),f.get('value')) for f in q['editorFields'] if f['tag']=='OPTION' or 'channel' in f['id'].lower()])
q=read(22)
print('Job',q.get('openedByPointer'),q.get('cancelFallback'),q.get('cancelGeometry',{}).get('hit'),q.get('cancelledUI',{}).get('notice'))
for p in P.iterdir():
 assert p.stat().st_size<300000,(p.name,p.stat().st_size)
print('Evidence size check passed')
