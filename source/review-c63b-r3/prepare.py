from pathlib import Path
R=Path(__file__).resolve().parents[2]
P=Path(__file__).resolve().parent
for name in ('bootstrap.py','live.py','jobs.py','raster.py','steps.py'):
    text=(R/'source/review-c63b-r2'/name).read_text().replace('review-c63b-r2','review-c63b-r3').replace('M6-C6.3b-r2-live','M6-C6.3b-r3-live')
    target='prior_steps.py' if name=='steps.py' else name
    if name=='live.py':
        start=text.index("        await c('draw.stroke.add'")
        end=text.index('        if True:',start)
        text=text[:start]+'''        await c('draw.rectangle.add', {'elementId':ids['Bob'],'frame':1,'from':{'x':-300,'y':-30},'to':{'x':300,'y':30},'layer':'new','thickness':2,'colourId':'palette:"Default"/swatch:"Colour 2"'})
        await c('colour.paint.apply', {'elementId':ids['Bob'],'frame':1,'points':[{'x':0,'y':0}],'colourId':'palette:"Default"/swatch:"Colour 14"'})
'''+text[end:]
        text=text.replace("        await c('element.create', {'type':'drawing','name':'Background'})", "        ids['Background']=(await c('element.create', {'type':'drawing','name':'Background'}))['elementIds'][0]")
    (P/target).write_text(text,encoding='utf-8',newline='\n')
(P/'.gitignore').write_text('runtime/\n__pycache__/\n',encoding='utf-8',newline='\n')
