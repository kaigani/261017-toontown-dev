import json, subprocess, sys
from pathlib import Path
R=Path(__file__).resolve().parents[2]
P=R/'reviews/M6-C6.3b-review-r2-live.md'
E=R/'reviews/evidence/M6-C6.3b-r2-live'
if sys.argv[1]=='read':
 q=json.loads((E/f'step{sys.argv[2]}.json').read_text())
 for k,v in q.items():
  if k not in ('checks','gestures','trace','diagnostic'):print(k,json.dumps(v)[:3500])
 for st in q['checks']:
  print('STATE',st['label'],'history',st['history']['position'],'selection',st['selection'])
  print('bones',json.dumps([{'name':b['name'],'current':b['current'],'rest':b['rest'],'parent':b.get('parentBoneId')} for b in st.get('rig',{}).get('bones',[])]))
  print('preview',json.dumps({k:v for k,v in st['canvas'].items() if 'preview' in k.lower() or k in ('boneHandles','boneZones')}))
 if q.get('error'):print(q.get('trace'),json.dumps(q.get('diagnostic'))[:1800])
elif sys.argv[1]=='commit':
 n=sys.argv[2];text=' '.join(sys.argv[3:]) if len(sys.argv)>3 else json.loads((Path(__file__).parent/'notes.json').read_text())[n]
 if not P.exists():
  P.write_text('''# M6 C6.3b round 2 live review

Head tested: 2c6ec71d; product head 2139c6b0.
Release rebuilt once with the diagnostics frontend and release desktop build.
Fresh isolated application/profile per step; only the owned process is stopped.
Git Bash; foreground verified before input; physical scan-code keys;
incremental pointer travel; twelve-move drags held at least one second.
Scale is read from Camera bone coordinates and checked against known lengths.
Evidence: reviews/evidence/M6-C6.3b-r2-live/. Harness: source/review-c63b-r2/.

## Findings

No findings established yet. Session in progress.

## Steps

''',encoding='utf-8',newline='\n')
 with P.open('a',encoding='utf-8',newline='\n') as f:f.write(n+'. '+text+'\n   Evidence: step'+n+'.json and its named captures.\n\n')
 for args in (['git.exe','add','source/review-c63b-r2','reviews/M6-C6.3b-review-r2-live.md','reviews/evidence/M6-C6.3b-r2-live'],['git.exe','commit','-m','review: C6.3b round 2 live step '+n],['git.exe','push','origin','review/m6-c63b-r2']):
  subprocess.run(args,cwd=R,check=True)
