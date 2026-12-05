from pathlib import Path
p=Path('source/review-c61c-r3/live.py');s=p.read_text()
s=s.replace("   for x in chosen:","   for x in (chosen if n==4 else []):")
s=s.replace("   if toolbar:\n", """   if n==4:
    for x in toolbar[:4]:
     rr=x['rect'];move(rr['x']+rr['width']/2,rr['y']+rr['height']/2)
    await status('rapid stop last')
    for x in toolbar[:4]:
     rr=x['rect'];move(rr['x']+rr['width']/2,rr['y']+rr['height']/2)
    move(*point());await status('rapid off toolbar')
   if toolbar and n==5:
""")
s=s.replace("await status('Escape with pointer over toolbar')","""await status('Escape with pointer over toolbar')
    menu_move(bar,vi);button(True);button(False);await asyncio.sleep(.3)
    menu_move(menu,D.menu_labels(menu).index('Status Bar'));button(True);button(False);await asyncio.sleep(.5)
    await status('chosen harmless Status Bar toggle')
    # Restore status bar with the same harmless menu command.
    menu_move(bar,vi);button(True);button(False);await asyncio.sleep(.3)
    menu_move(menu,D.menu_labels(menu).index('Status Bar'));button(True);button(False);await asyncio.sleep(.5)
    await status('restored Status Bar')""")
s=s.replace("await asyncio.sleep(2);out['checks'].append", "await asyncio.sleep(2);out['checks'].append")
ix=s.index('  elif n==60:')
s=s[:ix]+"""
  elif n==6:
   els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501')
   for tool in ('grabber','select'):
    await c('tool.active.set',{'toolId':tool});a=point();before=await state()
    if tool=='select':hold(0x20,True)
    await drag(a,[a[0]+48,a[1]+24])
    if tool=='select':hold(0x20,False)
    out['checks'].append({'action':tool+' pan','before':before,'after':await state(),'capture':await compare()})
   await c('anim.tool.set',{'tool':'select'})
   sc=scene();pp=next(x for x in sc['segments'] if x['elementId']==eid)['outline']
   p=[sum(q[0] for q in pp)/len(pp),sum(q[1] for q in pp)/len(pp)]
   aa,bb,cc,dd,ee,ff=sc['ortho']['planeToView'];r=rect();a=[r['x']+aa*p[0]+cc*p[1]+ee,r['y']+bb*p[0]+dd*p[1]+ff]
   move(*a);button(True);button(False);await asyncio.sleep(.5)
   out['checks'].append({'action':'select line','state':await state(),'capture':await compare()})
   node=await c('anim.node.get',{'nodeId':eid});await drag(a,[a[0]+32,a[1]+16])
   out['checks'].append({'action':'move line','before':node,'after':await c('anim.node.get',{'nodeId':eid}),'capture':await compare()})
   old.key(0x5a,0x11);await asyncio.sleep(.8)
   out['checks'].append({'action':'undo move','node':await c('anim.node.get',{'nodeId':eid}),'capture':await compare()})
   await c('view.type.set',{'viewId':v,'type':'drawing'})
   await c('app.context.set',{'elementId':eid,'frame':1});await c('tool.active.set',{'toolId':'brush'});await asyncio.sleep(.6)
   before=await state();a=point();await drag(a,[a[0]+60,a[1]+30])
   out['checks'].append({'action':'brush stroke','before':before,'after':await state(),'capture':await compare()})
   old.key(0x5a,0x11);await asyncio.sleep(.8)
   out['checks'].append({'action':'undo brush','state':await state(),'capture':await compare()})
""" + s[ix:]
p.write_text(s,encoding='utf-8',newline='\n')