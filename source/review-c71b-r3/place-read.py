import json
from pathlib import Path
# Independent arithmetic for the read-only monitor cases in step 6.
def place(main,screen,scale):
    x,y,w=main; sx,sy,sw,sh=screen
    lx=max(x/scale,(x+w)/scale-340-360-24);ly=y/scale+96
    lx=max(sx/scale,min(lx,(sx+sw)/scale-360))
    ly=max(sy/scale,min(ly,(sy+sh)/scale-600))
    return [round(lx*scale),round(ly*scale)]
rows=[]
for screen,scale in [((-1920,0,1920,1080),1),((0,-1440,2560,1440),1.5),((1920,0,2560,1440),1.5),((-2560,-1440,2560,1440),2)]:
    x,y,w,h=screen;main=(x+200,y+100,1000)
    at=place(main,screen,scale);rows.append({'screenPhysical':screen,'mainScale':scale,'mainPhysical':main,'editorPhysical':at,'clientFits':at[0]>=x and at[1]>=y and at[0]+360*scale<=x+w and at[1]+600*scale<=y+h})
root=Path(__file__).resolve().parents[2]
(root/'reviews/evidence/M7-C7.1b-r3/step06-read.json').write_text(json.dumps({'read':'first_place uses one main scale for all physical coordinates and returns a physical position; on_the_screen keeps negative origins','cases':rows},indent=2)+'\n',encoding='utf-8',newline='\n')
print(json.dumps(rows))
