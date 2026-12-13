import json,zipfile
from pathlib import Path
R=Path(__file__).resolve().parents[2]
p=next((R/'source/review-c63b-a/runtime').rglob('Saved.animpkg'))
with zipfile.ZipFile(p) as z:
 print(z.namelist()[:20])
 for n in z.namelist():
  if n.endswith('.json') and ('palette' in n or 'manifest' in n):print(n,z.read(n).decode()[:4500])
