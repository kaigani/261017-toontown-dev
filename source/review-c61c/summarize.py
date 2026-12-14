"""Reduce live receipts to the state and input facts used by the report."""
import collections,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
def digest(v):return hashlib.sha256(json.dumps(v,sort_keys=True,separators=(',',':')).encode()).hexdigest()
for p in (ROOT/'reviews/evidence/M6-C6.1c-r1').glob('step*.json'):
 q=json.loads(p.read_text())
 for key in ('summary','afterSummary'):q.get(key,{}).pop('metrics',None)
 trace=q.get('inputTrace')
 if isinstance(trace,list):
  pointer=[x for x in trace if x['type'].startswith('pointer')]
  q['inputTrace']={'counts':dict(collections.Counter(x['type'] for x in trace)),'keys':[x for x in trace if x['type'].startswith('key')],'firstPointer':pointer[0] if pointer else None,'lastPointer':pointer[-1] if pointer else None}
 g=q.get('lastGesture')
 if isinstance(g,dict) and isinstance(g.get('events'),list):
  ev=g.pop('events');g['firstEvent']=ev[0] if ev else None;g['lastEvent']=ev[-1] if ev else None
 for s in q.get('states',[]):
  s.pop('app',None)
  if 'pegKeys' in s:s['pegKeysSha256']=digest(s.pop('pegKeys'))
  for key in ('node','peg'):
   if key in s:
    node=s[key];s[key+'Sha256']=digest(node);s[key]={k:node[k] for k in ('id','static','channels','parentId') if k in node}
  if 'history' in s:s['history']={k:v for k,v in s['history'].items() if k in ('position','canUndo','canRedo')}
 if 'toolbarIds' in q:q['toolbarIds']=[{k:v for k,v in x.items() if k in ('id','title')} for x in q['toolbarIds'] if x.get('id','').startswith('mainToolbar.')]
 p.write_text(json.dumps(q,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
