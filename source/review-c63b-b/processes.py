import psutil
for p in psutil.process_iter(['pid','ppid','name','exe','cmdline']):
 try:
  if p.info['name'].lower()=='toontown.exe':
   a=p.info['cmdline'] or []
   print({'pid':p.pid,'parent':p.info['ppid'],'exe':p.info['exe'],'profile':a[a.index('--user-dir')+1] if '--user-dir' in a else None})
 except (psutil.AccessDenied,psutil.NoSuchProcess):pass
