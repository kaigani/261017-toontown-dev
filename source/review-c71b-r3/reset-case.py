import sys,shutil
from pathlib import Path
base=(Path(__file__).resolve().parent/'runtime').resolve()
n=int(sys.argv[1]);target=(base/('step'+str(n).zfill(2))).resolve()
if target.parent!=base or base.parent!=Path(__file__).resolve().parent:raise RuntimeError('unsafe runtime target')
shutil.rmtree(target,ignore_errors=True)
print('removed isolated runtime case',n)
