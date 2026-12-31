import json
from pathlib import Path
root=Path(__file__).resolve().parents[2]
for number in ('07','707'):
    path=root/('reviews/evidence/M7-C7.1b-r3/step'+number+'.json')
    if not path.exists():continue
    j=json.loads(path.read_text());print(number,'stop',j.get('error'))
    for k,v in j.items():
        if 'contextMenu.' in k and not k.endswith('After'):print(k,v)
        if k.endswith('After') and isinstance(v,str) and ('invalid parameters' in v or ': required' in v):print('MISSING PARAMETER',k,v)
    for k in ('emptyControls','no-paletteControls'):
        for row in j.get(k,[]):
            if row.get('disabled') or row.get('ariaDisabled')=='true':print(row['id'],row['title'])
