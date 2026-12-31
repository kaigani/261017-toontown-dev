import json,py_compile,shutil,subprocess
from pathlib import Path
import psutil

ROOT=Path(__file__).resolve().parents[2]
HERE=Path(__file__).resolve().parent
OUT=ROOT/'reviews/evidence/M7-C7.3b-r1-live'
runtime=(HERE/'runtime').resolve()
assert runtime==ROOT.resolve()/'source/review-c73b-r1/runtime'
assert runtime.is_relative_to(ROOT.resolve())
exe=(ROOT/'target/release/toontown.exe').resolve()
for proc in psutil.process_iter(['pid','exe','cmdline']):
 try:
  if proc.info['exe'] and Path(proc.info['exe']).resolve()==exe:
   args=proc.info['cmdline'] or []
   if '--user-dir' in args:
    folder=Path(args[args.index('--user-dir')+1]).resolve()
    if folder.is_relative_to(runtime):raise RuntimeError('Own application remains running; close before cleanup: '+str(proc.pid))
 except (psutil.AccessDenied,psutil.NoSuchProcess):pass

for p in HERE.glob('*.py'):py_compile.compile(str(p),doraise=True)
if runtime.exists():shutil.rmtree(runtime)
cache=(HERE/'__pycache__').resolve()
assert cache.parent==HERE.resolve()
if cache.exists():shutil.rmtree(cache)
assert shutil.disk_usage(ROOT).free>160*1024**3
for p in [ROOT/'reviews/M7-C7.3b-review-r1-live.md',*HERE.iterdir()]:
 if not p.is_file():continue
 raw=p.read_bytes();assert not raw.startswith(b'\xef\xbb\xbf'),p
 text=raw.decode('utf-8');assert text.isascii() and '\r' not in text,p
files=list(OUT.iterdir());assert len(files)<=40
for p in files:
 assert p.suffix in ('.json','.jpg'),p
 assert p.stat().st_size<(200000 if p.suffix=='.json' else 300000),p
 if p.suffix=='.json':json.loads(p.read_text())
changed=subprocess.check_output(['git','diff','--name-only','420e37d6'],cwd=ROOT,text=True).splitlines()
new=subprocess.check_output(['git','ls-files','--others','--exclude-standard'],cwd=ROOT,text=True).splitlines()
allowed=('source/review-c73b-r1/','reviews/evidence/M7-C7.3b-r1-live/','reviews/M7-C7.3b-review-r1-live.md')
assert all(p.startswith(allowed) for p in changed+new),(changed,new)
tracked=subprocess.check_output(['git','ls-files','source/review-c73b-r1/runtime'],cwd=ROOT,text=True)
assert not tracked.strip()
subprocess.run(['git','diff','--check'],cwd=ROOT,check=True)
print('Closeout passed: runtime deleted, source compiles, file limits and encodings passed, only authorized paths changed, disk free GiB',round(shutil.disk_usage(ROOT).free/1024**3,1))
