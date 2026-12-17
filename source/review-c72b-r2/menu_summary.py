import json
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.2b-r2-live/step08.json').read_text())
items=d['nativeMarkedInventory'];sweep=d['nativeMarkSweep']
print('inventory',len(items),'sweep',len(sweep),'palette',sum('control' in i.get('palette',{}) for i in sweep),'keys',sum('shortcut' in i.get('key',{}) for i in sweep))
for item in items:
    if not any(item['path']==s['path'] for s in sweep):print(json.dumps(item,ensure_ascii=True))
