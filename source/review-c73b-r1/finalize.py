import json,subprocess
from pathlib import Path

ROOT=Path(__file__).resolve().parents[2]
HERE=Path(__file__).resolve().parent
OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live'
subprocess.run(['python',str(HERE/'audit.py')],check=True)

# Compare independently collected type defaults with the reopened block state.
p=OUT/'step06.json';d=json.loads(p.read_text());results=[]
for row in d['types']:
 descriptor=next(x for x in d['facts']['particleTypes'] if x['type']==row['type'])
 expected={k:v['default'] for k,v in descriptor['paramsSchema']['properties'].items() if 'default' in v}
 actual=dict(row['block']['static']);actual.update({k:v['value'] for k,v in row['block']['dynamic'].items()})
 diff={k:[v,actual.get(k)] for k,v in expected.items() if actual.get(k)!=v}
 assert not diff,(row['type'],diff)
 results.append({'type':row['type'],'expected':expected,'differences':diff})
d['natureDefaultAssessment']=results;p.write_text(json.dumps(d,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')

# Retain a direct drawing-update latency rather than including screenshot transport.
p=OUT/'step10.json';d=json.loads(p.read_text());clock=d['BobEditClock'];row=next(r for r in d['waitingSamples'] if r['t']>=clock['at'] and r['drawings']!=clock['drawings'])
d['BobDrawingUpdate']={'elapsedMs':row['t']-clock['at'],'notice':row['notice'],'drawings':row['drawings'],'measurement':'First passive canvas drawing-revision sample after the edit request; screenshot transport is excluded.'}
p.write_text(json.dumps(d,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')

states={
1:'works: all creation routes, default types, current page, row icons and single undo checked',
2:'works: nine requested looks at three zooms and sampled frames; pairs visually reviewed',
3:'works: all requested single and nested scopes; pairs visually reviewed',
4:'works: three sprite drops, disabled reason/count, drawing and held colour edits, removal',
5:'finding C73B-R1L-01: Escape commits a held slider when starting beyond its end; remaining controls checked',
6:'finding C73B-R1L-02: only nine complete presets fit without scrolling; other type and preset paths work',
7:'works: real ruler scrubs, block headers, navigation and outside-block reason',
8:'works: page, row and cell menus; disabled reasons; boundaries, Escape, concurrent change, bar ends/body and forty short blocks',
9:'works: key creation/removal/navigation, edits at/between keys, bar symbols and lost-key warning',
10:'works: late-frame job, progress/Cancel, retained picture, notice exits, no undo/action entry, Bob update during simulation',
11:'NOT DONE: settled-frame samples cannot establish physical dropped frames or every-frame scene/particle synchronization; three playbacks, still Properties page and qualified timing figures collected',
12:'works: Bob stroke/transform with and without Blur, peg held/released within 1, particle click selects effect',
13:'works: all ranges/sizes, exact pixels, Stop/Stopping, cache, Follow while scrubbing/playing/rendering, edit invalidation, agent options, close during render, dock/float/narrow and no-project state',
14:'NOT DONE: the handoff names no engine-restart hook; normal switches from visible/waiting/rendering to a second project with other presets and project close work',
15:'works: edited unknown type, icon/text and disabled page, empty drawing, known-type/preset recovery, undo, save/reopen',
16:'finding C73B-R1L-02: Properties scrolls sideways at 160 px; all eight width/scale captures visually reviewed; preview wraps',
17:'works: other four effects, peg function editor, Blur preset, twenty undo/redo operations, save/reopen picture and Effects in Views'
}
(OUT/'coverage.json').write_text(json.dumps({str(k):v for k,v in states.items()},indent=2)+'\n',encoding='utf-8',newline='\n')

# Remove unused prior-review entry points from the copied real-input helper.
p=HERE/'input.py';s=p.read_text();s=s.split('    async def shot(self,label')[0];p.write_text(s,encoding='utf-8',newline='\n')

files=list(OUT.iterdir());assert len(files)<=40,len(files)
for p in files:
 assert p.is_file()
 if p.suffix=='.json':assert p.stat().st_size<200000,p
 else:assert p.stat().st_size<300000,p
for p in [*HERE.rglob('*.py'),*HERE.glob('*.sh')]:
 if 'runtime' in p.parts:continue
 s=p.read_text(encoding='utf-8-sig')
 # Source strings are identifiers and ASCII test descriptions.
 assert s.isascii(),p
 p.write_text(s,encoding='utf-8',newline='\n')
print('Final evidence:',len(files),'files; limits passed; nature defaults passed; Bob canvas update',d['BobDrawingUpdate']['elapsedMs'],'ms')
