from pathlib import Path
p=Path('source/review-c61c-r3/live.py');s=p.read_text()
s=s.replace("  async def state():", """  class GUI(ctypes.Structure):
   _fields_=[('cbSize',ctypes.c_uint),('flags',ctypes.c_uint)]+[(k,ctypes.c_void_p) for k in ('active','focus','capture','menu','move','caret')]+[('rect',D.wintypes.RECT)]
  def menu_state():
   q=GUI();q.cbSize=ctypes.sizeof(q)
   if not D.u32.GetGUIThreadInfo(0,ctypes.byref(q)):raise RuntimeError('native menu state unavailable')
   return {'flags':q.flags,'menuActive':bool(q.flags & 0x1c)}
  async def state():""")
s=s.replace("old.key(0x1b);old.key(0x1b)\n      await", "old.key(0x1b);old.key(0x1b)\n        out.setdefault('alternateMenuChecks',[]).append(menu_state())\n        if menu_state()['menuActive']:raise RuntimeError('menu remained active after alternate input')\n      await")
# immediate read after Escape as well as settled
s=s.replace("old.key(0x1b);await status('Escape", """old.key(0x1b);out['checks'].append({'label':'Escape immediate','agent':await c('ui.statusBar.get',{}),'drawn':t.cdp.js("document.querySelector('[data-tt-id=\\"status.description\\"]')?.textContent")});await status('Escape""")
p.write_text(s,encoding='utf-8',newline='\n')