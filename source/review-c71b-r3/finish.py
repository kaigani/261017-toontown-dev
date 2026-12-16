import json,hashlib,shutil,subprocess,ctypes
from pathlib import Path
root=Path(__file__).resolve().parents[2]
out=root/'reviews/evidence/M7-C7.1b-r3'
runtime=(root/'source/review-c71b-r3/runtime').resolve()
log=(runtime/'build.log').read_text(encoding='utf-8',errors='replace')
receipt={'productFiles':'0142209a','reviewBase':'e4219674','frozenInstall':'Done in' in log,'diagnosticsBoundary':'IPC boundary (dist check): ok' in log,'releaseBuild':'Finished `release` profile' in log,'executableSha256':hashlib.sha256((root/'target/release/toontown.exe').read_bytes()).hexdigest(),'freeDiskBytesBeforeCleanup':shutil.disk_usage(root).free}
receipt['monitorCount']=ctypes.windll.user32.GetSystemMetrics(80)
(out/'build.json').write_text(json.dumps(receipt,indent=2)+'\n',encoding='utf-8',newline='\n')
assert all(receipt[k] for k in ('frozenInstall','diagnosticsBoundary','releaseBuild'))
for name in ('step03-error.png','step05-error.png','step606-error.png','step07-error.png','step606-first-place.png','step06-first-place.png','step07-empty.png','step707-no-palette.png','step08-error.png','step09-error.png'):
    target=(out/name).resolve()
    assert target.parent==out.resolve()
    target.unlink(missing_ok=True)
for name in ('step06.json','step606.json'):
    target=out/name;j=json.loads(target.read_text(encoding='utf-8'))
    j['captures']=[p for p in j.get('captures',[]) if (out/p).is_file()]
    target.write_text(json.dumps(j,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
paths=subprocess.check_output(['git','diff','--name-only','e4219674'],cwd=root,text=True).splitlines()
paths+=subprocess.check_output(['git','ls-files','--others','--exclude-standard'],cwd=root,text=True).splitlines()
owned=sorted(set(p for p in paths if p.startswith('reviews/evidence/M7-C7.1b-r3/') and (root/p).is_file()))
assert len(owned)<=30,(len(owned),owned)
for p in owned:
    assert (root/p).stat().st_size<300000,p
for p in paths:
    if not (root/p).is_file() or Path(p).suffix not in ('.py','.cjs','.sh','.md','.json'):continue
    data=(root/p).read_bytes();assert not data.startswith(b'\xef\xbb\xbf'),p
    assert b'\r' not in data,p
    data.decode('utf-8')
assert runtime.parent==(root/'source/review-c71b-r3').resolve()
shutil.rmtree(runtime)
print('Selected evidence files:',len(owned));print('Runtime removed; build receipt:',receipt)
