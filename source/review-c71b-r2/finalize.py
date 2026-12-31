"""Finalize only this review's report and retained evidence after all numbered steps."""
import json,subprocess,sys
from pathlib import Path
HERE=Path(__file__).resolve().parent;ROOT=HERE.parents[1];OUT=ROOT/'reviews/evidence/M7-C7.1b-r2-live'
d=json.loads((HERE/'assessments.json').read_text());notes=json.loads((HERE/'notes.json').read_text())
for n in range(1,27):
    assert str(n) in d['steps'],f'missing assessment {n}'
    result=json.loads((OUT/f'step{n:02}.json').read_text())
    if d['steps'][str(n)]['status']=='DONE':
        assert not result.get('error'),f'unassessed error in {n}'
        assert all(a['pass'] for a in result['assertions']),f'unassessed failed assertion in {n}'
    d['steps'][str(n)]['note']=notes[str(n)]
for n in (316,318,324,310):
    p=OUT/f'step{n}.json'
    if p.exists():
        result=json.loads(p.read_text());assert not result.get('error'),f'auxiliary error {n}';assert all(a['pass'] for a in result['assertions'])
d['closure']={}
steps={'R1S-01':20,'R1S-02':13,'R1S-03':21,'R1S-04':21,'R1S-05':21,'R1S-06':12,'R1S-07':22,'R1S-08':22,'R1S-09':22,'R1S-10':23,'R1A-01':21,'R1A-02':21,'R1A-03':1,'R1A-04':22,'R1A-05':25,'R1B-01':13,'R1B-02':6,'R1B-03':8,'R1B-04':16}
for name,n in steps.items():d['closure'][name]='closed (step '+str(n)+')' if d['steps'][str(n)]['status']=='DONE' else 'not checked here'
d['notCovered']='Two-scene style switching is blocked by the registered M9 C9.2 scene-create command (step 3). The separate editor at actual 150 percent display scaling, other operating systems, multiple monitors, memory decay beyond 20 seconds, deferred/open spec issues, and CI/kernel-suite certification are not covered. Main-window chooser and tint captures use the diagnostics 150 percent zoom helper without changing display settings.'
for f in d['findings']:f['body']=f['body'].replace('\\"','"')
(HERE/'assessments.json').write_text(json.dumps(d,indent=2)+'\n',encoding='utf-8',newline='\n')
subprocess.run([sys.executable,str(HERE/'record.py')],check=True)
report=ROOT/'reviews/M7-C7.1b-review-r2-live.md';content=report.read_text().replace('Canvas backend recorded in each step summary.','WebGL2 by default; the held-drag and Camera/skin rows also run on WebGPU (step316/318). Main-window chooser/tint checks also use 150 percent diagnostic zoom.')
report.write_text(content,encoding='utf-8',newline='\n');assert len(content.splitlines())<=350
# Harness failures were corrected and rerun before each assessment. Remove stale failure-only captures from the final set.
for p in OUT.glob('step*-error.png'):
    assert p.resolve().parent==OUT.resolve();p.unlink()
for p in OUT.glob('*.json'):
    result=json.loads(p.read_text())
    if result.get('trace'):
        result['establishedCause']=result['trace'].split('RuntimeError:')[-1].split('\n')[0].strip();result.pop('trace',None);result.pop('diagnostic',None)
        p.write_text(json.dumps(result,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
for p in list(HERE.iterdir())+[HERE/'assets/.gitignore',HERE/'runtime/.gitignore',report]:
    if p.is_file() and p.suffix in ('.py','.json','.sh','.md',''):
        data=p.read_bytes().replace(b'\r\n',b'\n');assert not data.startswith(b'\xef\xbb\xbf');p.write_bytes(data)
large=[p.name for p in OUT.rglob('*') if p.is_file() and p.stat().st_size>=300000];assert not large,large
print('Final report lines',len(content.splitlines()),'evidence files',len(list(OUT.iterdir())),'findings',[(f['severity'],f['title']) for f in d['findings']])
