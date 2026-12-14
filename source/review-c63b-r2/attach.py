import asyncio,contextlib,json,sys
from pathlib import Path
import bootstrap as B
async def main():
 work=max((B.RUNTIME).glob('c52b-r1b-*/discovery.json'),key=lambda p:p.stat().st_mtime).parent
 d=json.loads((work/'discovery.json').read_text());e=B.old.e
 async with contextlib.AsyncExitStack() as st:
  h=await st.enter_async_context(e.httpx2.AsyncClient(headers={'Authorization':'Bearer '+d['token']},timeout=60));streams=await st.enter_async_context(e.streamable_http_client(d['endpoint'],http_client=h))
  from mcp import types
  async def roots(ctx):return types.ListRootsResult(roots=[types.Root(uri=work.resolve().as_uri(),name='review')])
  s=await st.enter_async_context(e.ClientSession(streams[0],streams[1],list_roots_callback=roots));await s.initialize()
  q=await e.run_cmd(s,'element.list',{});els=q.get('result',{}).get('elements',[]);bones=[x for x in els if x['type']=='bone'];print('owned launch bones',len(bones),flush=True)
  a=await e.run_cmd(s,'app.state.get',{});print('frame',a.get('result',{}).get('frame'));print('jobs',json.dumps(await e.run_cmd(s,'job.list',{}))[:1200])
  if len(sys.argv)>1 and sys.argv[1]=='page':
   page=B.D.Cdp(B.D.CDP_PORT);print('page',page.js('({ready:document.readyState,jobs:document.querySelector(\'[data-tt-id="status.jobs"]\')?.textContent,notice:document.querySelector(\'[data-tt-id="cameraView.skinNotice"]\')?.textContent})'));return
  if len(bones)==600:
   k=await e.run_cmd(s,'anim.key.list',{'nodeId':bones[-1]['id']});print('last bone key answer',json.dumps(k)[:500])
   p=work/'LongFixture.animpkg';ans=await e.run_cmd(s,'project.saveAs',{'path':str(p),'onExists':'overwrite'});print('save',ans.get('status'),str(p))
asyncio.run(main())
