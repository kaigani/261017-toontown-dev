import json
from pathlib import Path
d=json.loads((Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.1b-r2-live/step25.json').read_text())
print('current',d['emptyState']['current']);print('swatches',d['emptyState']['swatches'])
print('Delete button',next(r for r in d['emptyState']['controls'] if r['id']=='colour.deleteColour'))
print('Delete history',d['emptyDeleteBefore']['position'],d['emptyDeleteAfter']['position']);print('message',json.dumps(d['emptyDeleteMessage'],ensure_ascii=True))
