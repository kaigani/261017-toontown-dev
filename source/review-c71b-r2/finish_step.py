import json,subprocess,sys
from pathlib import Path
HERE=Path(__file__).parent
n=sys.argv[1];status=sys.argv[2] if len(sys.argv)>2 else 'DONE'
notes=json.loads((HERE/'notes.json').read_text())
subprocess.run([sys.executable,str(HERE/'record.py'),n,status,notes[n]],check=True)
