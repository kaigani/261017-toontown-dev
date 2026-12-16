import live
for surface in (None,'colourEditor'):
 try:
  p=live.D.Cdp(live.D.CDP_PORT,**({'surface':surface} if surface else {}))
  print(surface,p.js('({body:document.body.innerText.slice(-1800),focus:document.activeElement.dataset.ttId})'))
 except Exception as ex:print(type(ex).__name__,str(ex))
