import json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
for p in (ROOT/'reviews/evidence/M6-C6.1b-r2/review').glob('step*.json'):
 x=json.loads(p.read_text())
 for key in ('initialUI','finalUI','scene','errorUI','smoothGeometry','geometry','ghostGeometry'):x.pop(key,None)
 for check in x.get('checks',[]):
  check.pop('anim.evaluate',None) if check.get('label')=='fixture' else None
  if 'edit.history.get' in check:check['edit.history.get']={k:v for k,v in check['edit.history.get'].items() if k!='entries'}
  if 'app.state.get' in check:check['app.state.get']={k:v for k,v in check['app.state.get'].items() if k in ('scene','frame','mode','modal','activeView','focusedPanel','element')}
  if 'statusUI' in check:check['statusUI']=[u for u in check['statusUI'] if u['id'] in ('status.line','status.description')]
 for key in ('nativeHoverUI',):
  if key in x:x[key]=[u for u in x[key] if u['id'] in ('status.line','status.description')]
 if 'keymap' in x:x['keymap']=[v for v in x['keymap'] if v.get('commandId') in ('anim.tool.set','anim.depth.move')]
 if 'contextMenu' in x:x['contextMenu']=[u for u in x['contextMenu'] if u['id']=='cameraView.sceneMenu.display.effects']
 p.write_text(json.dumps(x,ensure_ascii=True,indent=2)+'\n',encoding='utf-8',newline='\n')
