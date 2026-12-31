import json,sys
from pathlib import Path
OUT=Path(__file__).resolve().parents[2]/'reviews/evidence/M7-C7.3b-r1-live'
one=json.loads((OUT/'step01.json').read_text())
print('Window menu',next(x for x in one['nativeMenu'] if x['label']=='Window'))
print('Agent menu',[x for x in one['nativeMenu'] if x['label']=='Agent'])
print('File menu',[x for x in one['nativeMenu'] if x['label']=='File'])
six=json.loads((OUT/'step06.json').read_text())
print('facts keys',list(six['facts']))
print('one descriptor',six['facts'].get('particleTypes',[{}])[0])
for row in six['types']:
 print('type',row['type'],'visiblePresets',row['visiblePresets'],'block keys',list(row['block']))
