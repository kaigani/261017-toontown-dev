from pathlib import Path
p=Path('source/review-c61c-r3/live.py');s=p.read_text()
s=s.replace("  elif n==8:", """
   if n==3:
    els=(await c('element.list',{}))['elements'];eid=next(e['id'] for e in els if e['name']=='G501')
    await c('app.context.set',{'elementId':eid,'frame':1})
    for tool in ('text','polyline'):
     await c('tool.active.set',{'toolId':tool});await asyncio.sleep(.4);before=await state();a=point()
     if tool=='polyline':
      move(a[0]-70,a[1]-30);button(True);button(False);await asyncio.sleep(.3)
     move(*a);button(True);button(False);time.sleep(.08);button(True);button(False);await asyncio.sleep(.7)
     out['checks'].append({'action':tool+' double click','before':before,'after':await state(),'ui':t.cdp.js("document.body.innerText.slice(-1600)"),'gesture':t.cdp.js("document.querySelector('[data-tt-id=\\"topView.canvas\\"]').getAttribute('data-tt-value')")})
     old.key(0x1b)
  elif n==8:""")
# trim inherited irrelevant branches and keep source modest
p.write_text(s,encoding='utf-8',newline='\n')