from pathlib import Path
for p in Path('reviews/evidence/M6-C6.1p-r2/review').glob('*.txt'):
    s=p.read_text(encoding='utf-8',errors='replace')
    lines=[x for x in s.splitlines() if not x.lstrip().startswith(('Compiling ', 'Downloading ', 'Downloaded '))]
    s='\n'.join(lines)+'\n'
    if len(s)>190000:
        s=s[:70000]+'\n[output abridged]\n'+s[-110000:]
    p.write_text(s.encode('ascii','backslashreplace').decode('ascii'),encoding='ascii',newline='\n')
