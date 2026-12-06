import json,sys
for n in map(int,sys.argv[1:]):
 d=json.load(open(f'reviews/evidence/M6-C6.2b-r2c/step{n}.json'));print('STEP',n,'ERROR',d.get('error'),'expected',d.get('expected'),'options',d.get('options'))
 for q in d['checks']:
  print(q['label'],[(k['frame'],round(k['value'],5),k.get('left'),k.get('right'),k.get('constantSegment')) for k in q['function']['keys']],q['history']['position'],q['history']['total'],'editor',q['editor']['selectedFrames'],'gesture',q.get('gesture'),'status',q.get('status'));print('ui',[(x['id'].split('.')[-1],x.get('value'),x.get('disabled')) for x in q['controls'] if x['id'].split('.')[-1] in ['frame','value','leftAngle','leftLength','rightAngle','rightLength']])
