import json,math,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[2];out=root/'reviews/evidence/M7-C7.3b-r2-live'
d=json.loads((out/'step07.json').read_text())['supplements']['107']['recording'];rows=math.ceil(d['frames']/10)
p=out/'step07-recording-frames.jpg'
subprocess.run(['ffmpeg','-hide_banner','-loglevel','error','-i',str(out/d['file']),'-vf',f'scale=128:72,tile=10x{rows}','-frames:v','1','-q:v','8','-y',str(p)],check=True)
print('RECORDING',d['frames'],'frames',d['durationSeconds'],'seconds','sheet',p.stat().st_size,'bytes')
if p.stat().st_size>=300000:raise RuntimeError('recording sheet exceeds capture limit')
