import psutil
from pathlib import Path
root=str(Path(__file__).resolve().parents[2]).lower()
for p in psutil.process_iter(['pid','name','cmdline']):
 try:
  args=' '.join(p.info['cmdline'] or []).lower().replace('/','\\')
  owned_app=p.info['name'].lower()=='toontown.exe' and (root+'\\source\\review-c63b-b\\runtime\\') in args
  own_helper=p.info['name'].lower()=='python.exe' and any(('source\\review-c63b-b\\'+f) in args for f in ('control.py','live.py'))
  if owned_app or own_helper:p.terminate();print('Stopped owned test process',p.pid)
 except (psutil.NoSuchProcess,psutil.AccessDenied):pass
