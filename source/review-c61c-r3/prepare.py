from pathlib import Path
p=Path('source/review-c61c-r3/live.py')
s=p.read_text()
start=s.index('  if n==1:')
end=s.index('  elif n==8:')
s=s[:start]+"""
  if n in (1,2,3):
   for typ in (('top','side','camera') if n==1 else ('top','side','camera','drawing')):
    await c('view.type.set',{'viewId':v,'type':typ})
    await c('tool.active.set',{'toolId':'zoom'})
    await asyncio.sleep(.6)
    cases=([(1,0,0),(1.5,1.2,0)]+([(1.5,1.2,37)] if typ=='top' else [])) if n==1 else [(1.5,1.2,0)]
    for z,pan,rot in cases:
     await c('view.zoom.set',{'viewId':v,'zoom':z})
     await c('view.pan.set',{'viewId':v,'centre':{'x':pan,'y':-.7 if pan else 0}})
     await c('view.rotation.set',{'viewId':v,'degrees':rot})
     await asyncio.sleep(.5)
     r=rect();a=[r['x']+r['width']*.48,r['y']+r['height']*.48];b=[a[0]+160,a[1]+100]
     actions=['rectangle'] if n==1 else (['click','alternate click'] if n==2 else ['double above','double below','slow singles'])
     for action in actions:
      if n==3:
       await c('view.zoom.set',{'viewId':v,'zoom':.5 if action=='double below' else 1.5})
       await asyncio.sleep(.3)
      before=await state();sc0=scene();move(*a)
      if action=='rectangle':await drag(a,b)
      else:
       if action=='alternate click':hold(0x12,True)
       button(True);button(False)
       if action.startswith('double') or action=='slow singles':
        await asyncio.sleep(1.3 if action=='slow singles' else .08);button(True);button(False)
       if action=='alternate click':
        hold(0x12,False)
        # A released Alt can activate the native menu. Dismiss before any page read.
        old.key(0x1b);old.key(0x1b)
      await asyncio.sleep(.7)
      out['checks'].append({'type':typ,'action':action,'start':{'zoom':z,'pan':pan,'rotation':rot},'canvas':r,'from':a,'to':b,'before':before,'after':await state(),'orthoBefore':sc0.get('ortho'),'orthoAfter':scene().get('ortho'),'capture':await compare()})
""" +s[end:]
s=s.replace('  elif n==9:', '  elif n in (4,5):')
s=s.replace("  elif n==6:", "  elif n==60:")
s=s.replace("print(json.dumps(out,ensure_ascii=True),flush=True)","print('Saved',n,'error:',out.get('error'),flush=True)")
# no unconditional Alt release: avoid activating a menu in cleanup
s=s.replace("hold(0x12,False);move(5,5)","move(5,5)")
p.write_text(s,encoding='utf-8',newline='\n')