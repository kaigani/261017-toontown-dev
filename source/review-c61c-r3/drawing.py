from pathlib import Path
p=Path('source/review-c61c-r3/live.py');s=p.read_text()
s=s.replace("document.querySelector('[data-tt-id=\\\"topView.canvas\\\"]')", "document.querySelector('[data-tt-id=\\\"'+v+'.canvas\\\"]')")
s=s.replace("JSON.stringify({viewId:'topView'})", "JSON.stringify({viewId:'\"+v+\"'})")
s=s.replace("    await c('view.type.set',{'viewId':v,'type':typ})\n", """    if typ=='drawing':
     v='drawingView'
     await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
     await c('view.active.set',{'viewId':v})
    await c('view.type.set',{'viewId':v,'type':typ})
""",1)
s=s.replace("   await c('view.type.set',{'viewId':v,'type':'drawing'})", """   v='drawingView'
   await c('workspace.layout.set',{'layout':{'fullScreen':{'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}},'centralPanel':v,'corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':True,'items':[]}}})
   await c('view.active.set',{'viewId':v})""")
p.write_text(s,encoding='utf-8',newline='\n')