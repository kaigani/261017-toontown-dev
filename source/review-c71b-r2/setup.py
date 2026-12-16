from pathlib import Path
import json
ROOT=Path(__file__).resolve().parents[2]
HERE=Path(__file__).parent
src=(ROOT/'source/review-c71b-b/live.py').read_text()
src=src.replace("M7-C7.1b-r1b", "M7-C7.1b-r2-live").replace("source/review-c71b-b/runtime", "source/review-c71b-r2/runtime").replace("source/review-c71b-b/assets", "source/review-c71b-r2/assets")
src=src.replace("MAIN_HWND=D.window_handle();", "MAIN_HWND=D.e6._main_window(e.APP_PID['pid']);")
src=src.replace("'Night':{'rgba':'#800000FF'}", "'Night':{'rgba':'#800000FF'}")
src=src.replace("{'name':'Green','value':{'rgba':'#00FF00FF'}}", "{'name':'Green','values':{'Day':{'rgba':'#00FF00FF'},'Night':{'rgba':'#006000FF'}}}")
src=src.replace("{'name':'Fade','kind':'linearGradient','value':{'stops':[{'position':0,'rgba':'#FF0000FF'},{'position':1,'rgba':'#0000FFFF'}]}}", "{'name':'Fade','kind':'linearGradient','values':{'Day':{'stops':[{'position':0,'rgba':'#FF0000FF'},{'position':1,'rgba':'#0000FFFF'}]},'Night':{'stops':[{'position':0,'rgba':'#000000FF'},{'position':1,'rgba':'#FFFFFFFF'}]}}}")
src=src.replace("{'name':'Glow','kind':'radialGradient','value':{'stops':[{'position':0,'rgba':'#FFFFFFFF'},{'position':1,'rgba':'#000000FF'}]}}", "{'name':'Glow','kind':'radialGradient','values':{'Day':{'stops':[{'position':0,'rgba':'#FFFFFFFF'},{'position':1,'rgba':'#000000FF'}]},'Night':{'stops':[{'position':0,'rgba':'#FFFF00FF'},{'position':1,'rgba':'#00FFFFFF'}]}}}")
src=src.replace("im.save(FILES/'quarters.png');", "im.save(FILES/'quarters.png');im.point(lambda v:255-v if v!=255 else v).save(FILES/'night.png');")
# Four independent opaque Night colours, not a transform of alpha.
src=src.replace("im.point(lambda v:255-v if v!=255 else v).save(FILES/'night.png');", "night=Image.new('RGBA',(64,32));night.putdata([(128,0,128,255) if x<32 and y<16 else (0,128,128,255) if y<16 else (128,128,0,255) if x<32 else (200,80,40,255) for y in range(32) for x in range(64)]);night.save(FILES/'night.png');")
src=src.replace("{'name':'Tex','kind':'texture','value':{'image':str(FILES/'quarters.png'),'tile':True}}", "{'name':'Tex','kind':'texture','values':{'Day':{'image':str(FILES/'quarters.png'),'tile':False},'Night':{'image':str(FILES/'night.png'),'tile':False}}}")
src=src.replace("except Exception as ex:\n        if test:", "except Exception as ex:\n        if test:")
(HERE/'live.py').write_text(src,encoding='utf-8',newline='\n')
steps=(ROOT/'source/review-c71b-b/steps.py').read_text().split('async def run_step(t,n):')[0]
(HERE/'helpers.py').write_text(steps,encoding='utf-8',newline='\n')
(HERE/'runtime').mkdir(exist_ok=True)
(HERE/'assets').mkdir(exist_ok=True)
(HERE/'runtime/.gitignore').write_text('*\n!.gitignore\n',encoding='utf-8')
(HERE/'assets/.gitignore').write_text('*\n!.gitignore\n',encoding='utf-8')
