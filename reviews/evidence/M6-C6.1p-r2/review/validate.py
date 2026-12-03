from pathlib import Path
import subprocess
root=Path('reviews/evidence/M6-C6.1p-r2/review')
files=list(root.glob('*'))+list(Path('crates/executor/tests').glob('c61p_r2_*.rs'))+[Path('reviews/M6-C6.1p-r2.md')]
for p in files:
    s=p.read_text(encoding='utf-8')
    p.write_text(s.encode('ascii','backslashreplace').decode('ascii'),encoding='ascii',newline='\n')
    b=p.read_bytes()
    assert len(b)<200000 and b'\r' not in b and not b.startswith(b'\xef\xbb\xbf'),p
report=Path('reviews/M6-C6.1p-r2.md')
assert len(report.read_text().splitlines())<=250
subprocess.run(['git.exe','diff','--exit-code','--','crates/model/src','crates/executor/src'],check=True)
print(f'Validated {len(files)} ASCII/LF files, size bounds, report length, and no product source diff.')
