import zipfile,json
from pathlib import Path
root=Path(__file__).resolve().parent
with zipfile.ZipFile(root/'runtime/baseline.animpkg') as z:
 for n in z.namelist():
  b=z.read(n)
  if n.endswith('.json') and b'particleType' in b:
   print(n);print(b.decode()[:4500])
