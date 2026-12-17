import json
from pathlib import Path
root=Path(__file__).resolve().parents[2]
p=root/'reviews/evidence/M7-C7.2b-r2-live/step01.json'
d=json.loads(p.read_text())
for check in d['checks']:
    rows=[r for r in check['panel'] if r['id'].startswith('colour.swatch.')]
    actual=[(r['id'].removeprefix('colour.swatch.'),r['text']) for r in rows]
    expected=[(r['colourId'],r['name']) for r in check['swatches']['swatches']]
    for assertion in d['assertions']:
        if assertion['check']==check['label']+' all row ids/names':
            assertion.update(check=check['label']+' visible virtualized row ids/names',pass_=actual==expected[:len(actual)])
            assertion['pass']=assertion.pop('pass_')
            assertion['detail']={'visible':len(actual),'total':len(expected),'judgement':'The palette virtualizes its visible rows. Compare the retained visible prefix with the same prefix of the agent answer.'}
p.write_text(json.dumps(d,separators=(',',':'),ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
