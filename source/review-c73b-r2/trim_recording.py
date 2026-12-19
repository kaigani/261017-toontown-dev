import json,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[2];out=root/'reviews/evidence/M7-C7.3b-r2-live';p=out/'step07.json';data=json.loads(p.read_text());record=data['supplements']['107']['recording']
if not record.get('trimmedLeadingFrames'):
    before=out/record['file'];temp=root/'source/review-c73b-r2/runtime/recording-trimmed.webm';cut=6
    subprocess.run(['ffmpeg','-hide_banner','-loglevel','error','-i',str(before),'-vf',f'trim=start_frame={cut},setpts=PTS-STARTPTS','-an','-c:v','libvpx-vp9','-crf','44','-b:v','0','-y',str(temp)],check=True)
    temp.replace(before);record['trimmedLeadingFrames']=cut;record['trimReason']='Captures before the review application became foreground were excluded.';record['frames']-=cut;record['hashes']=record['hashes'][cut:];times=record['captureTimesMs'][cut:];record['captureTimesMs']=[round(x-times[0],2) for x in times];record['durationSeconds']=round(record['captureTimesMs'][-1]/1000,3);record['bytes']=before.stat().st_size
    p.write_text(json.dumps(data,ensure_ascii=True,separators=(',',':'))+'\n',encoding='utf-8',newline='\n')
